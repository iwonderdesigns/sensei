//! The editor for a new note or memory, shown in place of the details.
use super::style::{self, Tone, icon};
use eframe::egui;
use serde_json::{Value, json};

/// The most bytes a memory's text may hold.
const MEMORY_LIMIT: usize = 1000;

#[derive(Default)]
pub struct Draft {
    pub body: String,
    pub detail: String,
    pub error: String,
    pub saving: bool,
}

impl Draft {
    pub fn title(&self) -> String {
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

    pub fn payload(&self, note: bool, destination: &str) -> Result<Value, &'static str> {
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
            if text.len() > MEMORY_LIMIT || scope.len() > 128 {
                return Err("Use up to 1,000 bytes for text and 128 for scope.");
            }
            Ok(json!({"text":text,"scope":(!scope.is_empty()).then_some(scope)}))
        }
    }
}

pub enum Outcome {
    Save(Value),
    Discard,
}

/// Note destinations, shared by the notes list and the editor.
pub struct Destinations<'a> {
    pub ids: &'a [String],
    pub selected: &'a mut String,
    pub loading: bool,
}

/// Draw the destination picker. Returns true when the choice changed.
pub fn destination_picker(ui: &mut egui::Ui, d: &mut Destinations, width: f32) -> bool {
    let before = d.selected.clone();
    egui::ComboBox::from_id_salt("destination")
        .width(width)
        .truncate()
        .selected_text(if d.loading && d.ids.is_empty() {
            "Loading…"
        } else if d.selected.is_empty() {
            "Destination"
        } else {
            d.selected.as_str()
        })
        .show_ui(ui, |ui| {
            for id in d.ids {
                ui.selectable_value(d.selected, id.clone(), id);
            }
        });
    *d.selected != before
}

/// Draw the editor. `note` chooses a note draft (with a destination) over a
/// memory draft (with a scope).
pub fn show(
    ui: &mut egui::Ui,
    draft: &mut Draft,
    note: Option<&mut Destinations>,
    focus: &mut bool,
    submit: bool,
) -> Option<Outcome> {
    let is_note = note.is_some();
    let mut outcome = None;
    let mut ready = !draft.saving;
    ui.horizontal(|ui| {
        let (glyph, title) = if is_note {
            (icon::NOTE_PENCIL, "New note")
        } else {
            (icon::BRAIN, "New memory")
        };
        let accent = style::accent_text(ui);
        ui.label(
            style::icon_text(glyph)
                .size(style::text_size(ui, style::TITLE))
                .color(accent),
        );
        ui.label(style::title(title));
    });
    ui.add_enabled_ui(!draft.saving, |ui| {
        let mut destination = String::new();
        ui.horizontal(|ui| {
            match note {
                Some(d) => {
                    destination_picker(ui, d, 124.);
                    ready &= !d.loading && !d.ids.is_empty();
                    destination = d.selected.clone();
                }
                None => {
                    ui.label(style::with_icon(ui, icon::GLOBE_SIMPLE, "Scope"))
                        .on_hover_text("Where agents use this memory");
                }
            }
            let hint = if !is_note {
                "Global · enter a project to limit scope".into()
            } else if draft.body.trim().is_empty() {
                "Title · defaults to first line".into()
            } else {
                draft.title()
            };
            ui.add(
                egui::TextEdit::singleline(&mut draft.detail)
                    .id_salt(("detail", is_note))
                    .margin(egui::Margin::symmetric(9, 6))
                    .min_size(egui::vec2(0., style::control_height(ui)))
                    .hint_text(hint)
                    .desired_width(f32::INFINITY),
            );
        });
        if !draft.error.is_empty() {
            style::notice(ui, Tone::Warning, &draft.error);
        }
        let id = ui.make_persistent_id(("body", is_note));
        let focused = *focus || ui.memory(|m| m.has_focus(id));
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
            - style::control_height(ui)
            - ui.spacing().item_spacing.y
            - frame.total_margin().sum().y)
            .max(36.);
        frame.show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("scroll", is_note))
                .auto_shrink([false, false])
                .max_height(height)
                .show(ui, |ui| {
                    let editor = ui.add(
                        egui::TextEdit::multiline(&mut draft.body)
                            .id(id)
                            .frame(false)
                            .margin(0)
                            .font(egui::FontId::proportional(style::text_size(ui, 15.)))
                            .min_size(egui::vec2(0., height))
                            .desired_width(f32::INFINITY)
                            .desired_rows(1)
                            .hint_text(if is_note {
                                "Write a Markdown note…"
                            } else {
                                "What should Sensei remember?"
                            }),
                    );
                    if std::mem::take(focus) {
                        editor.request_focus()
                    }
                });
        });
        ui.horizontal(|ui| {
            if ui
                .button(style::with_icon(ui, icon::X, "Discard"))
                .clicked()
            {
                outcome = Some(Outcome::Discard);
                return;
            }
            if !is_note {
                let used = draft.body.len();
                let color = match used {
                    0..900 => ui.visuals().weak_text_color(),
                    900..=MEMORY_LIMIT => ui.visuals().warn_fg_color,
                    _ => ui.visuals().error_fg_color,
                };
                ui.colored_label(color, format!("{used} / 1,000 bytes"));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let label = if draft.saving { "Saving…" } else { "Save" };
                let save = ui.add_enabled(ready, style::primary(ui, icon::CHECK, label));
                if draft.saving {
                    ui.spinner();
                } else {
                    let shortcut = if cfg!(target_os = "macos") {
                        "⌘ Enter"
                    } else {
                        "Ctrl Enter"
                    };
                    ui.weak(shortcut);
                }
                if save.clicked() || submit && ready {
                    match draft.payload(is_note, &destination) {
                        Ok(body) => {
                            draft.error.clear();
                            draft.saving = true;
                            outcome = Some(Outcome::Save(body));
                        }
                        Err(e) => draft.error = e.into(),
                    }
                }
            });
        });
    });
    outcome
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
}
