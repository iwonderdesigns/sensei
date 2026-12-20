//! Rename and delete for the selected item, shared by every tab.
use super::style::{self, Tone, icon};
use eframe::egui::{self, Ui};
use serde_json::Value;

pub enum Action {
    Rename(String),
    Delete,
}

/// What the details header offers for one item.
pub struct Offer<'a> {
    pub rename: bool,
    /// None when deleting is unavailable, such as while a recording is transcribed.
    pub delete: Option<&'a str>,
    /// Text for the copy button, if the header offers one.
    pub copy: Option<&'a str>,
}

/// One tab's rename and delete state. Only one request runs at a time.
#[derive(Default)]
pub struct Manage {
    /// The item being renamed, and the name typed so far.
    renaming: Option<(Value, String)>,
    focus: bool,
    /// The item waiting for its deletion to be confirmed.
    deleting: Option<Value>,
    /// The item with a request running, and what it does.
    busy: Option<(Value, &'static str)>,
    error: Option<(Value, String)>,
}

impl Manage {
    /// Forget forms for an item that is no longer shown.
    pub fn reset(&mut self) {
        self.renaming = None;
        self.deleting = None;
    }

    /// Whether a rename or delete is running.
    pub fn busy(&self) -> bool {
        self.busy.is_some()
    }

    /// Ask to confirm deleting `id`, as its Delete button does.
    pub fn confirm_delete(&mut self, id: &Value) {
        self.renaming = None;
        self.deleting = Some(id.clone());
    }

    /// Note a request the app sent for `id`.
    pub fn started(&mut self, id: &Value, action: &Action) {
        self.reset();
        self.error = None;
        let label = match action {
            Action::Rename(_) => "Renaming…",
            Action::Delete => "Deleting…",
        };
        self.busy = Some((id.clone(), label));
    }

    /// Record a finished request. Returns the item's id when it succeeded.
    pub fn finished(&mut self, value: Option<Value>) -> Option<Value> {
        let (id, _) = self.busy.take()?;
        let reason = match &value {
            None => "Cannot run the Sensei CLI.".to_owned(),
            Some(v) => match v["error"].as_str() {
                Some(error) => error.to_owned(),
                None => return Some(id),
            },
        };
        self.error = Some((id, reason));
        None
    }

    /// Draw the title with its buttons, then any rename field, deletion
    /// prompt, progress or failure. Returns the action to run.
    pub fn heading(
        &mut self,
        ui: &mut Ui,
        id: &Value,
        title: &str,
        subtitle: &str,
        offer: Offer,
    ) -> Option<Action> {
        let mut action = None;
        let busy = self.busy.is_some();
        // Keep the subtitle close to its title.
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            if let Some((_, name)) = self.renaming.as_mut().filter(|(on, _)| on == id) {
                let mut done = None;
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            done = Some(false);
                        }
                        if ui.add(style::primary(ui, "", "Save")).clicked() {
                            done = Some(true);
                        }
                        let field = ui.add(
                            egui::TextEdit::singleline(name)
                                .font(egui::TextStyle::Heading)
                                .hint_text(title)
                                .desired_width(f32::INFINITY),
                        );
                        if std::mem::take(&mut self.focus) {
                            field.request_focus();
                        }
                        if field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            done = Some(true);
                        }
                    });
                });
                match done {
                    Some(true) => action = Some(Action::Rename(name.trim().to_owned())),
                    Some(false) => self.renaming = None,
                    None => {}
                }
            } else {
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if offer.delete.is_some()
                            && style::icon_button(ui, icon::TRASH, "Delete", !busy).clicked()
                        {
                            self.renaming = None;
                            self.deleting = Some(id.clone());
                        }
                        if offer.rename
                            && style::icon_button(ui, icon::PENCIL_SIMPLE, "Rename", !busy)
                                .clicked()
                        {
                            self.deleting = None;
                            self.renaming = Some((id.clone(), title.to_owned()));
                            self.focus = true;
                        }
                        if let Some(text) = offer.copy
                            && style::icon_button(ui, icon::COPY, "Copy", true).clicked()
                        {
                            ui.ctx().copy_text(text.to_owned());
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(style::title(title)).truncate());
                        });
                    });
                });
            }
            if !subtitle.is_empty() {
                ui.weak(subtitle);
            }
        });
        ui.add_space(12.);
        if let Some(prompt) = offer.delete
            && self.deleting.as_ref() == Some(id)
        {
            style::callout(ui, Tone::Danger, prompt, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(!busy, style::danger(ui, icon::TRASH, "Delete"))
                        .clicked()
                    {
                        action = Some(Action::Delete);
                    }
                    if ui.button("Cancel").clicked() {
                        self.deleting = None;
                    }
                });
            });
        }
        if let Some((_, label)) = self.busy.as_ref().filter(|(on, _)| on == id) {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.weak(*label);
            });
        }
        if let Some((_, error)) = self.error.as_ref().filter(|(on, _)| on == id) {
            style::notice(ui, Tone::Warning, error);
        }
        action
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reports_finished_requests() {
        let mut manage = Manage::default();
        assert_eq!(manage.finished(Some(json!({"id":1}))), None);
        manage.started(&json!(1), &Action::Delete);
        assert!(manage.busy.is_some());
        assert_eq!(manage.finished(Some(json!({"id":1}))), Some(json!(1)));
        assert!(manage.busy.is_none());
        manage.started(&json!("a"), &Action::Rename("b".into()));
        assert_eq!(manage.finished(Some(json!({"error":"Gone"}))), None);
        assert_eq!(manage.error, Some((json!("a"), "Gone".into())));
        manage.started(&json!("a"), &Action::Delete);
        assert_eq!(manage.error, None);
        assert_eq!(manage.finished(None), None);
    }

    #[test]
    fn context_menu_asks_to_confirm_a_delete() {
        let mut manage = Manage {
            renaming: Some((json!(1), "Old".into())),
            ..Default::default()
        };
        manage.confirm_delete(&json!(2));
        assert_eq!(manage.renaming, None);
        assert_eq!(manage.deleting, Some(json!(2)));
        assert!(!manage.busy());
        manage.started(&json!(2), &Action::Delete);
        assert!(manage.busy());
        assert_eq!(manage.deleting, None);
    }
}
