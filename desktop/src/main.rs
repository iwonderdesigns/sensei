#![cfg_attr(windows, windows_subsystem = "windows")]
mod browse;
mod client;
mod editor;
mod manage;
mod recordings;
mod style;
mod tray;
use browse::{List, ListEvent};
use editor::{Destinations, Draft, Outcome};
use eframe::egui::{self, ViewportCommand as Window};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use manage::{Action, Manage, Offer};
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

/// The window's tabs, in the order the switch shows them.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Mode {
    Recordings,
    Notes,
    Memories,
}

const SIZE: [f32; 2] = [860., 560.];
const MIN_SIZE: [f32; 2] = [680., 420.];
/// Draft and editor slots: `[memory, note]`.
const MEMORY_SLOT: usize = 0;
const NOTE_SLOT: usize = 1;

enum Event {
    Action(String),
    Reply(&'static str, Option<Value>),
    /// A transcription or summary finished for a recording.
    Generated(&'static str, i64, Option<Value>),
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
    /// Run a transcription or summary, which can take minutes, beside other requests.
    fn generate(&self, path: &'static str, id: i64) {
        let tx = self.clone();
        thread::spawn(move || {
            let value = client::call(path, json!({"id": id}));
            tx.send(Event::Generated(path, id, value))
        });
    }
}

const DEST: &str = "/v1/notes/destinations";
const NOTE: &str = "/v1/notes";
const NOTE_LIST: &str = "/v1/notes/list";
const NOTE_READ: &str = "/v1/notes/read";
const NOTE_RENAME: &str = "/v1/notes/rename";
const NOTE_DELETE: &str = "/v1/notes/delete";
const MEMORY_DELETE: &str = "/v1/memory/delete";
const MEMORY: &str = "/v1/memory/add";
const MEMORY_LIST: &str = "/v1/memory/list";
const STATUS: &str = "/v1/recordings/status";
const START: &str = "/v1/recordings/start";
const STOP: &str = "/v1/recordings/stop";
const SERVER: &str = "/v1/status";

fn server_label(value: Option<&Value>) -> String {
    match value {
        None => "Server unknown".into(),
        Some(v) if v["running"] == false => "Server not running".into(),
        Some(v) => format!("Server {}", v["version"].as_str().unwrap_or("unknown")),
    }
}

/// The first nonempty line, for a list row.
fn first_line(text: &str) -> &str {
    text.lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default()
}

struct App {
    tx: Sender,
    rx: mpsc::Receiver<Event>,
    tray: tray::Tray,
    drafts: [Draft; 2],
    /// Whether each tab shows its editor in place of the details.
    adding: [bool; 2],
    mode: Mode,
    /// Opened by a capture shortcut: float above other apps and hide on save.
    quick: bool,
    /// The window level last applied; None until the window exists.
    level: Option<bool>,
    recordings: recordings::Recordings,
    notes: List,
    /// The destination whose notes the list shows.
    notes_for: String,
    note: Option<Value>,
    note_error: bool,
    note_manage: Manage,
    memories: List,
    memory_manage: Manage,
    markdown: CommonMarkCache,
    focus: bool,
    visible: bool,
    quitting: bool,
    ids: Vec<String>,
    destination: String,
    loading: bool,
    session: Value,
    /// When `session` arrived, to advance its elapsed time between polls.
    session_at: Instant,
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
                "note" | "memory" => {
                    self.quick = true;
                    let (mode, slot) = if a == "note" {
                        (Mode::Notes, NOTE_SLOT)
                    } else {
                        (Mode::Memories, MEMORY_SLOT)
                    };
                    self.adding[slot] = true;
                    self.open(ctx, mode);
                }
                "toggle" if self.visible => self.hide(ctx),
                "toggle" => {
                    self.quick = false;
                    self.open(ctx, self.mode);
                }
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
            Event::Generated(path, id, value) => {
                if self.recordings.generated(path, id, value) {
                    self.load(Mode::Recordings);
                }
            }
        }
    }

    fn hide(&mut self, ctx: &egui::Context) {
        self.visible = false;
        self.quick = false;
        ctx.send_viewport_cmd(Window::Visible(false));
    }

