// Shared with the CLI's server, which watches its executable the same way.
// The companion retries until it is idle, so it uses only part of it.
#[allow(dead_code)]
#[path = "../../src/server/binary.rs"]
mod binary;
mod browse;
mod client;
#[allow(dead_code)]
#[path = "../../src/companion_ipc.rs"]
mod companion_ipc;
mod editor;
#[cfg(target_os = "linux")]
mod fonts;
mod manage;
#[path = "../../src/omarchy_theme.rs"]
mod omarchy_theme;
mod recording_control;
mod recordings;
mod secrets;
#[cfg(feature = "screenshots")]
mod shots;
mod style;
#[cfg(not(target_os = "linux"))]
mod tray;

use browse::{List, ListEvent};
use editor::{Destinations, Draft, Outcome};
use eframe::egui::{self, ViewportCommand as Window};
use egui_commonmark::CommonMarkCache;
use manage::{Action, Manage, Offer};
use serde_json::{Value, json};
#[cfg(feature = "screenshots")]
pub use shots::render as render_screenshots;
use std::{
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};
use style::{Tone, icon};

#[cfg(not(target_os = "linux"))]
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
    Secrets,
}

const SIZE: [f32; 2] = [860., 560.];
const MIN_SIZE: [f32; 2] = [720., 420.];
/// Draft and editor slots: `[memory, note]`.
const MEMORY_SLOT: usize = 0;
const NOTE_SLOT: usize = 1;

