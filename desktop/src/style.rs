//! The window's look: fonts, type scale, colors and shared widgets.
use super::Mode;
use crate::omarchy_theme::{OmarchyTheme, Rgb};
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
    ctx.set_fonts(font_definitions());
}

pub fn icon_family() -> FontFamily {
    FontFamily::Name("phosphor-icons".into())
}

pub fn font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "phosphor".into(),
        egui_phosphor::Variant::Regular.font_data().into(),
    );
    // Icon metrics must not determine text line heights, and Nerd Fonts reuse
    // Phosphor's private-use codepoints for unrelated glyphs.
    fonts
        .families
        .insert(icon_family(), vec!["phosphor".into()]);
    fonts
}

fn theme_id() -> egui::Id {
    egui::Id::new("sensei.omarchy-theme")
}

fn base_style_id() -> egui::Id {
    egui::Id::new("sensei.base-style")
}

fn current_theme(ui: &Ui) -> Option<OmarchyTheme> {
    ui.ctx()
        .data(|data| data.get_temp::<Option<OmarchyTheme>>(theme_id()))
        .flatten()
}

fn font_scale(theme: Option<OmarchyTheme>) -> f32 {
    theme.map_or(1.0, |theme| theme.shell.font_size / 12.0)
}

pub fn text_size(ui: &Ui, size: f32) -> f32 {
    size * font_scale(current_theme(ui))
}

pub fn control_height(ui: &Ui) -> f32 {
    BUTTON_HEIGHT * font_scale(current_theme(ui))
}

pub fn bar_height(ui: &Ui) -> f32 {
    BAR_HEIGHT * font_scale(current_theme(ui))
}

fn color(rgb: Rgb) -> Color32 {
    Color32::from_rgb(rgb.r, rgb.g, rgb.b)
}

