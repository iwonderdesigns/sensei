//! Browser for recordings, their transcripts and summaries.
use super::browse::{self, List, ListEvent};
use super::manage::{Action, Manage, Offer};
use eframe::egui::{self, Color32, RichText};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
use serde_json::{Value, json};
use std::collections::HashMap;

pub const LIST: &str = "/v1/recordings/list";
pub const DETAIL: &str = "/v1/recordings/detail";
pub const TRANSCRIBE: &str = "/v1/recordings/transcribe";
pub const SUMMARIZE: &str = "/v1/recordings/summarize";
pub const RENAME: &str = "/v1/recordings/rename";
pub const DELETE: &str = "/v1/recordings/delete";

/// The outcome of the last transcription or summary of a recording.
struct Notice {
    ok: bool,
    text: String,
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Tab {
    #[default]
    Transcript,
    Summary,
    Details,
}

#[derive(Default)]
pub struct Recordings {
    pub list: List,
    detail: Option<Value>,
    detail_error: bool,
    tab: Tab,
    markdown: CommonMarkCache,
    /// Recordings with a transcription or summary running, by id.
    working: HashMap<i64, &'static str>,
    notices: HashMap<i64, Notice>,
    /// A transcription or summary to start, for the app to take.
    pub generate: Option<(&'static str, i64)>,
    /// A regeneration waiting for the user to confirm it.
    confirm: Option<(&'static str, i64)>,
    pub manage: Manage,
    /// A rename or deletion to send, for the app to take.
    pub action: Option<(Value, Action)>,
}

/// `m:ss`, or `h:mm:ss` from an hour.
pub fn clock(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    if total >= 3600 {
        format!("{}:{:02}:{:02}", total / 3600, total / 60 % 60, total % 60)
    } else {
        format!("{}:{:02}", total / 60, total % 60)
    }
}

fn size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.2} GiB", b as f64 / (1u64 << 30) as f64),
        b if b >= 1 << 20 => format!("{:.1} MiB", b as f64 / (1u64 << 20) as f64),
        b if b >= 1 << 10 => format!("{:.0} KiB", b as f64 / 1024.),
        b => format!("{b} B"),
    }
}