enum Event {
    Action(String),
    Command(companion_ipc::Action, mpsc::SyncSender<&'static str>),
    Reply(&'static str, Option<Value>),
    /// A transcription or summary finished for a recording.
    Generated(&'static str, i64, Option<Value>),
    /// A secrets request finished, with its ticket.
    Secrets(u64, Option<Value>),
    /// An update replaced this companion's executable.
    Updated,
}

/// How often the companion checks whether an update replaced its executable.
const REPLACEMENT_CHECK: Duration = Duration::from_secs(5);

/// On Omarchy, install or update the optional bar widget for this user. This
/// also covers package-managed installs, where pacman cannot write a user's
/// shell configuration. The CLI does nothing on other desktops.
#[cfg(target_os = "linux")]
fn ensure_omarchy_plugin() {
    let Ok(executable) = std::env::current_exe() else {
        return;
    };
    let cli = executable.with_file_name("sensei");
    if !cli.is_file() {
        return;
    }
    thread::spawn(move || {
        let _ = std::process::Command::new(cli)
            .args(["omarchy", "install-plugin", "--auto", "--enable"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    });
}

/// Report, until this process exits, that an update replaced its executable.
fn watch_executable(tx: Sender) {
    let Some(mut executable) = binary::Watch::current() else {
        return;
    };
    thread::spawn(move || {
        loop {
            thread::sleep(REPLACEMENT_CHECK);
            if executable.replaced() {
                tx.send(Event::Updated);
            }
        }
    });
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
    /// Run a secrets request, which the user can cancel.
    fn secrets(&self, request: secrets::Request) {
        let tx = self.clone();
        thread::spawn(move || {
            let value = client::call_with(request.path, request.body, &request.cancel);
            tx.send(Event::Secrets(request.ticket, value))
        });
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
#[cfg(not(target_os = "linux"))]
const SERVER: &str = "/v1/status";

#[cfg(any(test, not(target_os = "linux")))]
fn server_label(value: Option<&Value>) -> String {
    match value {
        None => "Server unknown".into(),
        Some(v) if v["running"] == false => "Server not running".into(),
        Some(v) => format!("Server {}", v["version"].as_str().unwrap_or("unknown")),
    }
}

/// A memory's heading, from its scope. The text itself follows it.
fn memory_title(scope: Option<&str>) -> String {
    match scope.map(str::trim) {
        None | Some("" | "Global" | "global") => "Global memory".into(),
        Some(project) => format!("Memory for {project}"),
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
    #[cfg(not(target_os = "linux"))]
    tray: Option<tray::Tray>,
    _commands: Option<companion_ipc::Listener>,
    theme: omarchy_theme::ThemeLoader,
    #[cfg(target_os = "linux")]
    fonts: fonts::Fonts,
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
    secrets: secrets::Secrets,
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
    record_control: recording_control::Control,
    /// The recording notice the user dismissed.
    dismissed: Option<String>,
    poll: Option<Instant>,
    #[cfg(not(target_os = "linux"))]
    server_checked: Option<Instant>,
    /// Set once this companion has asked its updated executable to replace it.
    replacing: bool,
}

impl App {
    #[cfg(not(target_os = "linux"))]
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
            Event::Command(action, ack) => {
                let reply = if action == companion_ipc::Action::Record && self.record_control.busy()
                {
                    "busy"
                } else {
                    match action {
                        companion_ipc::Action::Select(target) => self.select_recent(ctx, target),
                        companion_ipc::Action::Ping => {}
                        _ => self.handle(ctx, Event::Action(action.name().into())),
                    }
                    "ok"
                };
                let _ = ack.send(reply);
            }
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
                // Bring to Front, which the tray enables only while the window is shown.
                "raise" if self.visible => self.raise(ctx),
                "raise" => {}
                "show" if self.visible => {
                    self.quick = false;
                    self.raise(ctx);
                }
                "toggle" | "show" => {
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
                #[cfg(not(target_os = "linux"))]
                "server-version" => self.check_server(true),
                _ => {}
            },
            Event::Reply(path, value) => self.reply(ctx, path, value),
            Event::Generated(path, id, value) => {
                if self.recordings.generated(path, id, value) {
                    self.load(Mode::Recordings);
                }
            }
            Event::Secrets(ticket, value) => {
                self.secrets.reply(ticket, value);
                self.send_secrets();
            }
            // Reported again every few seconds, so a busy companion retries.
            Event::Updated => {
                if !self.replacing && self.idle() {
                    self.replacing = client::replace_companion();
                }
            }
        }
    }

    /// Whether restarting would lose nothing: the window is hidden, no
    /// request is running and no draft holds text. Recordings run in the
    /// server, so a restart never interrupts one.
    fn idle(&self) -> bool {
        !self.visible
            && !self.pending
            && !self.record_control.busy()
            && !self.recordings.busy()
            && !self.note_manage.busy()
            && !self.memory_manage.busy()
            && !self.secrets.busy()
            && self.drafts.iter().all(|draft| {
                !draft.saving && draft.body.trim().is_empty() && draft.detail.trim().is_empty()
            })
    }

    fn hide(&mut self, ctx: &egui::Context) {
        self.visible = false;
        self.quick = false;
        #[cfg(not(target_os = "linux"))]
        if let Some(tray) = &self.tray {
            tray.window_shown(false);
        }
        ctx.send_viewport_cmd(Window::Visible(false));
    }

    fn select_recent(&mut self, ctx: &egui::Context, target: companion_ipc::Selection) {
        self.quick = false;
        match target {
            companion_ipc::Selection::Recording(_) => {
                self.recordings.clear_detail();
                self.recordings.list.select_on_load(target);
                self.open(ctx, Mode::Recordings);
            }
            companion_ipc::Selection::Note { .. } => {
                self.adding[NOTE_SLOT] = false;
                self.note_manage.reset();
                self.note = None;
                self.note_error = false;
                self.notes.select_on_load(target);
                self.open(ctx, Mode::Notes);
            }
        }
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
            Mode::Secrets => {
                if self.secrets.needs_load() {
                    self.secrets.load();
                    self.send_secrets();
                }
            }
        }
    }

    fn send_secrets(&mut self) {
        for request in self.secrets.requests.drain(..) {
            self.tx.secrets(request);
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
        #[cfg(not(target_os = "linux"))]
        if let Some(tray) = &self.tray {
            tray.window_shown(true);
        }
        self.raise(ctx);
        self.load(mode);
    }

    /// Show the window in front of other apps.
    fn raise(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(Window::Visible(true));
        ctx.send_viewport_cmd(Window::Minimized(false));
        ctx.send_viewport_cmd(Window::Focus);
        ctx.request_repaint();
    }

    fn record(&mut self, source: &'static str) {
        if self.record_control.begin(self.pending, source) && !self.pending {
            self.poll_status();
        }
    }
    fn status(&mut self, v: Value) {
        self.pending = false;
        // A finished recording belongs in the recordings list.
        if self.visible
            && self.mode == Mode::Recordings
            && v["state"] == "idle"
            && !self.session["state"].is_null()
            && self.session["state"] != "idle"
            && self.recordings.list.start()
        {
            self.tx.request(recordings::LIST, Value::Null);
        }
        #[cfg(not(target_os = "linux"))]
        if let Some(tray) = &mut self.tray {
            tray.status(&v);
        }
        if v["state"] != "idle" {
            self.poll = Some(Instant::now() + Duration::from_secs(if v.is_null() { 5 } else { 1 }));
        }
        self.session = v;
        self.session_at = Instant::now();
    }
    fn reply(&mut self, ctx: &egui::Context, path: &str, value: Option<Value>) {
        // These operations start the server, so its version may have changed.
        #[cfg(not(target_os = "linux"))]
        if matches!(path, NOTE | MEMORY | START | STOP) {
            self.check_server(false);
        }
        match path {
            #[cfg(not(target_os = "linux"))]
            SERVER => {
                if let Some(tray) = &self.tray {
                    tray.server_version(&server_label(value.as_ref()));
                }
            }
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
                if let Some(companion_ipc::Selection::Note { destination, .. }) = self.notes.pending
                {
                    let Some(id) = self
                        .ids
                        .iter()
                        .find(|id| companion_ipc::fingerprint(id) == destination)
                    else {
                        self.notes.pending = None;
                        self.notes.error = "Cannot open this note’s destination.".into();
                        return;
                    };
                    self.destination.clone_from(id);
                } else if !self.ids.contains(&self.destination) {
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
                if self.notes.pending.is_some() && self.loading {
                    // Wait for the panel's destination before resolving the note.
                    self.notes.loading = false;
                    return;
                }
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
            STATUS | START | STOP => {
                let status = value.unwrap_or_default();
                let next = self.record_control.reply(path, &status);
                self.status(status);
                if let Some((path, body)) = next {
                    self.pending = true;
                    self.poll = None;
                    self.tx.request(path, body);
                }
            }
            _ => {}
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

    /// The recording control at the right of the top row: Record, with a menu
    /// for system audio alone, or the running recording with its timer and
    /// Stop. Returns the action to run.
    fn record_control(&self, ui: &mut egui::Ui) -> Option<&'static str> {
        let session = &self.session;
        let busy = self.pending;
        let mut action = None;
        let state = session["state"].as_str();
        if let Some("recording" | "starting" | "finalizing") = state {
            egui::Frame::new()
                .fill(style::recording_color(ui).gamma_multiply(0.14))
                .corner_radius(8)
                // Inset Stop the way the tab switch insets its tabs.
                .inner_margin(egui::Margin {
                    left: 10,
                    right: 3,
                    top: 3,
                    bottom: 3,
                })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.set_min_height(style::control_height(ui));
                        match state {
                            Some("recording") => {
                                let seconds = session["seconds"].as_u64().unwrap_or_default()
                                    + self.session_at.elapsed().as_secs();
                                ui.label(
                                    style::icon_text(icon::RECORD)
                                        .size(style::text_size(ui, 16.))
                                        .color(style::recording_color(ui)),
                                );
                                ui.label(
                                    egui::RichText::new(recordings::clock(seconds as f64))
                                        .monospace()
                                        .strong(),
                                );
                                ui.ctx().request_repaint_after(Duration::from_millis(250));
                            }
                            Some("starting") => {
                                ui.spinner();
                                ui.label("Starting…");
                            }
                            _ => {
                                ui.spinner();
                                ui.label("Saving…");
                                // Pad the right edge as Stop would.
                                ui.add_space(7.);
                            }
                        }
                        let stop = match state {
                            Some("recording") => Some(style::danger(ui, icon::STOP, "Stop")),
                            Some("starting") => Some(style::danger(ui, icon::X, "Cancel")),
                            _ => None,
                        };
                        if let Some(stop) = stop
                            && ui.add_enabled(!busy, stop).clicked()
                        {
                            action = Some("both");
                        }
                    });
                });
            return action;
        }
        if state == Some("idle") {
            let available = session["available"] != false;
            let tip = if available {
                "Record the microphone and system audio"
            } else {
                session["error"]
                    .as_str()
                    .unwrap_or("Recording is unavailable")
            };
            // A split button, drawn right to left: the menu, then Record.
            ui.spacing_mut().item_spacing.x = 1.;
            let enabled = available && !busy;
            let caret = style::primary(ui, icon::CARET_DOWN, "")
                .corner_radius(egui::CornerRadius {
                    nw: 0,
                    sw: 0,
                    ne: 8,
                    se: 8,
                })
                .min_size(egui::vec2(
                    28. * style::text_size(ui, 1.),
                    style::bar_height(ui),
                ));
            ui.add_enabled_ui(enabled, |ui| {
                egui::containers::menu::MenuButton::from_button(caret).ui(ui, |ui| {
                    let system =
                        style::with_icon(ui, icon::SPEAKER_HIGH, "Record system audio only");
                    if ui.button(system).clicked() {
                        action = Some("system");
                    }
                });
            });
            let record = style::primary(ui, icon::RECORD, "Record")
                .corner_radius(egui::CornerRadius {
                    nw: 8,
                    sw: 8,
                    ne: 0,
                    se: 0,
                })
                .min_size(egui::vec2(0., style::bar_height(ui)));
            if ui
                .add_enabled(enabled, record)
                .on_hover_text(tip)
                .on_disabled_hover_text(tip)
                .clicked()
            {
                action = Some("both");
            }
        } else if busy {
            ui.weak("Checking…");
            ui.spinner();
        } else {
            let check = egui::Button::new(style::with_icon(ui, icon::ARROW_CLOCKWISE, "Check"))
                .min_size(egui::vec2(0., style::BAR_HEIGHT));
            if ui
                .add(check)
                .on_hover_text("Recording status unknown. Check again.")
                .clicked()
            {
                action = Some("check");
            }
        }
        action
    }

    /// Why recording is unavailable or the last one went wrong, above the
    /// recordings list until dismissed.
    fn recording_notice(&mut self, ctx: &egui::Context, background: egui::Color32) {
        let session = &self.session;
        if session["state"] != "idle" {
            return;
        }
        let error = session["error"].as_str();
        let text = if session["available"] == false {
            error.unwrap_or("Recording is unavailable").to_owned()
        } else {
            match session["outcome"].as_str() {
                Some("failed") => match error {
                    Some(e) => format!("The last recording failed: {e}"),
                    None => "The last recording failed.".into(),
                },
                Some("partial") => "The last recording saved a partial file.".into(),
                _ => return,
            }
        };
        let key = format!("{}:{text}", session["id"]);
        if self.dismissed.as_deref() == Some(key.as_str()) {
            return;
        }
        let mut dismiss = false;
        egui::TopBottomPanel::top("recording-notice")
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
                style::callout(ui, Tone::Warning, &text, |ui| {
                    dismiss = ui.button("Dismiss").clicked();
                });
            });
        if dismiss {
            self.dismissed = Some(key);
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
                Some(&|_| !self.note_manage.busy()),
                |ui, item, selected| {
                    browse::row(
                        ui,
                        &item["id"],
                        item["title"].as_str().unwrap_or("Untitled"),
                        "",
                        item["date"].as_str().unwrap_or_default(),
                        &[],
                        selected,
                    )
                },
            );
        });
        if switched {
            self.notes.pending = None;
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
            Some(ListEvent::Delete { id, select }) => {
                if select {
                    self.adding[NOTE_SLOT] = false;
                    self.quick = false;
                    self.read_note(id.clone());
                }
                self.note_manage.confirm_delete(&id);
            }
            None => {}
        }
        let mut outcome = None;
        let mut picked = false;
        let mut action = None;
        let mut add = false;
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
                let list = &self.notes;
                if list.items.is_empty() && !list.loading && list.error.is_empty() {
                    add = style::empty_state(
                        ui,
                        Some(icon::NOTE),
                        "No notes yet",
                        &format!("Write one and it’s saved to {}.", self.notes_for),
                        |ui| ui.add(style::primary(ui, icon::PLUS, "New note")).clicked(),
                    );
                } else {
                    style::empty_state(
                        ui,
                        Some(icon::NOTE),
                        "No note selected",
                        "Choose one from the list.",
                        |_| {},
                    );
                }
                return;
            };
            let prompt = format!(
                "Delete this note from {}? Notion moves it to its trash.",
                self.notes_for
            );
            let markdown = self.note.as_ref().and_then(|n| n["markdown"].as_str());
            let offer = Offer {
                rename: true,
                delete: Some(&prompt),
                copy: markdown,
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
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .id_salt(("note", item["id"].to_string()))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            style::markdown(ui, &mut self.markdown, markdown);
                        });
                }
                None if self.note_error => {
                    style::notice(ui, Tone::Warning, "Cannot load this note.");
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
        if add {
            self.adding[NOTE_SLOT] = true;
            self.focus = true;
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
                Some(&|_| !self.memory_manage.busy()),
                |ui, item, selected| {
                    let scope = item["scope"].as_str().unwrap_or("Global");
                    let date = item["date"].as_str().unwrap_or_default();
                    browse::row(
                        ui,
                        &item["id"],
                        first_line(item["text"].as_str().unwrap_or_default()),
                        "",
                        &format!("{scope} · {date}"),
                        &[],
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
            Some(ListEvent::Delete { id, .. }) => {
                self.adding[MEMORY_SLOT] = false;
                self.quick = false;
                self.memory_manage.confirm_delete(&id);
            }
            None => {}
        }
        let mut outcome = None;
        let mut delete = None;
        let mut add = false;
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
                let list = &self.memories;
                if list.items.is_empty() && !list.loading && list.error.is_empty() {
                    add = style::empty_state(
                        ui,
                        Some(icon::BRAIN),
                        "No memories yet",
                        "Memories are facts and preferences Sensei keeps for your agents.",
                        |ui| {
                            ui.add(style::primary(ui, icon::PLUS, "New memory"))
                                .clicked()
                        },
                    );
                } else {
                    style::empty_state(
                        ui,
                        Some(icon::BRAIN),
                        "No memory selected",
                        "Choose one from the list.",
                        |_| {},
                    );
                }
                return;
            };
            let text = item["text"].as_str().unwrap_or_default();
            let offer = Offer {
                rename: false,
                delete: Some("Delete this memory? This cannot be undone."),
                copy: Some(text),
            };
            let title = memory_title(item["scope"].as_str());
            if let Some(Action::Delete) = self.memory_manage.heading(
                ui,
                &item["id"],
                &title,
                item["date"].as_str().unwrap_or_default(),
                offer,
            ) {
                delete = Some(json!({"id": item["id"], "revision": item["revision"]}));
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt(("memory", item["id"].to_string()))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(text).size(style::text_size(ui, 15.)))
                            .wrap()
                            .selectable(true),
                    );
                });
        });
        if let Some(body) = delete {
            self.memory_manage.started(&body["id"], &Action::Delete);
            self.tx.request(MEMORY_DELETE, body);
        }
        if add {
            self.adding[MEMORY_SLOT] = true;
            self.focus = true;
        }
        self.save(false, outcome, ctx);
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.update_ui(ctx);
    }
}