fn alpha(rgb: Rgb, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        rgb.r,
        rgb.g,
        rgb.b,
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

fn text_color(color: Color32) -> Color32 {
    let luminance =
        u32::from(color.r()) * 299 + u32::from(color.g()) * 587 + u32::from(color.b()) * 114;
    if luminance >= 145_000 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

fn card(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(42, 43, 47)
    } else {
        Color32::WHITE
    }
}

/// Configure one egui context. A missing theme restores the platform defaults.
pub fn configure_context(ctx: &egui::Context, theme: Option<OmarchyTheme>) {
    if theme.is_none() {
        let baseline = ctx.data_mut(|data| {
            data.insert_temp(theme_id(), theme);
            data.remove_temp::<egui::Style>(base_style_id())
        });
        ctx.style_mut(|style| {
            if let Some(baseline) = baseline {
                *style = baseline;
            }
            configure_style(style, None);
        });
        return;
    }
    let baseline = ctx
        .data(|data| data.get_temp::<egui::Style>(base_style_id()))
        .unwrap_or_else(|| ctx.style().as_ref().clone());
    ctx.data_mut(|data| {
        if data.get_temp::<egui::Style>(base_style_id()).is_none() {
            data.insert_temp(base_style_id(), baseline.clone());
        }
        data.insert_temp(theme_id(), theme);
    });
    ctx.style_mut(|style| {
        *style = baseline;
        configure_style(style, theme.as_ref());
    });
}

fn configure_style(style: &mut egui::Style, theme: Option<&OmarchyTheme>) {
    if let Some(theme) = theme {
        style.visuals = if theme.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
    }
    let scale = font_scale(theme.copied());
    style.text_styles = [
        (
            TextStyle::Heading,
            FontId::new(TITLE * scale, FontFamily::Proportional),
        ),
        (
            TextStyle::Body,
            FontId::new(BODY * scale, FontFamily::Proportional),
        ),
        (
            TextStyle::Button,
            FontId::new(BODY * scale, FontFamily::Proportional),
        ),
        (
            TextStyle::Small,
            FontId::new(META * scale, FontFamily::Proportional),
        ),
        (
            TextStyle::Monospace,
            FontId::new(MONO * scale, FontFamily::Monospace),
        ),
    ]
    .into();
    if let Some(theme) = theme {
        style.spacing.interact_size.y = BUTTON_HEIGHT * scale;
        style.spacing.item_spacing = vec2(8. * scale, 12. * scale);
        style.spacing.button_padding = vec2(12. * scale, 5. * scale);
        let visuals = &mut style.visuals;
        let shell = theme.shell;
        let widgets = &mut visuals.widgets;
        let text = color(shell.bar_text);
        let border = alpha(shell.normal_border, shell.normal_border_alpha);
        let focus = alpha(shell.focus_border, shell.focus_border_alpha);
        let accent = color(shell.active_border);
        for widget in [
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
            &mut widgets.noninteractive,
        ] {
            widget.corner_radius = 8.into();
            widget.expansion = 0.;
            widget.fg_stroke.color = text;
        }
        widgets.hovered.fg_stroke.color = color(shell.active_border_foreground);
        widgets.active.fg_stroke.color = color(shell.active_border_foreground);
        widgets.open.fg_stroke.color = color(shell.selected_color);
        widgets.noninteractive.bg_stroke = Stroke::new(shell.normal_border_width, border);
        widgets.inactive.bg_fill = alpha(shell.normal_color, shell.normal_fill_alpha);
        widgets.inactive.bg_stroke = Stroke::new(shell.normal_border_width, border);
        widgets.hovered.bg_fill = alpha(theme.colors.selection, shell.hover_fill_alpha);
        widgets.hovered.bg_stroke = Stroke::new(shell.focus_border_width, focus);
        widgets.active.bg_fill = alpha(theme.colors.selection, shell.selected_fill_alpha);
        widgets.active.bg_stroke =
            Stroke::new(shell.focus_border_width, color(shell.active_border));
        widgets.open.bg_fill = widgets.active.bg_fill;
        widgets.open.bg_stroke = widgets.active.bg_stroke;
        widgets.noninteractive.bg_fill = color(theme.colors.lighter_background);
        for widget in [
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
            &mut widgets.noninteractive,
        ] {
            widget.weak_bg_fill = widget.bg_fill;
        }
        visuals.panel_fill = color(shell.bar_background);
        visuals.window_fill = color(shell.bar_background);
        visuals.extreme_bg_color = color(theme.colors.darker_background);
        visuals.faint_bg_color = color(theme.colors.dark_background);
        visuals.text_edit_bg_color = Some(color(theme.colors.lighter_background));
        visuals.weak_text_color = Some(color(theme.colors.light_foreground));
        visuals.warn_fg_color = color(theme.colors.yellow);
        visuals.error_fg_color = color(theme.colors.red);
        visuals.hyperlink_color = accent;
        visuals.selection.bg_fill = alpha(theme.colors.selection, shell.selection_fill_alpha);
        visuals.selection.stroke.color = color(shell.focus_color);
        return;
    }
    style.spacing.interact_size.y = BUTTON_HEIGHT;
    style.spacing.item_spacing = vec2(8., 12.);
    style.spacing.button_padding = vec2(12., 5.);
    let visuals = &mut style.visuals;
    let dark = visuals.dark_mode;
    visuals.panel_fill = if dark {
        Color32::from_rgb(31, 32, 35)
    } else {
        Color32::from_rgb(245, 245, 248)
    };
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
    visuals.selection.stroke.color = if dark {
        Color32::from_rgb(103, 174, 255)
    } else {
        ACCENT
    };
}

/// The accent as text or an outline, readable on either background.
pub fn accent_text(ui: &Ui) -> Color32 {
    if let Some(theme) = current_theme(ui) {
        return color(theme.shell.active_border);
    }
    let dark = ui.visuals().dark_mode;
    if dark {
        Color32::from_rgb(103, 174, 255)
    } else {
        ACCENT
    }
}

/// The window background.
pub fn background(visuals: &egui::Visuals) -> Color32 {
    visuals.panel_fill
}

/// The foreground used on the primary action.
pub fn primary_color(ui: &Ui) -> Color32 {
    current_theme(ui)
        .map(|theme| color(theme.colors.accent))
        .unwrap_or(ACCENT)
}

/// The foreground used on destructive actions and recording status.
pub fn danger_color(ui: &Ui) -> Color32 {
    current_theme(ui)
        .map(|theme| color(theme.colors.red))
        .unwrap_or(DANGER)
}

pub fn recording_color(ui: &Ui) -> Color32 {
    current_theme(ui)
        .map(|theme| color(theme.shell.active))
        .unwrap_or(DANGER)
}

/// An item's title, such as above its details.
pub fn title(text: &str) -> RichText {
    RichText::new(text).heading().strong()
}

pub fn icon_text(icon: &str) -> RichText {
    RichText::new(icon).family(icon_family())
}

/// A button label with a leading icon.
pub fn with_icon(ui: &Ui, icon: &str, label: &str) -> egui::text::LayoutJob {
    icon_label(ui, icon, RichText::new(label))
}

fn icon_label(ui: &Ui, icon: &str, label: RichText) -> egui::text::LayoutJob {
    let font = TextStyle::Button.resolve(ui.style());
    let label_job =
        egui::WidgetText::from(label).into_layout_job(ui.style(), font.into(), egui::Align::Center);
    let format = label_job.sections[0].format.clone();
    let mut job = egui::text::LayoutJob::default();
    if !icon.is_empty() {
        let mut icon_format = format.clone();
        icon_format.font_id.family = icon_family();
        job.append(icon, 0., icon_format);
    }
    if !label_job.text.is_empty() {
        if !icon.is_empty() {
            job.append("  ", 0., format.clone());
        }
        job.append(&label_job.text, 0., format);
    }
    job
}

fn filled(ui: &Ui, icon: &str, label: &str, fill: Color32) -> Button<'static> {
    let text = icon_label(
        ui,
        icon,
        RichText::new(label).strong().color(text_color(fill)),
    );
    Button::new(text).fill(fill).stroke(Stroke::NONE)
}

