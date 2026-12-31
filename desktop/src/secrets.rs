//! Finds secrets and copies them. The CLI puts a secret on the clipboard
//! itself, so its value never reaches this app and cannot be shown here.
use super::browse::{self, List, ListEvent};
use super::client::Cancel;
use super::editor::{self, Destinations};
use super::style::{self, Tone, icon};
use eframe::egui::{self, RichText, Ui};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

pub const LIST: &str = "/v1/secrets/list";
pub const FIELDS: &str = "/v1/secrets/fields";
pub const COPY: &str = "/v1/secrets/copy";
pub const OPEN: &str = "/v1/secrets/open";

/// How long a request may run before it probably waits for approval.
const SLOW: Duration = Duration::from_millis(1500);
/// How long the result of copying stays on screen.
const NOTICE: Duration = Duration::from_secs(6);

/// A request for the app to send. Its reply comes back with the ticket.
pub struct Request {
    pub ticket: u64,
    pub path: &'static str,
    pub body: Value,
    pub cancel: Cancel,
}

/// A running request. Dropping it cancels the request.
struct Job {
    ticket: u64,
    path: &'static str,
    /// The field being copied.
    field: Option<Value>,
    /// What is being copied, for the message once it is done.
    label: String,
    started: Instant,
    cancel: Cancel,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.cancel();
    }
}

struct Notice {
    tone: Tone,
    text: String,
    until: Option<Instant>,
}

#[derive(Default)]
pub struct Secrets {
    pub list: List,
    /// Whether the vault has been read since the connection was chosen.
    loaded: bool,
    connections: Vec<String>,
    connection: String,
    provider: String,
    /// The selected item's fields, with its ID.
    fields: Option<Value>,
    listing: Option<Job>,
    reading: Option<Job>,
    /// Copying or opening an item.
    acting: Option<Job>,
    notice: Option<Notice>,
    next: u64,
    /// Requests for the app to send.
    pub requests: Vec<Request>,
}

impl Secrets {
    /// Whether to read the vault when the tab is shown. Reading it again could
    /// ask for approval, so after that it is left to the refresh button.
    pub fn needs_load(&self) -> bool {
        !self.loaded && self.listing.is_none()
    }

    /// Whether a request is running or waiting to be sent.
    pub fn busy(&self) -> bool {
        self.listing.is_some() || self.reading.is_some() || self.acting.is_some()
    }

    pub fn load(&mut self) {
        self.list.start();
        self.listing = Some(self.request(LIST, json!({}), None, ""));
    }

    fn request(
        &mut self,
        path: &'static str,
        mut body: Value,
        field: Option<Value>,
        label: &str,
    ) -> Job {
        self.next += 1;
        let cancel = Cancel::default();
        body["connection"] = json!(self.connection);
        if let Some(field) = &field {
            body["field"] = field.clone();
        }
        self.requests.push(Request {
            ticket: self.next,
            path,
            body,
            cancel: cancel.clone(),
        });
        Job {
            ticket: self.next,
            path,
            field,
            label: label.into(),
            started: Instant::now(),
            cancel,
        }
    }

    /// Show another item: what was running for the last one is canceled.
    fn select(&mut self) {
        self.reading = None;
        self.acting = None;
        self.notice = None;
        self.fields = None;
        self.read_fields();
    }

    fn read_fields(&mut self) {
        if let Some(item) = self.list.current()
            && item["copy"] == "fields"
        {
            let body = json!({"id": item["id"]});
            self.reading = Some(self.request(FIELDS, body, None, ""));
        }
    }

    fn act(&mut self, path: &'static str, field: Option<Value>, label: &str) {
        let Some(id) = self.list.selected.clone() else {
            return;
        };
        self.notice = None;
        self.acting = Some(self.request(path, json!({"id": id}), field, label));
    }

    /// Use another connection from the start.
    fn switched(&mut self) {
        self.loaded = false;
        self.list.items.clear();
        self.list.selected = None;
        self.select();
        self.load();
    }

    fn notify(&mut self, tone: Tone, text: String) {
        // Problems stay until something else is done.
        let until = matches!(tone, Tone::Success).then(|| Instant::now() + NOTICE);
        self.notice = Some(Notice { tone, text, until });
    }