impl App {
    fn update_ui(&mut self, ctx: &egui::Context) {
        // eframe delivers Window::Close as a close request on a later frame.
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
            #[cfg(target_os = "linux")]
            {
                self.quitting = true;
                return;
            }
            #[cfg(not(target_os = "linux"))]
            {
                ctx.send_viewport_cmd(Window::CancelClose);
                self.hide(ctx);
            }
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
        if self.level != Some(self.quick) {
            self.level = Some(self.quick);
            ctx.send_viewport_cmd(Window::WindowLevel(if self.quick {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));
        }
        let requested = match self.mode {
            Mode::Recordings => self.recordings.list.requested,
            Mode::Notes => self.notes.requested,
            Mode::Memories => self.memories.requested,
            Mode::Secrets => self.secrets.list.requested,
        };
        if !requested {
            self.load(self.mode);
        }
        ctx.request_repaint_after(omarchy_theme::REFRESH_INTERVAL);
        let theme = self.theme.refresh();
        #[cfg(target_os = "linux")]
        self.fonts.refresh(ctx, theme.is_some());
        style::configure_context(ctx, theme);
        let record = self.draw_window(ctx, style::TOP_INSET, cfg!(target_os = "macos"));
        match record {
            Some("check") => self.poll_status(),
            Some(source) => self.record(source),
            None => {}
        }
        // Keep the recording control current while the window is open.
        if self.poll.is_none() && !self.pending {
            self.poll = Some(Instant::now() + Duration::from_secs(5));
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

impl App {
    /// Draw the companion window panels and active tab. Returns any recording
    /// button action triggered from the top row.
    fn draw_window(
        &mut self,
        ctx: &egui::Context,
        top_inset: (i8, i8),
        draggable_bar: bool,
    ) -> Option<&'static str> {
        let background = style::background(&ctx.style().visuals);
        let mut record = None;
        egui::TopBottomPanel::top("mode")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(background)
                    .inner_margin(egui::Margin {
                        left: top_inset.0,
                        right: 16,
                        top: top_inset.1,
                        bottom: 12,
                    }),
            )
            .show(ctx, |ui| {
                // The row's empty space moves the window, as a title bar would.
                // Registered first, so the controls drawn over it take their clicks.
                if draggable_bar {
                    let bar = ui.interact(
                        ui.clip_rect(),
                        ui.id().with("title-bar"),
                        egui::Sense::click_and_drag(),
                    );
                    if bar.double_clicked() {
                        let zoomed = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
                        ctx.send_viewport_cmd(Window::Maximized(!zoomed));
                    } else if bar.drag_started() {
                        ctx.send_viewport_cmd(Window::StartDrag);
                    }
                }
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        record = self.record_control(ui);
                        ui.add_space(12.);
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            if let Some(mode) = style::mode_switch(ui, self.mode) {
                                self.quick = false;
                                self.open(ctx, mode);
                            }
                        });
                    });
                });
            });
        let adding = match self.mode {
            Mode::Notes => self.adding[NOTE_SLOT],
            Mode::Memories => self.adding[MEMORY_SLOT],
            Mode::Recordings | Mode::Secrets => false,
        };
        let submit =
            adding && ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
        if self.mode == Mode::Recordings {
            self.recording_notice(ctx, background);
        }
        match self.mode {
            Mode::Recordings => match self.recordings.show(ctx, background) {
                Some(ListEvent::Refresh) => self.load(Mode::Recordings),
                Some(ListEvent::Select(id) | ListEvent::Delete { id, select: true }) => {
                    self.tx.request(recordings::DETAIL, recordings::ask(&id))
                }
                _ => {}
            },
            Mode::Notes => self.notes_tab(ctx, background, submit),
            Mode::Memories => self.memories_tab(ctx, background, submit),
            Mode::Secrets => {
                self.secrets.show(ctx, background);
                self.send_secrets();
            }
        }
        record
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
    let paths = companion_ipc::Paths::discover()?;
    let file = std::fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .read(true)
        .open(paths.sidecar(".desktop.lock"))?;
    file.try_lock()?;
    // Write it whole before it appears, so a reader never sees a partial PID.
    let pid = paths.sidecar(".desktop.pid");
    let staged = paths.sidecar(".desktop.pid.tmp");
    std::fs::write(&staged, std::process::id().to_string())?;
    std::fs::rename(&staged, &pid)?;
    Ok(Instance { _lock: file, pid })
}

