//! The list on the left and details on the right, shared by every tab.
use super::companion_ipc::{Selection, fingerprint};
use super::style::{self, Tone, icon};
use eframe::egui::{self, Color32, RichText, Ui};
use serde_json::Value;

pub enum ListEvent {
    Refresh,
    Add,
    Select(Value),
    /// Delete was chosen from a row's context menu. `select` is set when the
    /// row was not already the selected one, and is now.
    Delete {
        id: Value,
        select: bool,
    },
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
    pub pending: Option<Selection>,
    reveal: bool,
}

impl List {
    pub fn select_on_load(&mut self, target: Selection) {
        self.filter.clear();
        self.selected = None;
        self.pending = Some(target);
    }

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
        if let Some(target) = self.pending.take() {
            self.selected = self
                .items
                .iter()
                .find(|item| match target {
                    Selection::Recording(id) => item["id"].as_i64() == Some(id),
                    Selection::Note { id, .. } => item["id"].as_str().map(fingerprint) == Some(id),
                })
                .map(|item| item["id"].clone());
            self.reveal = self.selected.is_some();
            if self.selected.is_none() {
                self.error = "This item is no longer available.".into();
            }
            return self.selected.clone();
        }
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
    /// With `deletable`, a row's context menu offers Delete, enabled where it
    /// allows.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        ui: &mut Ui,
        add: Option<&str>,
        adding: bool,
        empty: &str,
        keys: &[&str],
        deletable: Option<&dyn Fn(&Value) -> bool>,
        mut row: impl FnMut(&mut Ui, &Value, bool) -> egui::Response,
    ) -> Option<ListEvent> {
        let mut event = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.;
            if style::icon_button(ui, icon::ARROW_CLOCKWISE, "Refresh", !self.loading).clicked() {
                event = Some(ListEvent::Refresh);
            }
            if let Some(label) = add {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let size = style::control_height(ui);
                    let button =
                        style::primary(ui, icon::PLUS, "").min_size(egui::vec2(size, size));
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
            style::notice(ui, Tone::Warning, &self.error);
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
                    let response = row(ui, item, selected);
                    if selected && self.reveal {
                        response.scroll_to_me(None);
                        self.reveal = false;
                    }
                    if response.clicked() && !selected {
                        event = Some(ListEvent::Select(item["id"].clone()));
                    }
                    let Some(deletable) = deletable else {
                        continue;
                    };
                    response.context_menu(|ui| {
                        let delete =
                            egui::Button::new(style::with_icon(ui, icon::TRASH, "Delete…"));
                        if ui.add_enabled(deletable(item), delete).clicked() {
                            event = Some(ListEvent::Delete {
                                id: item["id"].clone(),
                                select: !selected,
                            });
                            ui.close();
                        }
                    });
                }
            });
        if let Some(ListEvent::Select(id) | ListEvent::Delete { id, .. }) = &event {
            self.pending = None;
            self.selected = Some(id.clone());
        }
        event
    }
}

fn search(ui: &mut Ui, filter: &mut String) {
    ui.add(
        egui::TextEdit::singleline(filter)
            .hint_text(style::with_icon(ui, icon::MAGNIFYING_GLASS, "Search"))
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

/// A status shown as a small icon after a row's details.
#[derive(Clone, Copy)]
pub enum Badge {
    /// An icon and what it means.
    Icon(&'static str, &'static str),
    /// A problem, in the warning color.
    Warn(&'static str, &'static str),
    /// Work in progress, shown as a spinner.
    Busy(&'static str),
}

impl Badge {
    fn label(self) -> &'static str {
        match self {
            Badge::Icon(_, label) | Badge::Warn(_, label) | Badge::Busy(label) => label,
        }
    }
}

/// A selectable two-line row: title and trailing text, then weak details
/// and any badges. The row highlights on hover; its tooltip names the badges.
pub fn row(
    ui: &mut Ui,
    id: &Value,
    title: &str,
    trailing: &str,
    meta: &str,
    badges: &[Badge],
    selected: bool,
) -> egui::Response {
    // Reserve the background so it can depend on hover, known only after layout.
    let background = ui.painter().add(egui::Shape::Noop);
    let inner = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.;
            // Fixed line heights: right-to-left layouts would grow to a button's height.
            let line = |height: f32| egui::vec2(ui.available_width(), height);
            let title_line = line(style::text_size(ui, style::BODY + 6.));
            let meta_line = line(style::text_size(ui, style::META + 6.));
            let left = egui::Layout::left_to_right(egui::Align::Center);
            ui.allocate_ui_with_layout(title_line, left, |ui| {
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
            if !meta.is_empty() || !badges.is_empty() {
                ui.allocate_ui_with_layout(meta_line, left, |ui| {
                    // Badges line up at the right, under the trailing text.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.;
                        let weak = ui.visuals().weak_text_color();
                        let warn = ui.visuals().warn_fg_color;
                        for badge in badges.iter().rev() {
                            match *badge {
                                Badge::Icon(glyph, _) => {
                                    ui.label(
                                        style::icon_text(glyph)
                                            .size(style::text_size(ui, style::META + 1.))
                                            .color(weak),
                                    );
                                }
                                Badge::Warn(glyph, _) => {
                                    ui.label(
                                        style::icon_text(glyph)
                                            .size(style::text_size(ui, style::META + 1.))
                                            .color(warn),
                                    );
                                }
                                Badge::Busy(_) => {
                                    ui.add(
                                        egui::Spinner::new()
                                            .size(style::text_size(ui, style::META)),
                                    );
                                }
                            }
                        }
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.add(egui::Label::new(RichText::new(meta).weak().small()).truncate());
                        });
                    });
                });
            }
        });
    let rect = inner.response.rect;
    let mut response = ui
        .interact(
            rect,
            ui.id().with(("row", id.to_string())),
            egui::Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if !badges.is_empty() {
        let tip = badges
            .iter()
            .map(|b| b.label())
            .collect::<Vec<_>>()
            .join(" · ");
        response = response.on_hover_text(tip);
    }
    let fill = if selected {
        ui.visuals().selection.bg_fill
    } else if response.hovered() {
        if ui.visuals().dark_mode {
            Color32::from_white_alpha(10)
        } else {
            Color32::from_black_alpha(10)
        }
    } else {
        Color32::TRANSPARENT
    };
    ui.painter()
        .set(background, egui::epaint::RectShape::filled(rect, 8, fill));
    response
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