pub fn transcript_text(segments: &[Value]) -> String {
    segments
        .iter()
        .map(|s| {
            format!(
                "[{}] {}",
                clock(s["start"].as_f64().unwrap_or_default()),
                s["text"].as_str().unwrap_or_default().trim()
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The detail request for a selected recording.
pub fn ask(id: &Value) -> Value {
    json!({"id": id})
}

impl Recordings {
    /// Returns the recording whose details to load.
    pub fn listed(&mut self, value: Option<Value>) -> Option<Value> {
        let items = value.map(|v| v["recordings"].as_array().cloned().unwrap_or_default());
        let before = self.list.selected.clone();
        let selected = self
            .list
            .loaded(items, "Cannot load recordings. Check the Sensei CLI.");
        if selected != before {
            self.detail = None;
        }
        selected
    }

    pub fn detailed(&mut self, value: Option<Value>) {
        match value {
            // Ignore a reply for a recording that is no longer selected.
            Some(value) if Some(&value["id"]) != self.list.selected.as_ref() => {}
            Some(value) => {
                self.detail_error = false;
                self.detail = Some(value);
            }
            None => self.detail_error = true,
        }
    }

    /// Note a transcription or summary that the app started.
    pub fn started(&mut self, path: &'static str, id: i64) {
        self.working.insert(id, path);
        self.notices.remove(&id);
    }

    /// Record a finished transcription or summary. Returns whether it saved.
    pub fn generated(&mut self, path: &str, id: i64, value: Option<Value>) -> bool {
        self.working.remove(&id);
        let failure = |text: &str| (false, false, text.to_owned());
        // (saved, fully done, message)
        let (saved, ok, text) = match value {
            None => failure("Cannot run the Sensei CLI."),
            Some(value) if value["error"].is_string() => {
                failure(value["error"].as_str().unwrap_or_default())
            }
            Some(_) if path == TRANSCRIBE => (true, true, "Transcript saved".into()),
            // The summary is saved locally even if Notes refused it.
            Some(value) => (
                true,
                value["notes"] != "failed",
                match value["notes"].as_str() {
                    Some("saved") => "Summary saved and added to Notes",
                    Some("not set up") => "Summary saved · Notes isn't set up",
                    _ => "Summary saved · could not add it to Notes. Check the default connection.",
                }
                .into(),
            ),
        };
        let notice = Notice { ok, text };
        if saved && self.list.selected.as_ref().and_then(Value::as_i64) == Some(id) {
            self.tab = if path == TRANSCRIBE {
                Tab::Transcript
            } else {
                Tab::Summary
            };
        }
        self.notices.insert(id, notice);
        saved
    }

    /// Draw the tab. Returns a request: a refresh, or details to load.
    pub fn show(&mut self, ctx: &egui::Context, background: egui::Color32) -> Option<ListEvent> {
        let mut event = None;
        browse::side(ctx, background, "recordings", |ui| {
            event = self.list.show(
                ui,
                None,
                false,
                "No recordings yet.",
                &["name", "date"],
                |ui, item, selected| {
                    let mut meta = vec![item["date"].as_str().unwrap_or_default().to_owned()];
                    if item["missing"] == true {
                        meta.push("missing file".into());
                    } else if item["status"] == "partial" {
                        meta.push("partial".into());
                    }
                    if let Some(&path) = item["id"].as_i64().and_then(|id| self.working.get(&id)) {
                        meta.push(working_label(path).to_lowercase());
                    } else if item["summary"] == true {
                        meta.push("summary".into());
                    } else if item["transcript"] == true {
                        meta.push("transcript".into());
                    }
                    browse::row(
                        ui,
                        &item["id"],
                        item["name"].as_str().unwrap_or_default(),
                        &clock(item["duration"].as_f64().unwrap_or_default()),
                        &meta.join(" · "),
                        selected,
                    )
                },
            );
        });
        if let Some(ListEvent::Select(_)) = event {
            self.confirm = None;
            self.manage.reset();
            self.detail = None;
            self.detail_error = false;
        }
        browse::center(ctx, background, |ui| self.detail_view(ui));
        event
    }

    fn detail_view(&mut self, ui: &mut egui::Ui) {
        let Some(item) = self.list.current().cloned() else {
            ui.centered_and_justified(|ui| ui.weak("Select a recording"));
            return;
        };
        let id = item["id"].as_i64().unwrap_or_default();
        let working = self.working.get(&id).copied();
        let manage = Offer {
            rename: true,
            // Transcribing reads the audio file, so it must stay until done.
            delete: working.is_none().then_some(
                "Delete this recording? Its transcript and summary are removed, and its audio file moves to the Trash. Notes made from it stay.",
            ),
        };
        if let Some(action) = self.manage.heading(
            ui,
            &item["id"],
            item["name"].as_str().unwrap_or_default(),
            &format!(
                "{} · {}",
                item["date"].as_str().unwrap_or_default(),
                clock(item["duration"].as_f64().unwrap_or_default())
            ),
            manage,
        ) {
            self.action = Some((item["id"].clone(), action));
        }
        let Some(detail) = &self.detail else {
            if self.detail_error {
                ui.colored_label(ui.visuals().warn_fg_color, "Cannot load this recording.");
            } else {
                ui.weak("Loading…");
            }
            return;
        };
        let segments = detail["transcript"].as_array().cloned().unwrap_or_default();
        let summary = detail["summary"].as_str().map(str::to_owned);
        let missing = item["missing"] == true;
        ui.horizontal(|ui| {
            for (tab, label) in [
                (Tab::Transcript, "Transcript"),
                (Tab::Summary, "Summary"),
                (Tab::Details, "Details"),
            ] {
                ui.selectable_value(&mut self.tab, tab, label);
            }
            let copy = match self.tab {
                Tab::Transcript if !segments.is_empty() => Some(transcript_text(&segments)),
                Tab::Summary => summary.clone(),
                _ => None,
            };
            let again = match self.tab {
                Tab::Transcript if !segments.is_empty() && !missing => Some(TRANSCRIBE),
                Tab::Summary if summary.is_some() => Some(SUMMARIZE),
                _ => None,
            };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(text) = copy
                    && ui.button("Copy").clicked()
                {
                    ui.ctx().copy_text(text);
                }
                match (working, again) {
                    (Some(running), _) => {
                        ui.weak(format!("{}…", working_label(running)));
                        ui.spinner();
                    }
                    (None, Some(path)) => {
                        let regenerate = ui
                            .add_enabled(
                                self.confirm != Some((path, id)),
                                egui::Button::new("Regenerate"),
                            )
                            .on_hover_text(if path == TRANSCRIBE {
                                "Transcribe the audio again"
                            } else {
                                "Ask the summary agent for a new summary"
                            });
                        if regenerate.clicked() {
                            self.confirm = Some((path, id));
                        }
                    }
                    (None, None) => {}
                }
            });
        });
        ui.separator();
        if let Some((path, _)) = self.confirm.filter(|&(_, on)| on == id) {
            let mut answer = None;
            egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .corner_radius(6)
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.label(if path == TRANSCRIBE {
                        "Replace this transcript? Its summary is removed too, so you can summarize the new transcript."
                    } else {
                        "Replace this summary? The new one is also added to Notes; the earlier note stays there."
                    });
                    ui.add_space(6.);
                    ui.horizontal(|ui| {
                        let replace = egui::Button::new(
                            RichText::new("Replace").strong().color(Color32::WHITE),
                        )
                        .fill(super::style::ACCENT)
                        .stroke(egui::Stroke::NONE);
                        if ui.add(replace).clicked() {
                            answer = Some(true);
                        }
                        if ui.button("Cancel").clicked() {
                            answer = Some(false);
                        }
                    });
                });
            ui.add_space(6.);
            if let Some(replace) = answer {
                self.confirm = None;
                if replace {
                    self.generate = Some((path, id));
                }
            }
        }
        if let Some(notice) = self.notices.get(&id) {
            let color = if notice.ok {
                ui.visuals().text_color()
            } else {
                ui.visuals().warn_fg_color
            };
            ui.colored_label(color, &notice.text);
            ui.add_space(4.);
        }
        let mut generate = None;
        egui::ScrollArea::vertical()
            .id_salt(("detail", item["id"].to_string(), self.tab as u8))
            .auto_shrink([false, false])
            .show(ui, |ui| match self.tab {
                Tab::Transcript if segments.is_empty() => {
                    if missing {
                        ui.weak("No transcript, and the recording’s audio file is missing.");
                    } else {
                        ui.weak("No transcript yet.");
                        generate = offer(ui, working, TRANSCRIBE);
                    }
                }
                Tab::Transcript => {
                    for segment in &segments {
                        ui.horizontal_top(|ui| {
                            ui.add_sized(
                                [52., 18.],
                                egui::Label::new(
                                    RichText::new(clock(
                                        segment["start"].as_f64().unwrap_or_default(),
                                    ))
                                    .monospace()
                                    .weak(),
                                ),
                            );
                            ui.add(
                                egui::Label::new(
                                    segment["text"].as_str().unwrap_or_default().trim(),
                                )
                                .wrap()
                                .selectable(true),
                            );
                        });
                    }
                }
                Tab::Summary => match &summary {
                    Some(body) => {
                        CommonMarkViewer::new().show(ui, &mut self.markdown, body);
                    }
                    None if segments.is_empty() => {
                        ui.weak("Transcribe this recording before summarizing it.");
                        if !missing {
                            generate = offer(ui, working, TRANSCRIBE);
                        }
                    }
                    None => {
                        ui.weak("No summary yet.");
                        generate = offer(ui, working, SUMMARIZE);
                    }
                },
                Tab::Details => details(ui, &item, detail),
            });
        if let Some(path) = generate {
            self.generate = Some((path, id));
        }
    }
}

