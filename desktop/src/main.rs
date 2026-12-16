#![cfg_attr(windows, windows_subsystem = "windows")]
mod client;
mod style;
mod tray;
use eframe::egui::{self, ViewportCommand as Window};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};

const VERSION: &str = match option_env!("SENSEI_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

enum Event {
    Action(String),
    Reply(&'static str, Option<Value>),
}
#[derive(Clone)]
struct Sender(mpsc::Sender<Event>, Arc<Mutex<egui::Context>>);
impl Sender {
    fn send(&self, event: Event) {
        if self.0.send(event).is_ok() {
            self.1.lock().unwrap().clone().request_repaint()
        }
    }
    fn request(&self, path: &'static str, body: Value) {
        let tx = self.clone();
        thread::spawn(move || tx.send(Event::Reply(path, client::call(path, body))));
    }
}

const DEST: &str = "/v1/notes/destinations";
const NOTE: &str = "/v1/notes";
const MEMORY: &str = "/v1/memory/add";
const STATUS: &str = "/v1/recordings/status";
const START: &str = "/v1/recordings/start";
const STOP: &str = "/v1/recordings/stop";
const SERVER: &str = "/v1/status";

fn server_label(value: Option<&Value>) -> String {
    match value {
        None => "Server version unknown".into(),
        Some(v) if v["running"] == false => "Server not running".into(),
        Some(v) => format!(
            "Server {}",
            v["version"].as_str().unwrap_or("version unknown")
        ),
    }
}

#[derive(Default)]
struct Draft {
    body: String,
    detail: String,
    error: String,
    saving: bool,
}
impl Draft {
    fn title(&self) -> String {
        if self.detail.trim().is_empty() {
            self.body
                .trim()
                .lines()
                .next()
                .unwrap_or_default()
                .chars()
                .take(80)
                .collect()
        } else {
            self.detail.trim().into()
        }
    }
    fn payload(&self, note: bool, destination: &str) -> Result<Value, &'static str> {
        let text = self.body.trim();
        if text.is_empty() {
            return Err("Enter some text first.");
        }
        if note {
            if destination.is_empty() {
                return Err("Choose a destination.");
            }
            let body = json!({"destination":destination,"title":self.title(),"markdown":self.body});
            if body.to_string().len() > 65536 {
                return Err("Note exceeds the 64 KiB request limit.");
            }
            Ok(body)
        } else {
            let scope = self.detail.trim();
            if text.len() > 1000 || scope.len() > 128 {
                return Err("Use up to 1,000 bytes for text and 128 for scope.");
            }
            Ok(json!({"text":text,"scope":(!scope.is_empty()).then_some(scope)}))
        }
    }
}

struct App {
    tx: Sender,
    rx: mpsc::Receiver<Event>,
    tray: tray::Tray,
    drafts: [Draft; 2],
    note: bool,
    focus: bool,
    visible: bool,
    quitting: bool,
    ids: Vec<String>,
    destination: String,
    loading: bool,
    session: Value,
    pending: bool,
    stop_after_poll: Option<String>,
    poll: Option<Instant>,
    server_checked: Option<Instant>,
}

impl App {
    fn check_server(&mut self, throttle: bool) {
        if throttle
            && self
                .server_checked
                .is_some_and(|t| t.elapsed() < Duration::from_secs(5))
        {
            return;
        }
        self.server_checked = Some(Instant::now());
        self.tx.request(SERVER, Value::Null);
    }

    fn poll_status(&mut self) {
        self.poll = None;
        self.pending = true;
        self.tx.request(STATUS, Value::Null);
    }

    fn handle(&mut self, ctx: &egui::Context, event: Event) {
        match event {
            Event::Action(a) => match a.as_str() {
                "note" | "memory" => self.open(ctx, a == "note"),
                "quit" => {
                    self.quitting = true;
                    ctx.send_viewport_cmd(Window::Close);
                    ctx.request_repaint();
                }
                "record" => self.record("both"),
                "system" => self.record("system"),
                "server-version" => self.check_server(true),
                _ => {}
            },
            Event::Reply(path, value) => self.reply(ctx, path, value),
        }
    }

    fn hide(&mut self, ctx: &egui::Context) {
        self.visible = false;
        ctx.send_viewport_cmd(Window::Visible(false));
    }
    fn open(&mut self, ctx: &egui::Context, note: bool) {
        self.note = note;
        self.focus = true;
        self.visible = true;
        ctx.send_viewport_cmd(Window::Visible(true));
        ctx.send_viewport_cmd(Window::Minimized(false));
        ctx.send_viewport_cmd(Window::Focus);
        if note && !self.loading && !self.drafts[1].saving {
            self.loading = true;
            self.tx.request(DEST, Value::Null);
        }
    }
    fn record(&mut self, source: &str) {
        if source == "system" && self.session["state"] != "idle" {
            return;
        }
        if self.pending {
            if let Some(id) = self.session["id"].as_str() {
                self.stop_after_poll = Some(id.to_owned());
            }
            return;
        }
        let (path, body) = match self.session["state"].as_str() {
            Some("idle") if self.session["available"] == false => return,
            Some("idle") => (START, json!({"source":source})),
            Some("recording" | "starting") => (STOP, json!({"id":self.session["id"]})),
            Some("finalizing") => return,
            _ => (STATUS, Value::Null),
        };
        self.pending = true;
        self.poll = None;
        self.tx.request(path, body);
    }
    fn status(&mut self, v: Value) {
        self.pending = false;
        let seconds = v["seconds"].as_u64().unwrap_or_default();
        let time = format!("● {:02}:{:02}", seconds / 60, seconds % 60);
        let (label, timer, enabled) = match v["state"].as_str() {
            Some("idle") if v["available"] == false => ("Recording unavailable", "", false),
            Some("idle") => (
                match v["outcome"].as_str() {
                    Some("failed") if v["error"].is_null() => {
                        "Recording failed · Retry Mic + System"
                    }
                    Some("partial") => "Partial file saved · Record again",
                    _ => "Start Recording (Mic + System)",
                },
                "",
                true,
            ),
            Some("starting") => ("Cancel Recording", "…", true),
            Some("recording") => ("Stop Recording", time.as_str(), true),
            Some("finalizing") => ("Saving recording…", "…", false),
            _ => ("Check Recording Status", "?", true),
        };
        self.tray.status(
            label,
            timer,
            enabled,
            v["state"] == "idle" && enabled,
            v["error"].as_str(),
        );
        if v["state"] != "idle" {
            self.poll = Some(Instant::now() + Duration::from_secs(if v.is_null() { 5 } else { 1 }));
        }
        self.session = v;
        if let Some(id) = self.stop_after_poll.take()
            && self.session["id"] == id
            && self.session["state"] != "finalizing"
        {
            self.record("both");
        }
    }
    fn reply(&mut self, ctx: &egui::Context, path: &str, value: Option<Value>) {
        // These operations start the server, so its version may have changed.
        if matches!(path, DEST | NOTE | MEMORY | START | STOP) {
            self.check_server(false);
        }
        match path {
            SERVER => self.tray.server_version(&server_label(value.as_ref())),
            DEST => {
                self.loading = false;
                self.ids = value
                    .as_ref()
                    .and_then(|v| serde_json::from_value(v["ids"].clone()).ok())
                    .unwrap_or_default();
                if !self.ids.contains(&self.destination) {
                    self.destination = value
                        .as_ref()
                        .and_then(|v| v["default"].as_str())
                        .filter(|id| self.ids.iter().any(|s| s == id))
                        .unwrap_or_default()
                        .into();
                }
                self.drafts[1].error = if value.is_none() {
                    "Cannot load notes. Check the CLI and restart the server."
                } else if self.ids.is_empty() {
                    "Configure a notes connection in Sensei first."
                } else {
                    ""
                }
                .into();
            }
            NOTE | MEMORY => {
                let note = path == NOTE;
                let draft = &mut self.drafts[note as usize];
                draft.saving = false;
                if value.is_some() {
                    *draft = Draft::default();
                    if self.note == note {
                        self.hide(ctx)
                    }
                } else {
                    draft.error = "Save unconfirmed. Check Sensei before retrying.".into()
                }
            }
            _ => self.status(value.unwrap_or_default()),
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        // eframe delivers Window::Close as a close request on a later frame.
        // Linux returns to the tray loop when the editor closes.
        if self.quitting {
            return;
        }
        while let Ok(event) = self.rx.try_recv() {
            self.handle(ctx, event);
            if self.quitting {
                return;
            }
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            #[cfg(not(target_os = "linux"))]
            ctx.send_viewport_cmd(Window::CancelClose);
            self.hide(ctx);
        }
        if let Some(next) = self.poll {
            if Instant::now() >= next {
                self.poll_status();
            } else {
                ctx.request_repaint_after(next.saturating_duration_since(Instant::now()))
            }
        }
        if !self.visible {
            ctx.send_viewport_cmd(Window::Visible(false));
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.hide(ctx);
            return;
        }
        let submit = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
        let background = if ctx.style().visuals.dark_mode {
            egui::Color32::from_rgb(31, 32, 35)
        } else {
            egui::Color32::from_rgb(245, 245, 248)
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(background).inner_margin(16))
            .show(ctx, |ui| {
                style::configure(ui);
                if let Some(note) = style::mode_switch(ui, self.note) {
                    self.open(ctx, note);
                }
                let note = self.note;
                let mut discard = false;
                let draft = &mut self.drafts[note as usize];
                ui.add_enabled_ui(!draft.saving, |ui| {
                    ui.horizontal(|ui| {
                        if note {
                            egui::ComboBox::from_id_salt("destination")
                                .width(124.)
                                .truncate()
                                .selected_text(if self.loading {
                                    "Loading…"
                                } else if self.destination.is_empty() {
                                    "Destination"
                                } else {
                                    &self.destination
                                })
                                .show_ui(ui, |ui| {
                                    for id in &self.ids {
                                        ui.selectable_value(&mut self.destination, id.clone(), id);
                                    }
                                });
                        } else {
                            ui.label("Scope");
                        }
                        let hint = if !note {
                            "Global · enter a project to limit scope".into()
                        } else if draft.body.trim().is_empty() {
                            "Title · defaults to first line".into()
                        } else {
                            draft.title()
                        };
                        ui.add(
                            egui::TextEdit::singleline(&mut draft.detail)
                                .id_salt(("detail", note))
                                .margin(egui::Margin::symmetric(9, 6))
                                .min_size(egui::vec2(0., style::BUTTON_HEIGHT))
                                .hint_text(hint)
                                .desired_width(f32::INFINITY),
                        );
                    });
                    if !draft.error.is_empty() {
                        ui.colored_label(ui.visuals().warn_fg_color, &draft.error);
                    }
                    let id = ui.make_persistent_id(("body", note));
                    let focused = self.focus || ui.memory(|m| m.has_focus(id));
                    let border = if focused {
                        egui::Stroke::new(1.5_f32, ui.visuals().selection.stroke.color)
                    } else {
                        ui.visuals().widgets.inactive.bg_stroke
                    };
                    let frame = egui::Frame::new()
                        .fill(ui.visuals().text_edit_bg_color())
                        .stroke(border)
                        .corner_radius(10)
                        .inner_margin(10);
                    // Keep the footer next to the lower edge as the window resizes.
                    let height = (ui.available_height()
                        - style::BUTTON_HEIGHT
                        - ui.spacing().item_spacing.y
                        - frame.total_margin().sum().y)
                        .max(36.);
                    frame.show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt(("scroll", note))
                            .auto_shrink([false, false])
                            .max_height(height)
                            .show(ui, |ui| {
                                let editor = ui.add(
                                    egui::TextEdit::multiline(&mut draft.body)
                                        .id(id)
                                        .frame(false)
                                        .margin(0)
                                        .font(egui::FontId::proportional(15.))
                                        .min_size(egui::vec2(0., height))
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(1)
                                        .hint_text(if note {
                                            "Write a Markdown note…"
                                        } else {
                                            "What should Sensei remember?"
                                        }),
                                );
                                if std::mem::take(&mut self.focus) {
                                    editor.request_focus()
                                }
                            });
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Discard").clicked() {
                            discard = true;
                            return;
                        }
                        if !note {
                            ui.weak(format!("{} / 1,000 bytes", draft.body.len()));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let ready =
                                !draft.saving && (!note || !self.loading && !self.ids.is_empty());
                            let label = if draft.saving {
                                "Saving…"
                            } else if cfg!(target_os = "macos") {
                                "Save   ⌘ Enter"
                            } else {
                                "Save   Ctrl Enter"
                            };
                            let save = egui::Button::new(
                                egui::RichText::new(label)
                                    .strong()
                                    .color(egui::Color32::WHITE),
                            )
                            .fill(style::ACCENT)
                            .stroke(egui::Stroke::NONE);
                            if ui.add_enabled(ready, save).clicked() || submit && ready {
                                match draft.payload(note, &self.destination) {
                                    Ok(body) => {
                                        draft.error.clear();
                                        draft.saving = true;
                                        self.tx.request(if note { NOTE } else { MEMORY }, body)
                                    }
                                    Err(e) => draft.error = e.into(),
                                }
                            }
                        });
                    });
                });
                if discard {
                    *draft = Draft::default();
                    self.hide(ctx);
                }
            });
    }
}