    /// Take the reply to a request, unless it was canceled or replaced.
    pub fn reply(&mut self, ticket: u64, value: Option<Value>) {
        let value = value.unwrap_or_else(|| json!({"error": "Cannot run the Sensei CLI."}));
        let error = value["error"].as_str().map(String::from);
        let is = |job: &Option<Job>| job.as_ref().is_some_and(|job| job.ticket == ticket);
        if is(&self.listing) {
            self.listing = None;
            if let Some(ids) = value["connections"].as_array() {
                self.connections = ids
                    .iter()
                    .filter_map(|id| id.as_str().map(String::from))
                    .collect();
            }
            if let Some(id) = value["connection"].as_str() {
                self.connection = id.into();
            }
            if let Some(provider) = value["provider"].as_str() {
                self.provider = provider.into();
            }
            if let Some(error) = error {
                self.list.loaded(None, &error);
                return;
            }
            // With no connection yet, look again when the tab is next opened.
            self.loaded = !self.connections.is_empty();
            let before = self.list.selected.clone();
            let items = value["items"].as_array().cloned().unwrap_or_default();
            if self.list.loaded(Some(items), "") != before {
                self.select();
            } else {
                self.read_fields();
            }
        } else if is(&self.reading) {
            self.reading = None;
            match error {
                Some(error) => self.notify(Tone::Warning, error),
                None => self.fields = Some(value),
            }
        } else if is(&self.acting) {
            let Some(job) = self.acting.take() else {
                return;
            };
            match error {
                Some(error) => self.notify(Tone::Warning, error),
                None if job.path == COPY => {
                    self.notify(Tone::Success, format!("Copied {}", job.label));
                }
                None => {
                    let provider = self.provider();
                    self.notify(Tone::Success, format!("Opened in {provider}"));
                }
            }
        }
    }

    fn provider(&self) -> &str {
        match self.provider.as_str() {
            "" => "your password manager",
            provider => provider,
        }
    }

    /// Say what a slow request waits for. Returns true to cancel it.
    fn waiting(&self, ui: &mut Ui, job: &Job) -> bool {
        let elapsed = job.started.elapsed();
        if elapsed < SLOW {
            ui.ctx().request_repaint_after(SLOW - elapsed);
            return false;
        }
        let mut cancel = false;
        ui.horizontal(|ui| {
            ui.spinner();
            ui.add(egui::Label::new(format!("Waiting for {}…", self.provider())).truncate());
        });
        ui.add(
            egui::Label::new(
                RichText::new(
                    "If it’s asking for approval, its window may be behind this one or others.",
                )
                .weak()
                .small(),
            )
            .wrap(),
        );
        if ui.button("Cancel").clicked() {
            cancel = true;
        }
        ui.add_space(8.);
        cancel
    }

    /// Draw the tab, leaving anything to send in `requests`.
    pub fn show(&mut self, ctx: &egui::Context, background: egui::Color32) {
        self.side(ctx, background);
        self.details(ctx, background);
    }

    fn side(&mut self, ctx: &egui::Context, background: egui::Color32) {
        let mut event = None;
        let mut switched = false;
        let mut cancel = false;
        browse::side(ctx, background, "secrets", |ui| {
            if self.connections.len() > 1 {
                let mut d = Destinations {
                    ids: &self.connections,
                    selected: &mut self.connection,
                    loading: false,
                };
                switched = editor::destination_picker(ui, &mut d, ui.available_width() - 8.);
            }
            if let Some(job) = &self.listing {
                cancel = self.waiting(ui, job);
            }
            event = self.list.show(
                ui,
                None,
                false,
                "No secrets.",
                &["title", "labels", "type", "source", "host"],
                None,
                |ui, item, selected| {
                    let text = |key: &str| item[key].as_str().unwrap_or_default();
                    let meta = match text("labels") {
                        "" => text("date").to_owned(),
                        labels => labels.to_owned(),
                    };
                    browse::row(
                        ui,
                        &item["id"],
                        text("title"),
                        text("type"),
                        &meta,
                        &[],
                        selected,
                    )
                },
            );
        });
        if cancel {
            self.listing = None;
            self.list.loaded(None, "Canceled. Refresh to try again.");
        }
        if switched {
            self.switched();
            return;
        }
        match event {
            Some(ListEvent::Refresh) => self.load(),
            Some(ListEvent::Select(_)) => self.select(),
            _ => {}
        }
    }