pub fn run() -> eframe::Result {
    #[cfg(target_os = "linux")]
    let background = std::env::args_os().any(|arg| arg == "--background");
    let _instance = match instance_lock() {
        Ok(instance) => instance,
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
            #[cfg(target_os = "linux")]
            if !background {
                show_running().map_err(|e| eframe::Error::AppCreation(Box::new(e)))?;
            }
            return Ok(());
        }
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
            .with_active(cfg!(target_os = "linux")),
        centered: true,
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    let options = {
        let mut options = options;
        // Draw under a transparent title bar, keeping only the window buttons,
        // which then sit over the left of the top row.
        options.viewport = options
            .viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false)
            .with_titlebar_buttons_shown(true);
        options.event_loop_builder = Some(Box::new(|builder| {
            use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
            builder
                .with_activation_policy(ActivationPolicy::Accessory)
                .with_activate_ignoring_other_apps(false);
        }));
        options
    };
    #[cfg(target_os = "linux")]
    return run_linux(options, background);

    #[cfg(not(target_os = "linux"))]
    eframe::run_native(
        "Sensei",
        options,
        Box::new(|cc| {
            style::install_fonts(&cc.egui_ctx);
            #[cfg(target_os = "macos")]
            unified_title_bar(cc);
            Ok(Box::new(App::new(cc.egui_ctx.clone())?))
        }),
    )
}