    /// Reload a tab's list. Notes reload their destinations first.
    fn load(&mut self, mode: Mode) {
        match mode {
            Mode::Recordings => {
                if self.recordings.list.start() {
                    self.tx.request(recordings::LIST, Value::Null);
                }
                // Catch a recording started from the CLI or TUI.
                if !self.pending {
                    self.poll_status();
                }
            }
            Mode::Notes => {
                self.notes.requested = true;
                if !std::mem::replace(&mut self.loading, true) {
                    self.tx.request(DEST, Value::Null);
                }
            }
            Mode::Memories => {
                if self.memories.start() {
                    self.tx.request(MEMORY_LIST, Value::Null);
                }
            }
        }
    }

    fn load_notes(&mut self) {
        if self.destination.is_empty() {
            return;
        }
        if self.notes_for != self.destination {
            // A different destination: drop its list, and any reply still
            // on the way for the old one.
            self.notes_for = self.destination.clone();
            self.notes.items.clear();
            self.notes.selected = None;
            self.notes.loading = false;
            self.note = None;
        }
        if self.notes.start() {
            self.tx
                .request(NOTE_LIST, json!({"destination": self.destination}));
        }
    }

    fn read_note(&mut self, id: Value) {
        self.note = None;
        self.note_error = false;
        self.tx.request(
            NOTE_READ,
            json!({"destination": self.destination, "id": id}),
        );
    }