fn instance_lock() -> std::io::Result<std::fs::File> {
    let catalog = std::env::var_os("SENSEI_CATALOG")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".config/sensei/sensei.db")))
        .ok_or_else(|| std::io::Error::other("Missing home directory"))?;
    if let Some(parent) = catalog.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut path = catalog.into_os_string();
    path.push(".desktop.lock");
    let file = std::fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .read(true)
        .open(path)?;
    file.try_lock()?;
    Ok(file)
}

fn main() -> eframe::Result {
    let _instance = match instance_lock() {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(()),
        Err(e) => return Err(eframe::Error::AppCreation(Box::new(e))),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../icons/window.png"))
                    .expect("valid Sensei app icon"),
            )
            .with_inner_size([540., 312.])
            .with_min_inner_size([460., 290.])
            .with_always_on_top()
            .with_active(false),
        centered: true,
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    let options = {
        let mut options = options;
        options.event_loop_builder = Some(Box::new(|builder| {
            use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
            builder
                .with_activation_policy(ActivationPolicy::Accessory)
                .with_activate_ignoring_other_apps(false);
        }));
        options
    };
    #[cfg(target_os = "linux")]
    return run_tray(options);

    #[cfg(not(target_os = "linux"))]
    eframe::run_native(
        "Sensei",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc.egui_ctx.clone())?))),
    )
}