/// Give the window an empty unified toolbar. Its taller title band moves the
/// window buttons down, in line with the tab row drawn beneath them.
#[cfg(target_os = "macos")]
fn unified_title_bar(window: &impl raw_window_handle::HasWindowHandle) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSToolbar, NSView, NSWindowToolbarStyle};
    use raw_window_handle::RawWindowHandle;
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return;
    };
    // SAFETY: the handle points at the window's live content view, which
    // outlives this call on the main thread.
    let view: &NSView = unsafe { handle.ns_view.cast().as_ref() };
    let Some(window) = view.window() else {
        return;
    };
    let toolbar = NSToolbar::new(mtm);
    window.setToolbar(Some(&toolbar));
    window.setToolbarStyle(NSWindowToolbarStyle::Unified);
}

impl App {
    fn new(ctx: egui::Context) -> Result<Self, Box<dyn std::error::Error + Send + Sync>> {
        let mut app = Self::state(ctx);
        let tx = app.tx.clone();
        #[cfg(not(target_os = "linux"))]
        {
            app.tray = tray::optional(tx.clone());
            if let Some(tray) = &app.tray {
                tray.window_shown(false);
            }
            tx.request(SERVER, Value::Null);
        }
        let commands = tx.clone();
        app._commands = Some(companion_ipc::Listener::bind(
            companion_ipc::Paths::discover()?.endpoint()?,
            move |action| {
                let (ack, reply) = mpsc::sync_channel(1);
                commands.send(Event::Command(action, ack));
                reply
                    .recv_timeout(companion_ipc::ACK_TIMEOUT)
                    .unwrap_or("unconfirmed")
            },
        )?);

        tx.request(STATUS, Value::Null);
        #[cfg(target_os = "linux")]
        ensure_omarchy_plugin();
        watch_executable(tx.clone());
        Ok(app)
    }