    fn details(&mut self, ctx: &egui::Context, background: egui::Color32) {
        if let Some(until) = self.notice.as_ref().and_then(|notice| notice.until) {
            match until.checked_duration_since(Instant::now()) {
                Some(left) => ctx.request_repaint_after(left),
                None => self.notice = None,
            }
        }
        // What was clicked: the operation, a field, and what it is called.
        let mut action: Option<(&'static str, Option<Value>, String)> = None;
        let mut cancel = false;
        browse::center(ctx, background, |ui| {
            let Some(item) = self.list.current() else {
                self.placeholder(ui);
                return;
            };
            let text = |key: &str| item[key].as_str().unwrap_or_default();
            let title = text("title");
            let idle = self.acting.is_none();
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = format!("Open in {}", self.provider());
                    if style::icon_button(ui, icon::ARROW_SQUARE_OUT, &label, idle).clicked() {
                        action = Some((OPEN, None, String::new()));
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(style::title(title)).truncate());
                    });
                });
            });
            if !text("date").is_empty() {
                ui.weak(format!("{} · {}", text("type"), text("date")));
            } else {
                ui.weak(text("type"));
            }
            ui.add_space(8.);
            for (name, key) in [("Labels", "labels"), ("Source", "source"), ("Host", "host")] {
                if !text(key).is_empty() {
                    ui.horizontal(|ui| {
                        ui.weak(name);
                        ui.add(egui::Label::new(text(key)).truncate())
                            .on_hover_text(text(key));
                    });
                }
            }
            ui.separator();
            if let Some(notice) = &self.notice {
                style::notice(ui, notice.tone, &notice.text);
            }
            if let Some(job) = self.acting.as_ref().or(self.reading.as_ref()) {
                cancel = self.waiting(ui, job);
            }
            match item["copy"].as_str() {
                Some("text") => {
                    let copy = style::primary(ui, icon::COPY, "Copy text");
                    if ui.add_enabled(idle, copy).clicked() {
                        action = Some((COPY, None, title.to_owned()));
                    }
                }
                Some("fields") => {
                    let fields = self
                        .fields
                        .as_ref()
                        .filter(|fields| fields["id"] == item["id"])
                        .and_then(|fields| fields["fields"].as_array());
                    match fields {
                        Some(fields) if fields.is_empty() => {
                            ui.weak("This item has no fields to copy.");
                        }
                        Some(fields) => {
                            let copying = self.acting.as_ref().and_then(|job| job.field.as_ref());
                            if let Some(field) = field_rows(ui, fields, copying, idle) {
                                let name = field["name"].as_str().unwrap_or_default();
                                action = Some((COPY, Some(field["id"].clone()), name.to_owned()));
                            }
                        }
                        None if self.reading.is_some() => {
                            ui.weak("Loading…");
                        }
                        None => {}
                    }
                }
                _ => {
                    ui.add(
                        egui::Label::new(
                            RichText::new(format!(
                                "A {} can’t be copied. Open it in {}, or save it with \
                                 sensei secrets pull in a terminal.",
                                text("type"),
                                self.provider()
                            ))
                            .weak(),
                        )
                        .wrap(),
                    );
                }
            }
        });
        if cancel {
            // The one that was shown as waiting.
            if self.acting.take().is_none() {
                self.reading = None;
            }
            self.notify(Tone::Warning, "Canceled.".into());
        }
        if let Some((path, field, label)) = action {
            self.act(path, field, &label);
        }
    }

    fn placeholder(&self, ui: &mut Ui) {
        let list = &self.list;
        let empty = list.items.is_empty() && !list.loading && list.error.is_empty();
        let (title, detail) = if empty && self.connections.is_empty() {
            (
                "No vault connected",
                "Run sensei secrets setup in a terminal to connect 1Password, then refresh.",
            )
        } else if empty {
            (
                "No secrets yet",
                "Keep one with sensei secrets keep or in the Secrets tab of the terminal app.",
            )
        } else if list.items.is_empty() {
            ("Secrets", "Find a secret and copy it without showing it.")
        } else {
            ("No secret selected", "Choose one from the list.")
        };
        style::empty_state(ui, Some(icon::KEY), title, detail, |_| {});
    }
}

