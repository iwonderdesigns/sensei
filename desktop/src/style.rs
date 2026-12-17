//! The window's look: fonts, type scale, colors and shared widgets.
use super::Mode;
use eframe::egui::{
    self, Button, Color32, FontFamily, FontId, Frame, Response, RichText, Stroke, TextStyle, Ui,
    vec2,
};
pub use egui_phosphor::regular as icon;

pub const BUTTON_HEIGHT: f32 = 30.;
/// The tab switch's height: a button inside its 3px track. Controls beside
/// it match it.
pub const BAR_HEIGHT: f32 = BUTTON_HEIGHT + 6.;
pub const ACCENT: Color32 = Color32::from_rgb(16, 103, 216);
pub const DANGER: Color32 = Color32::from_rgb(220, 53, 47);

/// The top row's left and top margins. On macOS the window buttons sit over
/// the row's left end, in place of a title bar, centered about 26px from the
/// top in the unified toolbar's band; the 36px row is centered on them.
pub const TOP_INSET: (i8, i8) = if cfg!(target_os = "macos") {
    (84, 8)
} else {
    (16, 12)
};

/// The type scale. Every text style comes from here.
pub const TITLE: f32 = 20.;
pub const BODY: f32 = 14.;
pub const META: f32 = 12.;
const MONO: f32 = 13.;
const ICON: f32 = 16.;

pub fn markdown(ui: &mut Ui, cache: &mut egui_commonmark::CommonMarkCache, text: &str) {
    ui.scope(|ui| {
        // CommonMark's list text uses horizontal_wrapped, whose minimum row
        // height comes from interact_size; markers use the body font height.
        ui.spacing_mut().interact_size.y = ui.text_style_height(&TextStyle::Body);
        egui_commonmark::CommonMarkViewer::new().show(ui, cache, text);
    });
}

/// Add the Phosphor icon font. Call once for each new egui context.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);
}

/// The window background.
pub fn background(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(31, 32, 35)
    } else {
        Color32::from_rgb(245, 245, 248)
    }
}

/// A raised surface, such as a card or a text field.
pub fn card(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(42, 43, 47)
    } else {
        Color32::WHITE
    }
}

pub fn configure(style: &mut egui::Style) {
    style.text_styles = [
        (
            TextStyle::Heading,
            FontId::new(TITLE, FontFamily::Proportional),
        ),
        (TextStyle::Body, FontId::new(BODY, FontFamily::Proportional)),
        (
            TextStyle::Button,
            FontId::new(BODY, FontFamily::Proportional),
        ),
        (
            TextStyle::Small,
            FontId::new(META, FontFamily::Proportional),
        ),
        (
            TextStyle::Monospace,
            FontId::new(MONO, FontFamily::Monospace),
        ),
    ]
    .into();
    style.spacing.interact_size.y = BUTTON_HEIGHT;
    style.spacing.item_spacing = vec2(8., 12.);
    style.spacing.button_padding = vec2(12., 5.);
    let visuals = &mut style.visuals;
    let dark = visuals.dark_mode;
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
    // egui's default body text is too faint against these backgrounds.
    let (text, hint, edge) = if dark {
        (
            Color32::from_gray(218),
            Color32::from_gray(160),
            Color32::from_white_alpha(36),
        )
    } else {
        (
            Color32::from_gray(36),
            Color32::from_gray(107),
            Color32::from_black_alpha(38),
        )
    };
    widgets.noninteractive.fg_stroke.color = text;
    widgets.inactive.bg_stroke = Stroke::new(1.0_f32, edge);
    if !dark {
        visuals.warn_fg_color = Color32::from_rgb(161, 63, 8);
    }
    visuals.text_edit_bg_color = Some(card(dark));
    visuals.weak_text_color = Some(hint);
    // One accent: selected rows and tabs are tints of it, focus rings are it.
    visuals.selection.bg_fill = if dark {
        Color32::from_rgb(29, 61, 104)
    } else {
        Color32::from_rgb(216, 231, 252)
    };
    visuals.selection.stroke.color = accent_text(dark);
}

