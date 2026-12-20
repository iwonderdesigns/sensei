use crate::omarchy_theme::{OmarchyTheme, Rgb, ThemeLoader};
use ratatui::style::{Color, Modifier, Style};
use std::sync::{Mutex, OnceLock};

/// Semantic styles for the workspace. Colors only ever reinforce meaning that
/// is also carried by a symbol, weight, or position, so the monochrome variant
/// (NO_COLOR or TERM=dumb) stays fully usable.
#[derive(Clone, Copy, Debug)]
pub struct Theme {
    color: bool,
    depth: ColorDepth,
    omarchy: Option<OmarchyTheme>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ColorDepth {
    None,
    Ansi16,
    Ansi256,
    TrueColor,
}

#[cfg(feature = "screenshots")]
static SCREENSHOT_THEME: OnceLock<Theme> = OnceLock::new();

pub fn theme() -> Theme {
    #[cfg(feature = "screenshots")]
    if let Some(theme) = SCREENSHOT_THEME.get() {
        return *theme;
    }

    static OMARCHY: OnceLock<Mutex<ThemeLoader>> = OnceLock::new();
    let depth = color_depth();
    let omarchy = OMARCHY
        .get_or_init(|| Mutex::new(ThemeLoader::new()))
        .lock()
        .unwrap()
        .refresh();
    Theme {
        color: depth != ColorDepth::None,
        depth,
        omarchy,
    }
}

#[cfg(feature = "screenshots")]
pub fn use_screenshot_theme() {
    let _ = SCREENSHOT_THEME.set(Theme {
        color: true,
        depth: ColorDepth::TrueColor,
        omarchy: Some(OmarchyTheme::screenshot_preview()),
    });
}

fn color_depth() -> ColorDepth {
    depth_for(
        std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty()),
        std::env::var("TERM").unwrap_or_default().as_str(),
        std::env::var("COLORTERM").unwrap_or_default().as_str(),
    )
}

fn depth_for(no_color: bool, term: &str, colorterm: &str) -> ColorDepth {
    if no_color || term == "dumb" {
        return ColorDepth::None;
    }
    if matches!(
        colorterm.to_ascii_lowercase().as_str(),
        "truecolor" | "24bit"
    ) {
        ColorDepth::TrueColor
    } else if term.contains("256color") {
        ColorDepth::Ansi256
    } else {
        ColorDepth::Ansi16
    }
}

impl Theme {
    #[cfg(test)]
    pub const fn new(color: bool) -> Self {
        Self {
            color,
            depth: if color {
                ColorDepth::Ansi16
            } else {
                ColorDepth::None
            },
            omarchy: None,
        }
    }

    #[cfg(test)]
    fn with_omarchy(color: bool, omarchy: Option<OmarchyTheme>, depth: ColorDepth) -> Self {
        Self {
            color,
            depth,
            omarchy,
        }
    }

    fn resolve(self, fallback: Color, rgb: Option<Rgb>) -> Color {
        let Some(rgb) = rgb else {
            return fallback;
        };
        match self.depth {
            ColorDepth::None => Color::Reset,
            ColorDepth::TrueColor => Color::Rgb(rgb.r, rgb.g, rgb.b),
            ColorDepth::Ansi256 => Color::Indexed(nearest_index(rgb, 256)),
            ColorDepth::Ansi16 => ansi16(nearest_index(rgb, 16)),
        }
    }

    fn fg(self, fallback: Color, rgb: Option<Rgb>) -> Style {
        if self.color {
            Style::new().fg(self.resolve(fallback, rgb))
        } else {
            Style::new()
        }
    }

    pub fn base(self) -> Style {
        if self.color
            && let Some(theme) = self.omarchy
        {
            Style::new()
                .fg(self.resolve(Color::White, Some(theme.colors.foreground)))
                .bg(self.resolve(Color::Black, Some(theme.colors.background)))
        } else {
            Style::new()
        }
    }