/// Each field's name with a copy button. Returns the field to copy.
fn field_rows<'a>(
    ui: &mut Ui,
    fields: &'a [Value],
    copying: Option<&Value>,
    enabled: bool,
) -> Option<&'a Value> {
    let mut chosen = None;
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (index, field) in fields.iter().enumerate() {
                ui.push_id(index, |ui| {
                    let name = field["name"].as_str().unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if copying == Some(&field["id"]) {
                                ui.spinner();
                            } else if ui
                                .add_enabled(
                                    enabled,
                                    egui::Button::new(style::with_icon(ui, icon::COPY, "Copy")),
                                )
                                .clicked()
                            {
                                chosen = Some(field);
                            }
                            ui.with_layout(
                                egui::Layout::left_to_right(egui::Align::Center),
                                |ui| {
                                    ui.add(
                                        egui::Label::new(if name.is_empty() {
                                            "Unnamed field"
                                        } else {
                                            name
                                        })
                                        .truncate(),
                                    );
                                },
                            );
                        });
                    });
                });
            }
        });
    chosen
}

#[cfg(feature = "screenshots")]
impl Secrets {
    /// Show fixture items without contacting a vault.
    pub fn fixture(&mut self, listed: Value, fields: Value) {
        self.load();
        self.reply(self.next, Some(listed));
        self.reply(self.next, Some(fields));
        self.requests.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn listed() -> Value {
        json!({
            "connections": ["home", "work"], "connection": "home", "provider": "1Password",
            "items": [
                {"id": "a", "title": "Login", "copy": "fields"},
                {"id": "b", "title": "Token", "copy": "text"},
            ],
        })
    }

    fn sent(secrets: &mut Secrets) -> Vec<Request> {
        std::mem::take(&mut secrets.requests)
    }

    #[test]
    fn loads_once_and_reads_the_selected_items_fields() {
        let mut secrets = Secrets::default();
        assert!(secrets.needs_load());
        secrets.load();
        assert!(!secrets.needs_load() && secrets.busy());
        let list = sent(&mut secrets).remove(0);
        secrets.reply(list.ticket, Some(listed()));
        assert!(!secrets.needs_load());
        let fields = sent(&mut secrets).remove(0);
        assert_eq!(fields.path, FIELDS);
        assert_eq!(fields.body, json!({"id": "a", "connection": "home"}));

        // Another item cancels that request, and its late reply is ignored.
        secrets.list.selected = Some(json!("b"));
        secrets.select();
        assert!(fields.cancel.is_canceled() && !secrets.busy());
        secrets.reply(fields.ticket, Some(json!({"id": "a", "fields": []})));
        assert!(secrets.fields.is_none());
        assert!(sent(&mut secrets).is_empty());
    }

    #[test]
    fn copying_reports_the_result() {
        let mut secrets = Secrets::default();
        secrets.load();
        let list = sent(&mut secrets).remove(0);
        secrets.reply(list.ticket, Some(listed()));
        sent(&mut secrets);
        secrets.act(COPY, Some(json!("password")), "password");
        let copy = sent(&mut secrets).remove(0);
        assert_eq!(
            copy.body,
            json!({"id": "a", "field": "password", "connection": "home"})
        );
        secrets.reply(copy.ticket, Some(json!({"id": "a"})));
        assert_eq!(secrets.notice.as_ref().unwrap().text, "Copied password");

        secrets.act(COPY, Some(json!("password")), "password");
        let copy = sent(&mut secrets).remove(0);
        secrets.reply(copy.ticket, Some(json!({"error": "Denied"})));
        assert_eq!(secrets.notice.as_ref().unwrap().text, "Denied");
    }

    #[test]
    fn a_failed_load_names_the_connections_and_can_be_retried() {
        let mut secrets = Secrets::default();
        secrets.load();
        let list = sent(&mut secrets).remove(0);
        let failed = json!({
            "connections": ["home", "work"], "connection": "home", "error": "Not signed in",
        });
        secrets.reply(list.ticket, Some(failed));
        assert_eq!(secrets.connections.len(), 2);
        assert_eq!(secrets.list.error, "Not signed in");
        assert!(secrets.needs_load() && !secrets.busy());

        secrets.connection = "work".into();
        secrets.switched();
        let list = sent(&mut secrets).remove(0);
        assert_eq!(list.body["connection"], "work");
    }
}