/// The main action in its area. Pass an empty icon for text alone, or an
/// empty label for the icon alone.
pub fn primary(ui: &Ui, icon: &str, label: &str) -> Button<'static> {
    filled(ui, icon, label, primary_color(ui))
}

/// An action that stops or removes something.
pub fn danger(ui: &Ui, icon: &str, label: &str) -> Button<'static> {
    filled(ui, icon, label, danger_color(ui))
}

/// A square button showing only an icon, framed on hover, with a tooltip.
pub fn icon_button(ui: &mut Ui, icon: &str, tooltip: &str, enabled: bool) -> Response {
    let size = control_height(ui);
    let button = Button::new(icon_text(icon).size(text_size(ui, ICON)))
        .frame_when_inactive(false)
        .min_size(vec2(size, size));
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
    let theme = current_theme(ui);
    let (color, glyph) = match tone {
        Tone::Success => (
            theme
                .map(|theme| color(theme.colors.green))
                .unwrap_or_else(|| {
                    if visuals.dark_mode {
                        Color32::from_rgb(87, 196, 110)
                    } else {
                        Color32::from_rgb(26, 127, 55)
                    }
                }),
            icon::CHECK_CIRCLE,
        ),
        Tone::Warning => (visuals.warn_fg_color, icon::WARNING),
        Tone::Danger => (
            theme
                .map(|theme| color(theme.colors.red))
                .unwrap_or_else(|| {
                    if visuals.dark_mode {
                        Color32::from_rgb(255, 120, 112)
                    } else {
                        DANGER
                    }
                }),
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
                ui.label(icon_text(glyph).size(text_size(ui, ICON)).color(color));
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
    let theme = current_theme(ui);
    let scale = font_scale(theme);
    let track = theme
        .map(|theme| alpha(theme.colors.selection, 0.16))
        .unwrap_or_else(|| {
            if dark {
                Color32::from_white_alpha(18)
            } else {
                Color32::from_black_alpha(16)
            }
        });
    let active = theme
        .map(|theme| alpha(theme.colors.selection, theme.shell.selected_fill_alpha))
        .unwrap_or_else(|| {
            if dark {
                Color32::from_rgb(86, 88, 96)
            } else {
                Color32::WHITE
            }
        });
    let selected_text = theme
        .map(|theme| color(theme.shell.selected_color))
        .unwrap_or_else(|| text_color(active));
    Frame::new()
        .fill(track)
        .corner_radius(11)
        .inner_margin(3)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2. * scale;
                let modes = [
                    (Mode::Recordings, icon::WAVEFORM, "Recordings"),
                    (Mode::Notes, icon::NOTE, "Notes"),
                    (Mode::Memories, icon::BRAIN, "Memories"),
                    (Mode::Secrets, icon::KEY, "Secrets"),
                ];
                let width = (ui.available_width() - 2. * scale * (modes.len() - 1) as f32)
                    / modes.len() as f32;
                for (mode, glyph, label) in modes {
                    let mut text = RichText::new(label);
                    if mode == current {
                        text = text.strong().color(selected_text);
                    }
                    let mut button = Button::new(icon_label(ui, glyph, text))
                        .selected(mode == current)
                        .stroke(Stroke::NONE);
                    if mode == current {
                        button = button.fill(active);
                    } else {
                        button = button.frame_when_inactive(false);
                    }
                    if ui
                        .add_sized([width, BUTTON_HEIGHT * scale], button)
                        .clicked()
                        && mode != current
                    {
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
    let accent = accent_text(ui);
    let scale = font_scale(current_theme(ui));
    let mut changed = false;
    let mut underline = None;
    let row = ui.horizontal(|ui| {
        ui.set_min_height(control_height(ui));
        ui.spacing_mut().item_spacing.x = 20. * scale;
        for &(tab, glyph, label) in tabs {
            let open = *current == tab;
            let mut text = RichText::new(label);
            text = if open {
                text.strong().color(accent)
            } else {
                text.color(ui.visuals().weak_text_color())
            };
            let response = ui
                .add(
                    egui::Label::new(icon_label(ui, glyph, text))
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
        painter.hline(x, y - 0.5, Stroke::new(2.0_f32, accent));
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
                icon_text(glyph)
                    .size(text_size(ui, 40.))
                    .color(weak.gamma_multiply(0.8)),
            ),
            None => ui.add(egui::Spinner::new().size(text_size(ui, 32.))),
        };
        ui.add_space(4.);
        ui.label(RichText::new(title).size(text_size(ui, 16.)).strong());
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
    fn icons_use_a_dedicated_family_without_changing_text_metrics() {
        let fonts = font_definitions();
        assert_eq!(fonts.families[&icon_family()], vec!["phosphor"]);
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            assert!(
                !fonts.families[&family]
                    .iter()
                    .any(|name| name == "phosphor")
            );
        }
        let ctx = egui::Context::default();
        install_fonts(&ctx);
        configure_context(&ctx, None);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                for (glyph, label) in [
                    (icon::BRAIN, "Memories"),
                    (icon::PLUS, ""),
                    ("", "Save"),
                    ("", ""),
                ] {
                    let job = with_icon(ui, glyph, label);
                    assert_eq!(
                        job.text,
                        if glyph.is_empty() {
                            label.to_owned()
                        } else if label.is_empty() {
                            glyph.to_owned()
                        } else {
                            format!("{glyph}  {label}")
                        }
                    );
                    for section in &job.sections {
                        let expected = if &job.text[section.byte_range.clone()] == glyph {
                            icon_family()
                        } else {
                            FontFamily::Proportional
                        };
                        assert_eq!(section.format.font_id.family, expected);
                    }
                    let _ = ui.button(job);
                }
            });
        });
    }

    #[test]
    fn platform_appearance_can_change_without_an_omarchy_theme() {
        let ctx = egui::Context::default();
        configure_context(&ctx, None);
        ctx.set_visuals(egui::Visuals::light());
        configure_context(&ctx, None);
        assert!(!ctx.style().visuals.dark_mode);
        ctx.set_visuals(egui::Visuals::dark());
        configure_context(&ctx, None);
        assert!(ctx.style().visuals.dark_mode);
    }

    #[test]
    fn theme_changes_preserve_editor_state_and_restore_defaults() {
        let ctx = egui::Context::default();
        let id = egui::Id::new("theme-test-editor");
        let mut draft = "Unsaved note".to_owned();
        let mut state = egui::text_edit::TextEditState::default();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(2),
                egui::text::CCursor::new(7),
            )));
        state.store(&ctx, id);
        let mut palette = OmarchyTheme::screenshot_preview();
        palette.shell.font_size = 16.;
        for theme in [
            Some(palette),
            Some(OmarchyTheme {
                dark: false,
                ..palette
            }),
            None,
        ] {
            configure_context(&ctx, theme);
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let response = ui.add(egui::TextEdit::multiline(&mut draft).id(id));
                    response.request_focus();
                    assert_eq!(control_height(ui), theme.map_or(30., |_| 40.));
                });
            });
            assert_eq!(draft, "Unsaved note");
            assert_eq!(ctx.memory(|memory| memory.focused()), Some(id));
            let cursor = egui::text_edit::TextEditState::load(&ctx, id)
                .unwrap()
                .cursor
                .char_range()
                .unwrap();
            assert_eq!(cursor.primary.index, 7);
            assert_eq!(cursor.secondary.index, 2);
        }
        assert_eq!(ctx.style().text_styles[&TextStyle::Body].size, BODY);
        assert_eq!(
            ctx.style().visuals.panel_fill,
            Color32::from_rgb(31, 32, 35)
        );
    }

    #[test]
    fn markdown_list_markers_align_with_first_text_row() {
        for width in [180., 550.] {
            for body in [
                "- First item with enough words to wrap onto several lines in a narrow view.\n- Second item",
                "- First item\n\n- Second item\n  - Nested item",
                "1. First item with enough words to wrap onto several lines in a narrow view.\n2. Second item",
            ] {
                let ctx = egui::Context::default();
                ctx.style_mut(|style| configure_style(style, None));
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