    fn open(&mut self, ctx: &egui::Context, mode: Mode) {
        self.mode = mode;
        self.focus = true;
        self.visible = true;
        ctx.send_viewport_cmd(Window::Visible(true));
        ctx.send_viewport_cmd(Window::Minimized(false));
        ctx.send_viewport_cmd(Window::Focus);
        self.load(mode);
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
        // A finished recording belongs in the recordings list.
        if self.visible
            && self.mode == Mode::Recordings
            && v["state"] == "idle"
            && !self.session["state"].is_null()
            && self.session["state"] != "idle"
        {
            self.load(Mode::Recordings);
        }
        let seconds = v["seconds"].as_u64().unwrap_or_default();
        let time = format!("● {:02}:{:02}", seconds / 60, seconds % 60);
        let (label, timer, enabled) = match v["state"].as_str() {
            Some("idle") if v["available"] == false => ("Recording Unavailable", "", false),
            Some("idle") => ("Start Recording", "", true),
            Some("starting") => ("Stop Recording", "…", true),
            Some("recording") => ("Stop Recording", time.as_str(), true),
            Some("finalizing") => ("Saving Recording…", "…", false),
            _ => ("Check Recording Status", "?", true),
        };
        self.tray.status(label, timer, enabled, v["error"].as_str());
        if v["state"] != "idle" {
            self.poll = Some(Instant::now() + Duration::from_secs(if v.is_null() { 5 } else { 1 }));
        }
        self.session = v;
        self.session_at = Instant::now();
        if let Some(id) = self.stop_after_poll.take()
            && self.session["id"] == id
            && self.session["state"] != "finalizing"
        {
            self.record("both");
        }
    }
    fn reply(&mut self, ctx: &egui::Context, path: &str, value: Option<Value>) {
        // These operations start the server, so its version may have changed.
        if matches!(path, NOTE | MEMORY | START | STOP) {
            self.check_server(false);
        }
        match path {
            SERVER => self.tray.server_version(&server_label(value.as_ref())),
            recordings::LIST => {
                if let Some(id) = self.recordings.listed(value) {
                    self.tx.request(recordings::DETAIL, recordings::ask(&id));
                }
            }
            recordings::DETAIL => self.recordings.detailed(value),
            recordings::RENAME | recordings::DELETE => {
                if let Some(id) = self.recordings.manage.finished(value) {
                    let list = &mut self.recordings.list;
                    if path == recordings::DELETE {
                        list.items.retain(|item| item["id"] != id);
                    }
                    list.loading = false;
                    self.load(Mode::Recordings);
                }
            }
            NOTE_RENAME | NOTE_DELETE => {
                if let Some(id) = self.note_manage.finished(value) {
                    if path == NOTE_DELETE {
                        self.notes.items.retain(|item| item["id"] != id);
                    }
                    self.notes.loading = false;
                    self.load_notes();
                }
            }
            MEMORY_DELETE => {
                if let Some(id) = self.memory_manage.finished(value) {
                    self.memories.items.retain(|item| item["id"] != id);
                    self.memories.loading = false;
                    self.load(Mode::Memories);
                }
            }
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
                        .or(self.ids.first().map(String::as_str))
                        .unwrap_or_default()
                        .into();
                }
                self.notes.error = if value.is_none() {
                    "Cannot load notes. Check the Sensei CLI."
                } else if self.ids.is_empty() {
                    "Configure a notes connection in Sensei first."
                } else {
                    ""
                }
                .into();
                self.load_notes();
            }
            NOTE_LIST => {
                // Ignore a reply for a destination that is no longer shown.
                if value
                    .as_ref()
                    .is_some_and(|v| v["destination"] != self.notes_for.as_str())
                {
                    return;
                }
                let items = value.map(|v| v["notes"].as_array().cloned().unwrap_or_default());
                let error = format!(
                    "Cannot load notes from {}. Check the connection in Sensei.",
                    self.notes_for
                );
                if let Some(id) = self.notes.loaded(items, &error) {
                    self.read_note(id);
                }
            }
            NOTE_READ => match value {
                Some(v)
                    if Some(&v["id"]) == self.notes.selected.as_ref()
                        && v["destination"] == self.notes_for.as_str() =>
                {
                    self.note = Some(v)
                }
                Some(_) => {}
                None => self.note_error = true,
            },
            MEMORY_LIST => {
                let items = value.map(|v| v["memories"].as_array().cloned().unwrap_or_default());
                self.memories
                    .loaded(items, "Cannot load memories. Check the Sensei CLI.");
            }
            NOTE | MEMORY => {
                let note = path == NOTE;
                let slot = if note { NOTE_SLOT } else { MEMORY_SLOT };
                let draft = &mut self.drafts[slot];
                draft.saving = false;
                let Some(saved) = value else {
                    draft.error = "Save unconfirmed. Check Sensei before retrying.".into();
                    return;
                };
                *draft = Draft::default();
                self.adding[slot] = false;
                // Show the new entry once the list reloads.
                if note {
                    self.notes.selected = Some(saved["id"].clone());
                    self.notes.loading = false;
                    self.load_notes();
                } else {
                    self.memories.selected = Some(saved["id"].clone());
                    self.memories.loading = false;
                    self.load(Mode::Memories);
                }
                let mode = if note { Mode::Notes } else { Mode::Memories };
                if self.quick && self.mode == mode {
                    self.hide(ctx)
                }
            }
            _ => self.status(value.unwrap_or_default()),
        }
    }

    fn save(&mut self, note: bool, outcome: Option<Outcome>, ctx: &egui::Context) {
        let slot = if note { NOTE_SLOT } else { MEMORY_SLOT };
        match outcome {
            Some(Outcome::Save(body)) => self.tx.request(if note { NOTE } else { MEMORY }, body),
            Some(Outcome::Discard) => {
                self.drafts[slot] = Draft::default();
                self.adding[slot] = false;
                if self.quick {
                    self.hide(ctx);
                }
            }
            None => {}
        }
    }

    /// Recording status and controls, above the recordings list.
    fn recording_bar(&mut self, ctx: &egui::Context, background: egui::Color32) {
        let session = &self.session;
        let state = session["state"].as_str();
        let busy = self.pending;
        let mut action = None;
        egui::TopBottomPanel::top("recording")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(background)
                    .inner_margin(egui::Margin {
                        left: 16,
                        right: 16,
                        top: 0,
                        bottom: 12,
                    }),
            )
            .show(ctx, |ui| {
                let dark = ui.visuals().dark_mode;
                let card = if dark {
                    egui::Color32::from_rgb(42, 43, 47)
                } else {
                    egui::Color32::WHITE
                };
                egui::Frame::new()
                    .fill(card)
                    .stroke(ui.visuals().widgets.inactive.bg_stroke)
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let red = egui::Color32::from_rgb(220, 53, 47);
                            let warn = ui.visuals().warn_fg_color;
                            match state {
                                Some("recording") => {
                                    let seconds = session["seconds"].as_u64().unwrap_or_default()
                                        + self.session_at.elapsed().as_secs();
                                    ui.colored_label(red, "●");
                                    ui.strong("Recording");
                                    ui.label(
                                        egui::RichText::new(recordings::clock(seconds as f64))
                                            .monospace(),
                                    );
                                    ctx.request_repaint_after(Duration::from_millis(250));
                                }
                                Some("starting") => {
                                    ui.spinner();
                                    ui.label("Starting recording…");
                                }
                                Some("finalizing") => {
                                    ui.spinner();
                                    ui.label("Saving recording…");
                                }
                                Some("idle") if session["available"] == false => {
                                    ui.colored_label(
                                        warn,
                                        session["error"]
                                            .as_str()
                                            .unwrap_or("Recording unavailable"),
                                    );
                                }
                                Some("idle") => match session["outcome"].as_str() {
                                    Some("failed") => {
                                        ui.colored_label(
                                            warn,
                                            match session["error"].as_str() {
                                                Some(e) => format!("Last recording failed: {e}"),
                                                None => "Last recording failed".into(),
                                            },
                                        );
                                    }
                                    Some("partial") => {
                                        ui.colored_label(warn, "Partial file saved");
                                    }
                                    _ => {
                                        ui.weak("Not recording");
                                    }
                                },
                                _ if busy => {
                                    ui.spinner();
                                    ui.weak("Checking recording…");
                                }
                                _ => {
                                    ui.weak("Recording status unknown");
                                }
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| match state {
                                    Some("recording" | "starting") => {
                                        let label = if state == Some("starting") {
                                            "Cancel"
                                        } else {
                                            "■  Stop"
                                        };
                                        let stop = egui::Button::new(
                                            egui::RichText::new(label)
                                                .strong()
                                                .color(egui::Color32::WHITE),
                                        )
                                        .fill(red)
                                        .stroke(egui::Stroke::NONE);
                                        if ui.add_enabled(!busy, stop).clicked() {
                                            action = Some("both");
                                        }
                                    }
                                    Some("finalizing") => {}
                                    Some("idle") if session["available"] != false => {
                                        let record = egui::Button::new(
                                            egui::RichText::new("●  Record")
                                                .strong()
                                                .color(egui::Color32::WHITE),
                                        )
                                        .fill(style::ACCENT)
                                        .stroke(egui::Stroke::NONE);
                                        if ui
                                            .add_enabled(!busy, record)
                                            .on_hover_text("Microphone and system audio")
                                            .clicked()
                                        {
                                            action = Some("both");
                                        }
                                        if ui
                                            .add_enabled(
                                                !busy,
                                                egui::Button::new("System audio only"),
                                            )
                                            .clicked()
                                        {
                                            action = Some("system");
                                        }
                                    }
                                    Some("idle") => {}
                                    _ => {
                                        if ui
                                            .add_enabled(!busy, egui::Button::new("Check"))
                                            .clicked()
                                        {
                                            action = Some("check");
                                        }
                                    }
                                },
                            );
                        });
                    });
            });
        match action {
            Some("check") => self.poll_status(),
            Some(source) => self.record(source),
            None => {}
        }
    }

    fn notes_tab(&mut self, ctx: &egui::Context, background: egui::Color32, submit: bool) {
        let mut event = None;
        let mut switched = false;
        browse::side(ctx, background, "notes", |ui| {
            if self.ids.len() > 1 {
                let mut d = Destinations {
                    ids: &self.ids,
                    selected: &mut self.destination,
                    loading: self.loading,
                };
                switched = editor::destination_picker(ui, &mut d, ui.available_width() - 8.);
            }
            event = self.notes.show(
                ui,
                Some("New note"),
                self.adding[NOTE_SLOT],
                "No notes yet.",
                &["title", "date"],
                |ui, item, selected| {
                    browse::row(
                        ui,
                        &item["id"],
                        item["title"].as_str().unwrap_or("Untitled"),
                        "",
                        item["date"].as_str().unwrap_or_default(),
                        selected,
                    )
                },
            );
        });
        if switched {
            self.load_notes();
        }
        match event {
            Some(ListEvent::Refresh) => self.load(Mode::Notes),
            Some(ListEvent::Add) => {
                self.adding[NOTE_SLOT] = true;
                self.focus = true;
            }
            Some(ListEvent::Select(id)) => {
                self.adding[NOTE_SLOT] = false;
                self.quick = false;
                self.note_manage.reset();
                self.read_note(id);
            }
            None => {}
        }
        let mut outcome = None;
        let mut picked = false;
        let mut action = None;
        browse::center(ctx, background, |ui| {
            if self.adding[NOTE_SLOT] {
                let mut d = Destinations {
                    ids: &self.ids,
                    selected: &mut self.destination,
                    loading: self.loading,
                };
                let before = d.selected.clone();
                outcome = editor::show(
                    ui,
                    &mut self.drafts[NOTE_SLOT],
                    Some(&mut d),
                    &mut self.focus,
                    submit,
                );
                picked = *d.selected != before;
                return;
            }
            let Some(item) = self.notes.current().cloned() else {
                ui.centered_and_justified(|ui| ui.weak("Select a note"));
                return;
            };
            let prompt = format!(
                "Delete this note from {}? Notion moves it to its trash.",
                self.notes_for
            );
            let offer = Offer {
                rename: true,
                delete: Some(&prompt),
            };
            if let Some(chosen) = self.note_manage.heading(
                ui,
                &item["id"],
                item["title"].as_str().unwrap_or("Untitled"),
                item["date"].as_str().unwrap_or_default(),
                offer,
            ) {
                action = Some((item["id"].clone(), chosen));
            }
            match &self.note {
                Some(note) => {
                    let markdown = note["markdown"].as_str().unwrap_or_default();
                    if ui.button("Copy").clicked() {
                        ui.ctx().copy_text(markdown.to_owned());
                    }
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt(("note", item["id"].to_string()))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            CommonMarkViewer::new().show(ui, &mut self.markdown, markdown);
                        });
                }
                None if self.note_error => {
                    ui.colored_label(ui.visuals().warn_fg_color, "Cannot load this note.");
                }
                None => {
                    ui.weak("Loading…");
                }
            }
        });
        if picked {
            self.load_notes();
        }
        if let Some((id, action)) = action {
            self.note_manage.started(&id, &action);
            let mut body = json!({"destination": self.notes_for, "id": id});
            let path = match action {
                Action::Rename(title) => {
                    body["title"] = json!(title);
                    NOTE_RENAME
                }
                Action::Delete => NOTE_DELETE,
            };
            self.tx.request(path, body);
        }
        self.save(true, outcome, ctx);
    }

    fn memories_tab(&mut self, ctx: &egui::Context, background: egui::Color32, submit: bool) {
        let mut event = None;
        browse::side(ctx, background, "memories", |ui| {
            event = self.memories.show(
                ui,
                Some("New memory"),
                self.adding[MEMORY_SLOT],
                "No memories yet.",
                &["text", "scope", "date"],
                |ui, item, selected| {
                    let scope = item["scope"].as_str().unwrap_or("Global");
                    let date = item["date"].as_str().unwrap_or_default();
                    browse::row(
                        ui,
                        &item["id"],
                        first_line(item["text"].as_str().unwrap_or_default()),
                        "",
                        &format!("{scope} · {date}"),
                        selected,
                    )
                },
            );
        });
        match event {
            Some(ListEvent::Refresh) => self.load(Mode::Memories),
            Some(ListEvent::Add) => {
                self.adding[MEMORY_SLOT] = true;
                self.focus = true;
            }
            Some(ListEvent::Select(_)) => {
                self.adding[MEMORY_SLOT] = false;
                self.quick = false;
                self.memory_manage.reset();
            }
            None => {}
        }
        let mut outcome = None;
        let mut delete = None;
        browse::center(ctx, background, |ui| {
            if self.adding[MEMORY_SLOT] {
                outcome = editor::show(
                    ui,
                    &mut self.drafts[MEMORY_SLOT],
                    None,
                    &mut self.focus,
                    submit,
                );
                return;
            }
            let Some(item) = self.memories.current() else {
                ui.centered_and_justified(|ui| ui.weak("Select a memory"));
                return;
            };
            let text = item["text"].as_str().unwrap_or_default();
            let offer = Offer {
                rename: false,
                delete: Some("Delete this memory? This cannot be undone."),
            };
            if let Some(Action::Delete) = self.memory_manage.heading(
                ui,
                &item["id"],
                item["scope"].as_str().unwrap_or("Global"),
                item["date"].as_str().unwrap_or_default(),
                offer,
            ) {
                delete = Some(json!({"id": item["id"], "revision": item["revision"]}));
            }
            if ui.button("Copy").clicked() {
                ui.ctx().copy_text(text.to_owned());
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt(("memory", item["id"].to_string()))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(text).size(15.))
                            .wrap()
                            .selectable(true),
                    );
                });
        });
        if let Some(body) = delete {
            self.memory_manage.started(&body["id"], &Action::Delete);
            self.tx.request(MEMORY_DELETE, body);
        }
        self.save(false, outcome, ctx);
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
        // Float above other apps only for a shortcut capture.
        if self.level != Some(self.quick) {
            self.level = Some(self.quick);
            ctx.send_viewport_cmd(Window::WindowLevel(if self.quick {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));
        }
        // A tab loads the first time it is shown, such as at launch on Windows.
        let requested = match self.mode {
            Mode::Recordings => self.recordings.list.requested,
            Mode::Notes => self.notes.requested,
            Mode::Memories => self.memories.requested,
        };
        if !requested {
            self.load(self.mode);
        }
        ctx.style_mut(style::configure);
        let background = if ctx.style().visuals.dark_mode {
            egui::Color32::from_rgb(31, 32, 35)
        } else {
            egui::Color32::from_rgb(245, 245, 248)
        };
        egui::TopBottomPanel::top("mode")
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(background).inner_margin(16))
            .show(ctx, |ui| {
                if let Some(mode) = style::mode_switch(ui, self.mode) {
                    self.quick = false;
                    self.open(ctx, mode);
                }
            });
        let adding = match self.mode {
            Mode::Notes => self.adding[NOTE_SLOT],
            Mode::Memories => self.adding[MEMORY_SLOT],
            Mode::Recordings => false,
        };
        let submit =
            adding && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
        // Keep the recording status current while the Recordings tab is open.
        if self.mode == Mode::Recordings && self.poll.is_none() && !self.pending {
            self.poll = Some(Instant::now() + Duration::from_secs(5));
        }
        if self.mode == Mode::Recordings {
            self.recording_bar(ctx, background);
        }
        match self.mode {
            Mode::Recordings => match self.recordings.show(ctx, background) {
                Some(ListEvent::Refresh) => self.load(Mode::Recordings),
                Some(ListEvent::Select(id)) => {
                    self.tx.request(recordings::DETAIL, recordings::ask(&id))
                }
                _ => {}
            },
            Mode::Notes => self.notes_tab(ctx, background, submit),
            Mode::Memories => self.memories_tab(ctx, background, submit),
        }
        if let Some((id, action)) = self.recordings.action.take() {
            self.recordings.manage.started(&id, &action);
            let (path, body) = match action {
                Action::Rename(name) => (recordings::RENAME, json!({"id": id, "name": name})),
                Action::Delete => (recordings::DELETE, json!({"id": id})),
            };
            self.tx.request(path, body);
        }
        if let Some((path, id)) = self.recordings.generate.take() {
            self.recordings.started(path, id);
            self.tx.generate(path, id);
        }
    }
}