/// The accent as text or an outline, readable on either background.
pub fn accent_text(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(103, 174, 255)
    } else {
        ACCENT
    }
}

/// An item's title, such as above its details.
pub fn title(text: &str) -> RichText {
    RichText::new(text).heading().strong()
}

/// A button label with a leading icon.
pub fn with_icon(icon: &str, label: &str) -> String {
    format!("{icon}  {label}")
}

fn filled(icon: &str, label: &str, fill: Color32) -> Button<'static> {
    let text = match (icon.is_empty(), label.is_empty()) {
        (true, _) => label.to_owned(),
        (false, true) => icon.to_owned(),
        (false, false) => with_icon(icon, label),
    };
    Button::new(RichText::new(text).strong().color(Color32::WHITE))
        .fill(fill)
        .stroke(Stroke::NONE)
}

/// The main action in its area. Pass an empty icon for text alone, or an
/// empty label for the icon alone.
pub fn primary(icon: &str, label: &str) -> Button<'static> {
    filled(icon, label, ACCENT)
}

/// An action that stops or removes something.
pub fn danger(icon: &str, label: &str) -> Button<'static> {
    filled(icon, label, DANGER)
}

/// A square button showing only an icon, framed on hover, with a tooltip.
pub fn icon_button(ui: &mut Ui, icon: &str, tooltip: &str, enabled: bool) -> Response {
    let button = Button::new(RichText::new(icon).size(ICON))
        .frame_when_inactive(false)
        .min_size(vec2(BUTTON_HEIGHT, BUTTON_HEIGHT));
    ui.add_enabled(enabled, button)
        .on_hover_text(tooltip)
        .on_disabled_hover_text(tooltip)
}

#[derive(Clone, Copy)]
pub enum Tone {
    Success,
    Warning,
    Danger,
}

/// A message on a tinted background with an icon, then any buttons.
pub fn callout<R>(ui: &mut Ui, tone: Tone, text: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let visuals = ui.visuals();
    let (color, glyph) = match tone {
        Tone::Success => (
            if visuals.dark_mode {
                Color32::from_rgb(87, 196, 110)
            } else {
                Color32::from_rgb(26, 127, 55)
            },
            icon::CHECK_CIRCLE,
        ),
        Tone::Warning => (visuals.warn_fg_color, icon::WARNING),
        Tone::Danger => (
            if visuals.dark_mode {
                Color32::from_rgb(255, 120, 112)
            } else {
                DANGER
            },
            icon::WARNING_CIRCLE,
        ),
    };
    let inner = Frame::new()
        .fill(color.gamma_multiply(0.12))
        .stroke(Stroke::new(1.0_f32, color.gamma_multiply(0.4)))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.label(RichText::new(glyph).size(ICON).color(color));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 8.;
                    ui.add(egui::Label::new(text).wrap());
                    add(ui)
                })
                .inner
            })
            .inner
        })
        .inner;
    ui.add_space(4.);
    inner
}