fn working_label(path: &str) -> &'static str {
    if path == TRANSCRIBE {
        "Transcribing"
    } else {
        "Summarizing"
    }
}

/// A button to start `path`, or progress while something runs for this
/// recording. Returns the operation to start.
fn offer(ui: &mut egui::Ui, working: Option<&str>, path: &'static str) -> Option<&'static str> {
    ui.add_space(8.);
    if let Some(running) = working {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(format!("{}…", working_label(running)));
        });
        ui.weak(if running == TRANSCRIBE {
            "This can take a few minutes for a long recording."
        } else {
            "Waiting for the summary agent."
        });
        return None;
    }
    let (label, hint) = if path == TRANSCRIBE {
        ("Transcribe", "Transcribe the audio on this computer")
    } else {
        (
            "Summarize",
            "Send the transcript to the agent chosen in Settings → Agents, then add the summary to Notes",
        )
    };
    let button = egui::Button::new(RichText::new(label).strong().color(Color32::WHITE))
        .fill(super::style::ACCENT)
        .stroke(egui::Stroke::NONE);
    ui.add(button).on_hover_text(hint).clicked().then_some(path)
}

fn details(ui: &mut egui::Ui, item: &Value, detail: &Value) {
    egui::Grid::new("details")
        .num_columns(2)
        .spacing([16., 8.])
        .show(ui, |ui| {
            let mut field = |name: &str, value: String| {
                ui.weak(name);
                ui.add(egui::Label::new(value).wrap().selectable(true));
                ui.end_row();
            };
            field("Recorded", item["date"].as_str().unwrap_or_default().into());
            field(
                "Length",
                clock(item["duration"].as_f64().unwrap_or_default()),
            );
            if let Some(source) = item["source"].as_str() {
                field("Source", source.into());
            }
            field("Status", item["status"].as_str().unwrap_or_default().into());
            field("Size", size(detail["size"].as_u64().unwrap_or_default()));
            field("File", detail["path"].as_str().unwrap_or_default().into());
            for pair in detail["metadata"].as_array().into_iter().flatten() {
                field(
                    pair[0].as_str().unwrap_or_default(),
                    pair[1].as_str().unwrap_or_default().into(),
                );
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_clock_and_transcript() {
        assert_eq!(clock(65.4), "1:05");
        assert_eq!(clock(3725.), "1:02:05");
        let segments = [
            json!({"start":0.0,"text":" Hi "}),
            json!({"start":61.0,"text":"Bye"}),
        ];
        assert_eq!(transcript_text(&segments), "[0:00] Hi\n[1:01] Bye");
    }

    #[test]
    fn reports_generated_results() {
        let mut recordings = Recordings::default();
        recordings.listed(Some(json!({"recordings":[{"id":1,"name":"a"}]})));
        recordings.started(TRANSCRIBE, 1);
        assert!(recordings.working.contains_key(&1));
        assert!(recordings.generated(TRANSCRIBE, 1, Some(json!({"id":1}))));
        assert!(recordings.working.is_empty());
        assert!(!recordings.generated(SUMMARIZE, 1, Some(json!({"error":"No agent"}))));
        assert_eq!(recordings.notices[&1].text, "No agent");
        assert!(recordings.generated(SUMMARIZE, 1, Some(json!({"notes":"failed"}))));
        assert!(recordings.tab == Tab::Summary);
        assert!(!recordings.generated(TRANSCRIBE, 1, None));
    }

    #[test]
    fn ignores_stale_details() {
        let mut recordings = Recordings::default();
        let list = json!({"recordings":[{"id":2,"name":"b"},{"id":1,"name":"a"}]});
        assert_eq!(recordings.listed(Some(list)), Some(json!(2)));
        recordings.detailed(Some(json!({"id":1})));
        assert!(recordings.detail.is_none());
        recordings.detailed(Some(json!({"id":2})));
        assert!(recordings.detail.is_some());
    }
}