    fn state(ctx: egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let tx = Sender(tx, Arc::new(Mutex::new(ctx)));
        App {
            tx,
            rx,
            #[cfg(not(target_os = "linux"))]
            tray: None,
            _commands: None,
            theme: omarchy_theme::ThemeLoader::new(),
            #[cfg(target_os = "linux")]
            fonts: Default::default(),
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
            secrets: Default::default(),
            markdown: Default::default(),
            focus: true,
            visible: false,
            quitting: false,
            ids: vec![],
            destination: String::new(),
            loading: false,
            session: Value::Null,
            session_at: Instant::now(),
            pending: true,
            record_control: Default::default(),
            dismissed: None,
            poll: None,
            #[cfg(not(target_os = "linux"))]
            server_checked: Some(Instant::now()),
            replacing: false,
        }
    }
}

#[cfg(target_os = "linux")]
fn show_running() -> std::io::Result<()> {
    let endpoint = companion_ipc::Paths::discover()?.endpoint()?;
    let stream = std::os::unix::net::UnixStream::connect(endpoint)?;
    companion_ipc::request(stream, companion_ipc::Action::Show)?;
    Ok(())
}

// Wayland cannot hide a mapped winit window. Esc and toggle end the native
// window loop but keep drafts and the command listener alive until reopened.
#[cfg(target_os = "linux")]
fn run_linux(mut options: eframe::NativeOptions, background: bool) -> eframe::Result {
    options.viewport = options.viewport.with_app_id("com.iwonderdesigns.sensei");
    let idle = egui::Context::default();
    let mut app = App::new(idle.clone()).map_err(eframe::Error::AppCreation)?;
    if !background {
        app.tx.send(Event::Action("show".into()));
    }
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
                    style::install_fonts(&cc.egui_ctx);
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

    #[cfg(target_os = "linux")]
    #[test]
    fn native_close_quits_but_toggle_keeps_the_companion_running() {
        let ctx = egui::Context::default();
        let mut app = App::state(ctx.clone());
        app.visible = true;
        app.handle(&ctx, Event::Action("toggle".into()));
        assert!(!app.visible && !app.quitting);

        app.visible = true;
        let mut input = egui::RawInput::default();
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .events
            .push(egui::ViewportEvent::Close);
        let _ = ctx.run(input, |ctx| app.update_ui(ctx));
        assert!(app.quitting);
    }

    #[test]
    fn recent_items_open_in_the_full_window_and_resolve_after_reload() {
        use companion_ipc::{Action, Selection, fingerprint};
        let ctx = egui::Context::default();
        let mut app = App::state(ctx.clone());
        app.recordings.list.loading = true;
        let (ack, reply) = mpsc::sync_channel(1);
        app.handle(
            &ctx,
            Event::Command(Action::Select(Selection::Recording(42)), ack),
        );
        assert_eq!(reply.try_recv().unwrap(), "ok");
        assert!(app.visible);
        assert_eq!(app.mode, Mode::Recordings);
        assert_eq!(
            app.recordings
                .listed(Some(json!({"recordings": [{"id": 9}, {"id": 42}]}))),
            Some(json!(42))
        );

        app.quick = true;
        app.adding[NOTE_SLOT] = true;
        app.drafts[NOTE_SLOT].body = "Draft".into();
        app.loading = true;
        app.destination = "home".into();
        app.notes_for = "home".into();
        let target = Selection::Note {
            destination: fingerprint("work"),
            id: fingerprint("b"),
        };
        app.select_recent(&ctx, target);
        assert_eq!(app.mode, Mode::Notes);
        assert!(!app.quick && !app.adding[NOTE_SLOT]);
        assert_eq!(app.drafts[NOTE_SLOT].body, "Draft");
        app.reply(
            &ctx,
            NOTE_LIST,
            Some(json!({"destination":"home", "notes":[{"id":"b"}]})),
        );
        assert_eq!(app.notes.pending, Some(target));
        // Simulate the destination's list already being in flight.
        app.notes_for = "work".into();
        app.notes.loading = true;
        app.reply(
            &ctx,
            DEST,
            Some(json!({"ids":["home","work"], "default":"home"})),
        );
        assert_eq!(app.destination, "work");
        let items = vec![
            json!({"id":"a","title":"Same"}),
            json!({"id":"b","title":"Same"}),
        ];
        assert_eq!(app.notes.loaded(Some(items), ""), Some(json!("b")));
        app.notes.select_on_load(target);
        assert_eq!(app.notes.loaded(Some(vec![json!({"id":"a"})]), ""), None);
        assert!(!app.notes.error.is_empty());
    }

    #[test]
    fn command_acknowledgements_preserve_drafts_and_report_busy_recording() {
        let ctx = egui::Context::default();
        let mut app = App::state(ctx.clone());
        app.loading = true;
        app.memories.requested = true;
        app.drafts[NOTE_SLOT].body = "Unsaved note".into();
        app.drafts[MEMORY_SLOT].body = "Unsaved memory".into();
        for (action, visible, mode) in [
            (companion_ipc::Action::Note, true, Mode::Notes),
            (companion_ipc::Action::Show, true, Mode::Notes),
            (companion_ipc::Action::Toggle, false, Mode::Notes),
            (companion_ipc::Action::Show, true, Mode::Notes),
            (companion_ipc::Action::Memory, true, Mode::Memories),
            (companion_ipc::Action::Toggle, false, Mode::Memories),
            (companion_ipc::Action::Note, true, Mode::Notes),
        ] {
            let (ack, reply) = mpsc::sync_channel(1);
            app.handle(&ctx, Event::Command(action, ack));
            assert_eq!(reply.try_recv().unwrap(), "ok");
            assert_eq!(app.visible, visible);
            assert_eq!(app.mode, mode);
            assert_eq!(app.drafts[NOTE_SLOT].body, "Unsaved note");
            assert_eq!(app.drafts[MEMORY_SLOT].body, "Unsaved memory");
        }
        app.quick = true;
        let (ack, reply) = mpsc::sync_channel(1);
        app.handle(&ctx, Event::Command(companion_ipc::Action::Show, ack));
        assert_eq!(reply.try_recv().unwrap(), "ok");
        assert!(app.visible);
        assert!(!app.quick);
        app.record_control = recording_control::Control::Changing;
        let (ack, reply) = mpsc::sync_channel(1);
        app.handle(&ctx, Event::Command(companion_ipc::Action::Record, ack));
        assert_eq!(reply.try_recv().unwrap(), "busy");
        assert_eq!(app.record_control, recording_control::Control::Changing);
    }

    #[test]
    fn failed_save_keeps_the_editor_and_its_draft() {
        let ctx = egui::Context::default();
        let mut app = App::state(ctx.clone());
        app.quick = true;
        app.visible = true;
        app.mode = Mode::Notes;
        app.adding[NOTE_SLOT] = true;
        app.drafts[NOTE_SLOT].body = "Keep this draft".into();
        app.drafts[NOTE_SLOT].saving = true;
        app.reply(&ctx, NOTE, None);
        assert!(app.visible && app.adding[NOTE_SLOT]);
        assert_eq!(app.drafts[NOTE_SLOT].body, "Keep this draft");
        assert!(!app.drafts[NOTE_SLOT].saving);
        assert!(app.drafts[NOTE_SLOT].error.contains("unconfirmed"));
    }
    #[test]
    fn first_line_skips_blank_lines() {
        assert_eq!(first_line("\n  Remember this \nmore"), "Remember this");
        assert_eq!(first_line(""), "");
    }
    #[test]
    fn memory_title_names_the_scope() {
        assert_eq!(memory_title(None), "Global memory");
        assert_eq!(memory_title(Some("Global")), "Global memory");
        assert_eq!(memory_title(Some("sensei")), "Memory for sensei");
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