impl App {
    fn new(ctx: egui::Context) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let (tx, rx) = mpsc::channel();
        let tx = Sender(tx, Arc::new(Mutex::new(ctx)));
        let tray = tray::Tray::new(tx.clone())?;

        tx.request(STATUS, Value::Null);
        tx.request(SERVER, Value::Null);
        Ok(App {
            tx,
            rx,
            tray,
            drafts: Default::default(),
            note: false,
            focus: true,
            visible: cfg!(windows),
            quitting: false,
            ids: vec![],
            destination: String::new(),
            loading: false,
            session: Value::Null,
            pending: true,
            stop_after_poll: None,
            poll: None,
            server_checked: Some(Instant::now()),
        })
    }
}

// Wayland cannot hide a mapped winit window. Keep the tray and drafts alive
// between editor sessions, and only run the native window loop on demand.
#[cfg(target_os = "linux")]
fn run_tray(options: eframe::NativeOptions) -> eframe::Result {
    let idle = egui::Context::default();
    let mut app = App::new(idle.clone()).map_err(eframe::Error::AppCreation)?;
    while !app.quitting {
        let event = if let Some(next) = app.poll {
            match app
                .rx
                .recv_timeout(next.saturating_duration_since(Instant::now()))
            {
                Ok(event) => event,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    app.poll_status();
                    continue;
                }
                Err(_) => break,
            }
        } else {
            let Ok(event) = app.rx.recv() else { break };
            event
        };
        app.handle(&egui::Context::default(), event);

        if app.visible {
            eframe::run_native(
                "Sensei",
                options.clone(),
                Box::new(|cc| {
                    *app.tx.1.lock().unwrap() = cc.egui_ctx.clone();
                    Ok(Box::new(&mut app))
                }),
            )?;
            *app.tx.1.lock().unwrap() = idle.clone();
            app.visible = false;
        }
    }
    Ok(())
}

#[cfg(target_os = "linux")]
impl eframe::App for &mut App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if self.visible {
            (**self).update(ctx, frame);
        }
        if !self.visible {
            ctx.send_viewport_cmd(Window::Close);
            ctx.request_repaint();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drafts_validate_before_sending() {
        let mut d = Draft::default();
        assert!(d.payload(false, "").is_err());
        d.body = "\n  First line\nnext".into();
        assert_eq!(d.payload(true, "work").unwrap()["title"], "First line");
        assert!(d.payload(true, "").is_err());
        assert!(d.payload(false, "").unwrap()["scope"].is_null());
        d.body = "é".repeat(501);
        assert!(d.payload(false, "").is_err());
    }
    #[test]
    fn server_label_reports_state() {
        assert_eq!(server_label(None), "Server version unknown");
        assert_eq!(
            server_label(Some(&json!({"running":false}))),
            "Server not running"
        );
        assert_eq!(
            server_label(Some(&json!({"version":"v0.5.0"}))),
            "Server v0.5.0"
        );
    }
}