/// Holds the single-instance lock and records this process for
/// `sensei companion stop` and `status`. Both live beside the catalog.
struct Instance {
    _lock: std::fs::File,
    pid: std::path::PathBuf,
}

impl Drop for Instance {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.pid);
    }
}

fn instance_lock() -> std::io::Result<Instance> {
    let catalog = std::env::var_os("SENSEI_CATALOG")
        .filter(|v| !v.is_empty())
        .map(std::path::PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".config/sensei/sensei.db")))
        .ok_or_else(|| std::io::Error::other("Missing home directory"))?;
    if let Some(parent) = catalog.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let sidecar = |suffix: &str| {
        let mut name = catalog.as_os_str().to_owned();
        name.push(suffix);
        std::path::PathBuf::from(name)
    };
    let file = std::fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .read(true)
        .open(sidecar(".desktop.lock"))?;
    file.try_lock()?;
    // Windows blocks reads of a locked file, so the PID gets its own file.
    // Write it whole before it appears, so a reader never sees a partial PID.
    let pid = sidecar(".desktop.pid");
    let staged = sidecar(".desktop.pid.tmp");
    std::fs::write(&staged, std::process::id().to_string())?;
    std::fs::rename(&staged, &pid)?;
    Ok(Instance { _lock: file, pid })
}

fn main() -> eframe::Result {
    let _instance = match instance_lock() {
        Ok(instance) => instance,
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(()),
        Err(e) => return Err(eframe::Error::AppCreation(Box::new(e))),
    };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../icons/window.png"))
                    .expect("valid Sensei app icon"),
            )
            .with_inner_size(SIZE)
            .with_min_inner_size(MIN_SIZE)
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
            adding: [false; 2],
            mode: Mode::Recordings,
            quick: false,
            level: None,
            recordings: Default::default(),
            notes: Default::default(),
            notes_for: String::new(),
            note: None,
            note_error: false,
            note_manage: Default::default(),
            memories: Default::default(),
            memory_manage: Default::default(),
            markdown: Default::default(),
            focus: true,
            visible: cfg!(windows),
            quitting: false,
            ids: vec![],
            destination: String::new(),
            loading: false,
            session: Value::Null,
            session_at: Instant::now(),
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
            app.level = None;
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
    fn first_line_skips_blank_lines() {
        assert_eq!(first_line("\n  Remember this \nmore"), "Remember this");
        assert_eq!(first_line(""), "");
    }
    #[test]
    fn server_label_reports_state() {
        assert_eq!(server_label(None), "Server unknown");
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
