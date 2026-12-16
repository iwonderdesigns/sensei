use super::Mode;
use eframe::egui::{self, Color32, Frame, RichText, Stroke, Ui, vec2};

pub const BUTTON_HEIGHT: f32 = 30.;
pub const ACCENT: Color32 = Color32::from_rgb(16, 103, 216);

pub fn configure(style: &mut egui::Style) {
    style.spacing.interact_size.y = BUTTON_HEIGHT;
    style.spacing.item_spacing = vec2(10., 12.);
    style.spacing.button_padding = vec2(12., 5.);
    let visuals = &mut style.visuals;
    let widgets = &mut visuals.widgets;
    for widget in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
        &mut widgets.noninteractive,
    ] {
        widget.corner_radius = 8.into();
        widget.expansion = 0.;
    }
    let (field, hint, edge) = if visuals.dark_mode {
        (
            Color32::from_rgb(42, 43, 47),
            Color32::from_gray(171),
            Color32::from_white_alpha(36),
        )
    } else {
        (
            Color32::WHITE,
            Color32::from_gray(107),
            Color32::from_black_alpha(38),
        )
    };
    if !visuals.dark_mode {
        visuals.warn_fg_color = Color32::from_rgb(161, 63, 8);
    }
    visuals.text_edit_bg_color = Some(field);
    visuals.weak_text_color = Some(hint);
    widgets.inactive.bg_stroke = Stroke::new(1.0_f32, edge);
    visuals.selection.stroke.color = if visuals.dark_mode {
        Color32::from_rgb(103, 174, 255)
    } else {
        ACCENT
    };
}

pub fn mode_switch(ui: &mut Ui, current: Mode) -> Option<Mode> {
    let mut selected = None;
    let dark = ui.visuals().dark_mode;
    let track = if dark {
        Color32::from_white_alpha(18)
    } else {
        Color32::from_black_alpha(16)
    };
    let active = if dark {
        Color32::from_rgb(78, 79, 85)
    } else {
        Color32::WHITE
    };
    Frame::new()
        .fill(track)
        .corner_radius(11)
        .inner_margin(3)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.;
                let modes = [
                    (Mode::Recordings, "Recordings"),
                    (Mode::Notes, "Notes"),
                    (Mode::Memories, "Memories"),
                ];
                let width =
                    (ui.available_width() - 2. * (modes.len() - 1) as f32) / modes.len() as f32;
                for (mode, label) in modes {
                    let mut text = RichText::new(label).size(14.);
                    if dark && mode == current {
                        text = text.color(Color32::WHITE);
                    }
                    let mut button = egui::Button::new(text)
                        .selected(mode == current)
                        .stroke(Stroke::NONE);
                    if mode == current {
                        button = button.fill(active);
                    } else {
                        button = button.frame_when_inactive(false);
                    }
                    if ui.add_sized([width, BUTTON_HEIGHT], button).clicked() && mode != current {
                        selected = Some(mode);
                    }
                }
            });
        });
    selected
}