/// A callout with no buttons.
pub fn notice(ui: &mut Ui, tone: Tone, text: &str) {
    callout(ui, tone, text, |_| {});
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
        Color32::from_rgb(86, 88, 96)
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
                    (Mode::Recordings, icon::WAVEFORM, "Recordings"),
                    (Mode::Notes, icon::NOTE, "Notes"),
                    (Mode::Memories, icon::BRAIN, "Memories"),
                ];
                let width =
                    (ui.available_width() - 2. * (modes.len() - 1) as f32) / modes.len() as f32;
                for (mode, glyph, label) in modes {
                    let mut text = RichText::new(with_icon(glyph, label));
                    if mode == current {
                        text = text.strong();
                    }
                    let mut button = Button::new(text)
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

/// Tabs within a page: icon and label, the open one in the accent with an
/// underline, over a baseline that replaces a separator. `trailing` adds
/// actions at the right of the row. Returns true when the open tab changed.
pub fn underline_tabs<T: PartialEq + Copy>(
    ui: &mut Ui,
    current: &mut T,
    tabs: &[(T, &str, &str)],
    trailing: impl FnOnce(&mut Ui),
) -> bool {
    let dark = ui.visuals().dark_mode;
    let mut changed = false;
    let mut underline = None;
    let row = ui.horizontal(|ui| {
        ui.set_min_height(BUTTON_HEIGHT);
        ui.spacing_mut().item_spacing.x = 20.;
        for &(tab, glyph, label) in tabs {
            let open = *current == tab;
            let mut text = RichText::new(with_icon(glyph, label));
            text = if open {
                text.strong().color(accent_text(dark))
            } else {
                text.color(ui.visuals().weak_text_color())
            };
            let response = ui
                .add(
                    egui::Label::new(text)
                        .sense(egui::Sense::click())
                        .selectable(false),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if open {
                underline = Some(response.rect.x_range());
            }
            if response.clicked() && !open {
                *current = tab;
                changed = true;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), trailing);
    });
    let rect = row.response.rect;
    let y = rect.bottom() + 4.;
    let painter = ui.painter();
    painter.hline(
        rect.x_range(),
        y,
        ui.visuals().widgets.noninteractive.bg_stroke,
    );
    if let Some(x) = underline {
        painter.hline(x, y - 0.5, Stroke::new(2.0_f32, accent_text(dark)));
    }
    ui.add_space(10.);
    changed
}

/// A centered placeholder for empty content: a large muted icon, or a
/// spinner when `icon` is None, a title, a line of explanation and any
/// buttons. Draw it outside a scroll area so it can center vertically.
pub fn empty_state<R>(
    ui: &mut Ui,
    icon: Option<&str>,
    title: &str,
    detail: &str,
    add: impl FnOnce(&mut Ui) -> R,
) -> R {
    let height = ui.available_height();
    let weak = ui.visuals().weak_text_color();
    ui.vertical_centered(|ui| {
        ui.spacing_mut().item_spacing.y = 6.;
        ui.add_space((height * 0.22).max(12.));
        match icon {
            Some(glyph) => ui.label(
                RichText::new(glyph)
                    .size(40.)
                    .color(weak.gamma_multiply(0.8)),
            ),
            None => ui.add(egui::Spinner::new().size(32.)),
        };
        ui.add_space(4.);
        ui.label(RichText::new(title).size(16.).strong());
        if !detail.is_empty() {
            ui.add(egui::Label::new(RichText::new(detail).color(weak)).wrap());
        }
        ui.add_space(6.);
        add(ui)
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_commonmark::CommonMarkCache;

    #[test]
    fn markdown_list_markers_align_with_first_text_row() {
        for width in [180., 550.] {
            for body in [
                "- First item with enough words to wrap onto several lines in a narrow view.\n- Second item",
                "- First item\n\n- Second item\n  - Nested item",
                "1. First item with enough words to wrap onto several lines in a narrow view.\n2. Second item",
            ] {
                let ctx = egui::Context::default();
                ctx.style_mut(configure);
                let output = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.set_width(width);
                        markdown(ui, &mut CommonMarkCache::default(), body);
                        assert_eq!(ui.spacing().interact_size.y, BUTTON_HEIGHT);
                    });
                });
                let mut marker_y = None;
                let mut checked = 0;
                for clipped in &output.shapes {
                    match &clipped.shape {
                        egui::Shape::Circle(circle) => marker_y = Some(circle.center.y),
                        egui::Shape::Text(text)
                            if text.galley.text() == "1." || text.galley.text() == "2." =>
                        {
                            marker_y = Some(text.pos.y + text.galley.rows[0].rect().center().y);
                        }
                        egui::Shape::Text(text) if !text.galley.text().trim().is_empty() => {
                            if let Some(y) = marker_y.take() {
                                let row_y = text.pos.y + text.galley.rows[0].rect().center().y;
                                assert!(
                                    (y - row_y).abs() <= 1.,
                                    "marker {y}, text {row_y}, width {width}, {body:?}"
                                );
                                checked += 1;
                            }
                        }
                        _ => {}
                    }
                }
                assert!(checked >= 2, "did not inspect list markers");
            }
        }
    }
}
