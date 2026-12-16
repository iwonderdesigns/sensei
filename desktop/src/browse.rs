//! The list on the left and details on the right, shared by every tab.
use eframe::egui::{self, Color32, RichText, Ui};
use serde_json::Value;

pub enum ListEvent {
    Refresh,
    Add,
    Select(Value),
}

/// Items from the CLI, identified by their `id` value (a number or a string).
#[derive(Default)]
pub struct List {
    pub items: Vec<Value>,
    pub loading: bool,
    /// Set once a load was requested, so a tab loads when first shown.
    pub requested: bool,
    pub error: String,
    filter: String,
    pub selected: Option<Value>,
}

impl List {
    /// Mark a load as requested. Returns false while one is already running.
    pub fn start(&mut self) -> bool {
        self.requested = true;
        !std::mem::replace(&mut self.loading, true)
    }

    /// Store loaded items, keeping the selection when it still exists and
    /// otherwise selecting the first item. Returns the selection.
    pub fn loaded(&mut self, items: Option<Vec<Value>>, error: &str) -> Option<Value> {
        self.loading = false;
        let Some(items) = items else {
            self.error = error.into();
            return None;
        };
        self.error.clear();
        self.items = items;
        let kept = self
            .selected
            .as_ref()
            .is_some_and(|id| self.items.iter().any(|item| &item["id"] == id));
        if !kept {
            self.selected = self.items.first().map(|item| item["id"].clone());
        }
        self.selected.clone()
    }

    pub fn current(&self) -> Option<&Value> {
        let id = self.selected.as_ref()?;
        self.items.iter().find(|item| &item["id"] == id)
    }

    /// Draw the search header and rows. `add` names the add button's action;
    /// `adding` clears the highlight while the editor replaces the details.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        add: Option<&str>,
        adding: bool,
        empty: &str,
        keys: &[&str],
        mut row: impl FnMut(&mut Ui, &Value, bool) -> egui::Response,
    ) -> Option<ListEvent> {
        let mut event = None;
        ui.horizontal(|ui| {
            let refresh = ui
                .add_enabled(!self.loading, egui::Button::new("↻"))
                .on_hover_text("Refresh");
            if refresh.clicked() {
                event = Some(ListEvent::Refresh);
            }
            if let Some(label) = add {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let button =
                        egui::Button::new(RichText::new("+").strong().color(Color32::WHITE))
                            .fill(super::style::ACCENT)
                            .stroke(egui::Stroke::NONE);
                    if ui.add(button).on_hover_text(label).clicked() {
                        event = Some(ListEvent::Add);
                    }
                    search(ui, &mut self.filter);
                });
            } else {
                search(ui, &mut self.filter);
            }
        });
        if !self.error.is_empty() {
            ui.colored_label(ui.visuals().warn_fg_color, &self.error);
        }
        if self.loading && self.items.is_empty() {
            ui.weak("Loading…");
        } else if self.items.is_empty() && self.error.is_empty() {
            ui.weak(empty);
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.;
                for item in self.items.iter().filter(|i| matches(i, &self.filter, keys)) {
                    let selected = !adding && self.selected.as_ref() == Some(&item["id"]);
                    if row(ui, item, selected).clicked() && !selected {
                        event = Some(ListEvent::Select(item["id"].clone()));
                    }
                }
            });
        if let Some(ListEvent::Select(id)) = &event {
            self.selected = Some(id.clone());
        }
        event
    }
}

fn search(ui: &mut Ui, filter: &mut String) {
    ui.add(
        egui::TextEdit::singleline(filter)
            .hint_text("Search")
            .margin(egui::Margin::symmetric(9, 6))
            .desired_width(f32::INFINITY),
    );
}

pub fn matches(item: &Value, filter: &str, keys: &[&str]) -> bool {
    let words = filter.to_lowercase();
    words.split_whitespace().all(|word| {
        keys.iter().any(|key| {
            item[key]
                .as_str()
                .is_some_and(|text| text.to_lowercase().contains(word))
        })
    })
}

/// The left panel. Call before [`center`].
pub fn side(ctx: &egui::Context, background: Color32, id: &str, add: impl FnOnce(&mut Ui)) {
    egui::SidePanel::left(id.to_owned())
        .resizable(true)
        .default_width(280.)
        .width_range(200.0..=440.)
        .frame(
            egui::Frame::new()
                .fill(background)
                .inner_margin(egui::Margin {
                    left: 16,
                    right: 10,
                    top: 0,
                    bottom: 16,
                }),
        )
        .show(ctx, add);
}

pub fn center(ctx: &egui::Context, background: Color32, add: impl FnOnce(&mut Ui)) {
    egui::CentralPanel::default()
        .frame(
            egui::Frame::new()
                .fill(background)
                .inner_margin(egui::Margin {
                    left: 10,
                    right: 16,
                    top: 0,
                    bottom: 16,
                }),
        )
        .show(ctx, add);
}

/// A selectable two-line row: title and trailing text, then weak details.
pub fn row(
    ui: &mut Ui,
    id: &Value,
    title: &str,
    trailing: &str,
    meta: &str,
    selected: bool,
) -> egui::Response {
    let fill = if selected {
        ui.visuals().selection.bg_fill
    } else {
        Color32::TRANSPARENT
    };
    let inner = egui::Frame::new()
        .fill(fill)
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                if !trailing.is_empty() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.weak(trailing);
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(RichText::new(title).strong()).truncate());
                        });
                    });
                } else {
                    ui.add(egui::Label::new(RichText::new(title).strong()).truncate());
                }
            });
            if !meta.is_empty() {
                ui.add(egui::Label::new(RichText::new(meta).weak().small()).truncate());
            }
        });
    ui.interact(
        inner.response.rect,
        ui.id().with(("row", id.to_string())),
        egui::Sense::click(),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A detail header: title and weak subtitle.
pub fn heading(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.add(egui::Label::new(RichText::new(title).heading()).wrap());
    if !subtitle.is_empty() {
        ui.weak(subtitle);
    }
    ui.add_space(4.);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn keeps_or_moves_the_selection() {
        let mut list = List::default();
        assert!(list.start());
        assert!(!list.start());
        let items = vec![json!({"id":2}), json!({"id":1})];
        assert_eq!(list.loaded(Some(items.clone()), ""), Some(json!(2)));
        list.selected = Some(json!(1));
        assert_eq!(list.loaded(Some(items), ""), Some(json!(1)));
        assert_eq!(
            list.loaded(Some(vec![json!({"id":"a"})]), ""),
            Some(json!("a"))
        );
        assert_eq!(list.loaded(None, "Failed"), None);
        assert_eq!(list.error, "Failed");
        assert_eq!(list.items.len(), 1);
    }

    #[test]
    fn search_matches_every_word() {
        let item = json!({"name":"Weekly standup","date":"Dec 3"});
        assert!(matches(&item, "stand dec", &["name", "date"]));
        assert!(!matches(&item, "stand retro", &["name", "date"]));
        assert!(matches(&item, "", &["name"]));
    }
}