    pub fn muted(self) -> Style {
        if self.color {
            self.fg(
                Color::DarkGray,
                self.omarchy.map(|theme| theme.colors.light_foreground),
            )
        } else {
            Style::new().add_modifier(Modifier::DIM)
        }
    }
    pub fn accent(self) -> Style {
        self.fg(Color::Cyan, self.omarchy.map(|theme| theme.colors.accent))
    }
    pub fn success(self) -> Style {
        self.fg(Color::Green, self.omarchy.map(|theme| theme.colors.green))
    }
    pub fn warning(self) -> Style {
        self.fg(Color::Yellow, self.omarchy.map(|theme| theme.colors.yellow))
    }
    pub fn error(self) -> Style {
        self.fg(Color::Red, self.omarchy.map(|theme| theme.colors.red))
    }
    pub fn recording(self) -> Style {
        self.fg(Color::Red, self.omarchy.map(|theme| theme.shell.active))
            .add_modifier(Modifier::BOLD)
    }
    pub fn border(self) -> Style {
        if self.color {
            self.fg(
                Color::DarkGray,
                self.omarchy.map(|theme| theme.shell.normal_border),
            )
        } else {
            Style::new().add_modifier(Modifier::DIM)
        }
    }
    pub fn title(self) -> Style {
        Style::new().add_modifier(Modifier::BOLD)
    }
    pub fn heading(self) -> Style {
        self.muted().add_modifier(Modifier::BOLD)
    }
    pub fn key(self) -> Style {
        self.accent().add_modifier(Modifier::BOLD)
    }
    /// Underlined accent for a URL. Underline remains when color is off.
    pub fn link(self) -> Style {
        self.accent().add_modifier(Modifier::UNDERLINED)
    }
    pub fn code(self) -> Style {
        self.fg(Color::Green, self.omarchy.map(|theme| theme.colors.green))
    }
    pub fn plain(self) -> bool {
        !self.color
    }
    pub fn selected(self) -> Style {
        if !self.color {
            Style::new().add_modifier(Modifier::BOLD | Modifier::REVERSED)
        } else if let Some(theme) = self.omarchy {
            Style::new()
                .fg(self.resolve(Color::White, Some(theme.shell.selected_color)))
                .bg(self.resolve(Color::Cyan, Some(theme.colors.selection)))
                .add_modifier(Modifier::BOLD)
        } else {
            self.accent().add_modifier(Modifier::BOLD)
        }
    }
    /// Solid label for warnings and errors so they stand out from the hints.
    pub fn badge(self, tone: super::widgets::Tone) -> Style {
        use super::widgets::Tone;
        let base = Style::new().add_modifier(Modifier::BOLD);
        if !self.color {
            return base.add_modifier(Modifier::REVERSED);
        }
        let Some(theme) = self.omarchy else {
            return match tone {
                Tone::Error => base.fg(Color::White).bg(Color::Red),
                Tone::Warning => base.fg(Color::Black).bg(Color::Yellow),
                Tone::Success => base.fg(Color::Black).bg(Color::Green),
                Tone::Info => base.fg(Color::Black).bg(Color::Cyan),
            };
        };
        let (fallback, background) = match tone {
            Tone::Error => (Color::Red, theme.colors.red),
            Tone::Warning => (Color::Yellow, theme.colors.yellow),
            Tone::Success => (Color::Green, theme.colors.green),
            Tone::Info => (Color::Cyan, theme.colors.accent),
        };
        base.fg(self.resolve(contrast(background), None))
            .bg(self.resolve(fallback, Some(background)))
    }
    pub fn active_tab(self) -> Style {
        if !self.color {
            self.title().add_modifier(Modifier::REVERSED)
        } else if let Some(theme) = self.omarchy {
            self.title()
                .fg(self.resolve(Color::White, Some(theme.shell.selected_color)))
                .bg(self.resolve(Color::White, Some(theme.colors.selection)))
        } else {
            self.title().fg(Color::Black).bg(Color::White)
        }
    }
    pub fn brand(self) -> Style {
        if !self.color {
            Style::new().add_modifier(Modifier::BOLD | Modifier::REVERSED)
        } else if let Some(theme) = self.omarchy {
            let background = theme.colors.accent;
            Style::new()
                .fg(self.resolve(contrast(background), None))
                .bg(self.resolve(Color::Cyan, Some(background)))
                .add_modifier(Modifier::BOLD)
        } else {
            Style::new()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        }
    }
}

fn contrast(background: Rgb) -> Color {
    if background.luminance() >= 145 {
        Color::Black
    } else {
        Color::White
    }
}

fn nearest_index(rgb: Rgb, limit: u16) -> u8 {
    (0..limit)
        .min_by_key(|index| {
            let candidate = indexed_rgb(*index as u8);
            let dr = i32::from(rgb.r) - i32::from(candidate.r);
            let dg = i32::from(rgb.g) - i32::from(candidate.g);
            let db = i32::from(rgb.b) - i32::from(candidate.b);
            (dr * dr + dg * dg + db * db) as u32
        })
        .unwrap_or_default() as u8
}

fn indexed_rgb(index: u8) -> Rgb {
    const ANSI: [Rgb; 16] = [
        Rgb::new(0, 0, 0),
        Rgb::new(205, 0, 0),
        Rgb::new(0, 205, 0),
        Rgb::new(205, 205, 0),
        Rgb::new(0, 0, 238),
        Rgb::new(205, 0, 205),
        Rgb::new(0, 205, 205),
        Rgb::new(229, 229, 229),
        Rgb::new(127, 127, 127),
        Rgb::new(255, 0, 0),
        Rgb::new(0, 255, 0),
        Rgb::new(255, 255, 0),
        Rgb::new(92, 92, 255),
        Rgb::new(255, 0, 255),
        Rgb::new(0, 255, 255),
        Rgb::new(255, 255, 255),
    ];
    match index {
        0..=15 => ANSI[index as usize],
        16..=231 => {
            const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
            let n = index - 16;
            Rgb::new(
                LEVELS[(n / 36) as usize],
                LEVELS[((n / 6) % 6) as usize],
                LEVELS[(n % 6) as usize],
            )
        }
        _ => {
            let gray = 8 + (index - 232) * 10;
            Rgb::new(gray, gray, gray)
        }
    }
}

fn ansi16(index: u8) -> Color {
    match index {
        0 => Color::Black,
        1 => Color::Red,
        2 => Color::Green,
        3 => Color::Yellow,
        4 => Color::Blue,
        5 => Color::Magenta,
        6 => Color::Cyan,
        7 => Color::Gray,
        8 => Color::DarkGray,
        9 => Color::LightRed,
        10 => Color::LightGreen,
        11 => Color::LightYellow,
        12 => Color::LightBlue,
        13 => Color::LightMagenta,
        14 => Color::LightCyan,
        _ => Color::White,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_terminal_depth_and_respects_color_opt_outs() {
        for (no_color, term, colorterm, expected) in [
            (true, "xterm-256color", "truecolor", ColorDepth::None),
            (false, "dumb", "truecolor", ColorDepth::None),
            (false, "xterm-256color", "truecolor", ColorDepth::TrueColor),
            (false, "xterm-256color", "", ColorDepth::Ansi256),
            (false, "screen", "", ColorDepth::Ansi16),
        ] {
            assert_eq!(depth_for(no_color, term, colorterm), expected);
        }
        let mono = Theme::with_omarchy(false, Some(preview()), ColorDepth::None);
        for style in [
            mono.base(),
            mono.selected(),
            mono.badge(super::super::widgets::Tone::Error),
        ] {
            assert_eq!(style.fg, None);
            assert_eq!(style.bg, None);
        }
    }

    fn preview() -> OmarchyTheme {
        OmarchyTheme::screenshot_preview()
    }

    #[test]
    fn monochrome_theme_uses_emphasis_instead_of_color() {
        let mono = Theme::new(false);
        for style in [
            mono.accent(),
            mono.error(),
            mono.recording(),
            mono.selected(),
            mono.active_tab(),
        ] {
            assert_eq!(style.fg, None);
            assert_eq!(style.bg, None);
        }
        assert!(mono.active_tab().add_modifier.contains(Modifier::REVERSED));
        assert_eq!(Theme::new(true).active_tab().bg, Some(Color::White));
        assert!(mono.selected().add_modifier.contains(Modifier::REVERSED));
        assert!(mono.muted().add_modifier.contains(Modifier::DIM));
        assert_eq!(Theme::new(true).accent().fg, Some(Color::Cyan));
    }

    #[test]
    fn omarchy_theme_uses_semantic_colors_and_selection() {
        let palette = preview();
        let theme = Theme::with_omarchy(true, Some(palette), ColorDepth::TrueColor);
        assert_eq!(
            theme.accent().fg,
            Some(Color::Rgb(
                palette.colors.accent.r,
                palette.colors.accent.g,
                palette.colors.accent.b
            ))
        );
        assert_eq!(
            theme.selected().bg,
            Some(Color::Rgb(
                palette.colors.selection.r,
                palette.colors.selection.g,
                palette.colors.selection.b
            ))
        );
        assert_eq!(
            theme.badge(super::super::widgets::Tone::Success).bg,
            Some(Color::Rgb(
                palette.colors.green.r,
                palette.colors.green.g,
                palette.colors.green.b
            ))
        );
    }

    #[test]
    fn omarchy_colors_degrade_to_256_and_16_color_terminals() {
        let palette = preview();
        let custom = Some(palette);
        let accent = palette.colors.accent;
        assert!(matches!(
            Theme::with_omarchy(true, custom, ColorDepth::Ansi256)
                .accent()
                .fg,
            Some(Color::Indexed(_))
        ));
        assert!(matches!(
            Theme::with_omarchy(true, custom, ColorDepth::Ansi16)
                .accent()
                .fg,
            Some(
                Color::Black
                    | Color::Red
                    | Color::Green
                    | Color::Yellow
                    | Color::Blue
                    | Color::Magenta
                    | Color::Cyan
                    | Color::Gray
                    | Color::DarkGray
                    | Color::LightRed
                    | Color::LightGreen
                    | Color::LightYellow
                    | Color::LightBlue
                    | Color::LightMagenta
                    | Color::LightCyan
                    | Color::White
            )
        ));
        assert!(nearest_index(accent, 16) < 16);
        assert!(nearest_index(accent, 256) < 232);
    }
}
