use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use toml::Value;

pub const REFRESH_INTERVAL: Duration = Duration::from_millis(750);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    pub fn parse(value: &str) -> Option<Self> {
        let digits = value.strip_prefix('#')?;
        if digits.len() != 6 {
            return None;
        }
        let bytes = digits.as_bytes();
        let pair = |start| std::str::from_utf8(&bytes[start..start + 2]).ok();
        Some(Self {
            r: u8::from_str_radix(pair(0)?, 16).ok()?,
            g: u8::from_str_radix(pair(2)?, 16).ok()?,
            b: u8::from_str_radix(pair(4)?, 16).ok()?,
        })
    }

    pub fn luminance(self) -> u16 {
        ((u32::from(self.r) * 299 + u32::from(self.g) * 587 + u32::from(self.b) * 114) / 1000)
            as u16
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    pub accent: Rgb,
    pub selection: Rgb,
    pub muted: Rgb,
    pub background: Rgb,
    pub dark_background: Rgb,
    pub darker_background: Rgb,
    pub lighter_background: Rgb,
    pub foreground: Rgb,
    pub dark_foreground: Rgb,
    pub light_foreground: Rgb,
    pub bright_foreground: Rgb,
    pub red: Rgb,
    pub yellow: Rgb,
    pub orange: Rgb,
    pub green: Rgb,
    pub cyan: Rgb,
    pub blue: Rgb,
    pub magenta: Rgb,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shell {
    pub bar_background: Rgb,
    pub bar_text: Rgb,
    pub active: Rgb,
    pub active_border: Rgb,
    pub active_border_foreground: Rgb,
    pub normal_color: Rgb,
    pub normal_fill_alpha: f32,
    pub normal_border: Rgb,
    pub normal_border_width: f32,
    pub normal_border_alpha: f32,
    pub hover_fill_alpha: f32,
    pub focus_color: Rgb,
    pub focus_border: Rgb,
    pub focus_border_width: f32,
    pub focus_border_alpha: f32,
    pub selected_color: Rgb,
    pub selected_fill_alpha: f32,
    pub selection_fill_alpha: f32,
    pub font_size: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OmarchyTheme {
    pub dark: bool,
    pub colors: Colors,
    pub shell: Shell,
}

impl OmarchyTheme {
    fn parse(colors_text: &str, shell_text: Option<&str>) -> Option<Self> {
        let colors_value = toml::from_str::<Value>(colors_text).ok()?;
        let accent = color(&colors_value, "accent")?;
        let background = color(&colors_value, "background")?;
        let foreground = color(&colors_value, "foreground")?;
        let colors_table = Some(&colors_value);
        let colors = Colors {
            accent,
            selection: color_or(colors_table, "selection", accent),
            muted: color_or(colors_table, "muted", foreground),
            background,
            dark_background: color_or(colors_table, "dark_background", background),
            darker_background: color_or(colors_table, "darker_background", background),
            lighter_background: color_or(colors_table, "lighter_background", background),
            foreground,
            dark_foreground: color_or(colors_table, "dark_foreground", foreground),
            light_foreground: color_or(colors_table, "light_foreground", foreground),
            bright_foreground: color_or(colors_table, "bright_foreground", foreground),
            red: color_or(colors_table, "red", Rgb::new(208, 72, 72)),
            yellow: color_or(colors_table, "yellow", Rgb::new(218, 166, 66)),
            orange: color_or(colors_table, "orange", accent),
            green: color_or(colors_table, "green", Rgb::new(72, 168, 112)),
            cyan: color_or(colors_table, "cyan", accent),
            blue: color_or(colors_table, "blue", accent),
            magenta: color_or(colors_table, "magenta", accent),
        };
        let dark = match colors_value.get("mode").and_then(Value::as_str) {
            Some("dark") => true,
            Some("light") => false,
            _ => background.luminance() < 128,
        };
        let shell_value = shell_text.and_then(|text| toml::from_str::<Value>(text).ok());
        let bar = section(shell_value.as_ref(), "bar");
        let hyprland = section(shell_value.as_ref(), "hyprland");
        let controls = section(shell_value.as_ref(), "controls");
        let font = section(shell_value.as_ref(), "font");
        let shell = Shell {
            bar_background: color_or(bar, "background", background),
            bar_text: color_or(bar, "text", foreground),
            active: color_or(bar, "active", colors.red),
            active_border: color_or(hyprland, "active-border", accent),
            active_border_foreground: color_or(hyprland, "active-border-foreground", foreground),
            normal_color: color_or(controls, "normal-color", foreground),
            normal_fill_alpha: number_or(controls, "normal-fill-alpha", 0.04, 0.0, 1.0),
            normal_border: color_or(controls, "normal-border", colors.muted),
            normal_border_width: number_or(controls, "normal-border-width", 1.0, 0.0, 8.0),
            normal_border_alpha: number_or(controls, "normal-border-alpha", 0.4, 0.0, 1.0),
            hover_fill_alpha: number_or(controls, "hover-cursor-fill-alpha", 0.08, 0.0, 1.0),
            focus_color: color_or(controls, "focus-color", accent),
            focus_border: color_or(controls, "focus-border", accent),
            focus_border_width: number_or(controls, "focus-border-width", 1.0, 0.0, 8.0),
            focus_border_alpha: number_or(controls, "focus-border-alpha", 0.25, 0.0, 1.0),
            selected_color: color_or(controls, "selected-color", foreground),
            selected_fill_alpha: number_or(controls, "selected-fill-alpha", 0.18, 0.0, 1.0),
            selection_fill_alpha: number_or(controls, "selection-fill-alpha", 0.35, 0.0, 1.0),
            font_size: number_or(font, "base-size", 12.0, 6.0, 48.0),
        };
        Some(Self {
            dark,
            colors,
            shell,
        })
    }

    #[cfg(any(feature = "screenshots", test))]
    pub fn screenshot_preview() -> Self {
        let colors = Colors {
            accent: Rgb::new(218, 174, 106),
            selection: Rgb::new(39, 79, 91),
            muted: Rgb::new(99, 137, 148),
            background: Rgb::new(20, 31, 42),
            dark_background: Rgb::new(13, 22, 31),
            darker_background: Rgb::new(8, 15, 22),
            lighter_background: Rgb::new(28, 43, 56),
            foreground: Rgb::new(232, 224, 208),
            dark_foreground: Rgb::new(87, 137, 146),
            light_foreground: Rgb::new(180, 199, 197),
            bright_foreground: Rgb::new(246, 239, 223),
            red: Rgb::new(222, 101, 82),
            yellow: Rgb::new(221, 174, 100),
            orange: Rgb::new(218, 145, 83),
            green: Rgb::new(95, 166, 119),
            cyan: Rgb::new(112, 177, 177),
            blue: Rgb::new(91, 143, 173),
            magenta: Rgb::new(162, 120, 167),
        };
        Self {
            dark: true,
            shell: Shell {
                bar_background: colors.background,
                bar_text: colors.foreground,
                active: colors.red,
                active_border: colors.accent,
                active_border_foreground: colors.foreground,
                normal_color: colors.foreground,
                normal_fill_alpha: 0.04,
                normal_border: colors.foreground,
                normal_border_width: 1.0,
                normal_border_alpha: 0.4,
                hover_fill_alpha: 0.08,
                focus_color: colors.foreground,
                focus_border: colors.accent,
                focus_border_width: 1.0,
                focus_border_alpha: 0.25,
                selected_color: colors.foreground,
                selected_fill_alpha: 0.18,
                selection_fill_alpha: 0.35,
                font_size: 12.0,
            },
            colors,
        }
    }
}

pub struct ThemeLoader {
    directory: Option<PathBuf>,
    interval: Duration,
    last_poll: Option<Instant>,
    last_contents: Option<(Option<String>, Option<String>)>,
    current: Option<OmarchyTheme>,
}

impl ThemeLoader {
    pub fn new() -> Self {
        #[cfg(target_os = "linux")]
        let directory = std::env::var_os("HOME")
            .map(PathBuf::from)
            .map(|home| home.join(".local/state/omarchy/current/theme"));
        #[cfg(not(target_os = "linux"))]
        let directory = None;
        Self::with_interval(directory, REFRESH_INTERVAL)
    }

    fn with_interval(directory: Option<PathBuf>, interval: Duration) -> Self {
        Self {
            directory,
            interval,
            last_poll: None,
            last_contents: None,
            current: None,
        }
    }

    pub fn refresh(&mut self) -> Option<OmarchyTheme> {
        if self
            .last_poll
            .is_some_and(|last| last.elapsed() < self.interval)
        {
            return self.current;
        }
        self.last_poll = Some(Instant::now());
        let Some(directory) = &self.directory else {
            self.current = None;
            return None;
        };
        let contents = (
            read_optional(&directory.join("colors.toml")),
            read_optional(&directory.join("shell.toml")),
        );
        if self.last_contents.as_ref() != Some(&contents) {
            self.current = contents
                .0
                .as_deref()
                .and_then(|colors| OmarchyTheme::parse(colors, contents.1.as_deref()));
            self.last_contents = Some(contents);
        }
        self.current
    }
}

fn read_optional(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn section<'a>(root: Option<&'a Value>, name: &str) -> Option<&'a Value> {
    root.and_then(|value| value.get(name))
}

fn color(table: &Value, name: &str) -> Option<Rgb> {
    Rgb::parse(table.get(name)?.as_str()?)
}

fn color_or(table: Option<&Value>, name: &str, fallback: Rgb) -> Rgb {
    table
        .and_then(|value| color(value, name))
        .unwrap_or(fallback)
}

fn number_or(table: Option<&Value>, name: &str, fallback: f32, min: f32, max: f32) -> f32 {
    let Some(value) = table.and_then(|value| value.get(name)) else {
        return fallback;
    };
    let number = value
        .as_float()
        .or_else(|| value.as_integer().map(|integer| integer as f64));
    number
        .filter(|number| {
            number.is_finite() && *number >= f64::from(min) && *number <= f64::from(max)
        })
        .map_or(fallback, |number| number as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    const COLORS: &str = r##"
mode = "dark"
accent = "#faa968"
selection = "#134e5a"
muted = "#2a6b78"
background = "#05182e"
dark_background = "#031222"
darker_background = "#020c17"
lighter_background = "#0a2540"
foreground = "#f6dcac"
dark_foreground = "#3f8f8a"
light_foreground = "#a7c9c6"
bright_foreground = "#f6dcac"
red = "#f85525"
yellow = "#e97b3c"
orange = "#faa968"
green = "#028391"
cyan = "#8cbfb8"
blue = "#3f8f8a"
magenta = "#3f8f8a"
"##;

    const SHELL: &str = r##"
[bar]
background = "#05182e"
text = "#f6dcac"
active = "#f85525"

[hyprland]
active-border = "#faa968"
active-border-foreground = "#f6dcac"

[controls]
normal-border = "#f6dcac"
normal-border-width = 2
normal-border-alpha = 0.4
focus-color = "#f6dcac"
focus-border = "#faa968"
focus-border-width = 2
focus-border-alpha = 0.25
selected-color = "#f6dcac"
selected-fill-alpha = 0.18
selection-fill-alpha = 0.35

[font]
base-size = 14
"##;

    #[test]
    fn parses_active_palette_and_shell_roles() {
        let theme = OmarchyTheme::parse(COLORS, Some(SHELL)).unwrap();
        assert!(theme.dark);
        assert_eq!(theme.colors.accent, Rgb::new(250, 169, 104));
        assert_eq!(theme.colors.selection, Rgb::new(19, 78, 90));
        assert_eq!(theme.shell.active, Rgb::new(248, 85, 37));
        assert_eq!(theme.shell.active_border, Rgb::new(250, 169, 104));
        assert_eq!(theme.shell.normal_border_width, 2.0);
        assert_eq!(theme.shell.focus_border_width, 2.0);
        assert_eq!(theme.shell.font_size, 14.0);
    }

    #[test]
    fn malformed_colors_fall_back_and_incomplete_shell_uses_defaults() {
        assert!(OmarchyTheme::parse("not = [valid", Some(SHELL)).is_none());
        assert!(OmarchyTheme::parse("mode = 'dark'", Some(SHELL)).is_none());
        let theme = OmarchyTheme::parse(COLORS, Some("broken = [")).unwrap();
        assert_eq!(theme.shell.font_size, 12.0);
        assert_eq!(theme.shell.active_border, theme.colors.accent);
    }

    #[test]
    fn reloads_replaced_files_and_clears_a_broken_palette() {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let directory = std::env::temp_dir().join(format!(
            "sensei-omarchy-theme-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        let _cleanup = Cleanup(directory.clone());
        fs::write(directory.join("colors.toml"), COLORS).unwrap();
        fs::write(directory.join("shell.toml"), SHELL).unwrap();
        let mut loader = ThemeLoader::with_interval(Some(directory.clone()), Duration::ZERO);
        let initial = loader.refresh().unwrap();
        assert_eq!(initial.shell.font_size, 14.0);
        fs::write(
            directory.join("colors.toml"),
            COLORS.replace("#faa968", "#d6a86a"),
        )
        .unwrap();
        assert_eq!(
            loader.refresh().unwrap().colors.accent,
            Rgb::new(214, 168, 106)
        );
        fs::write(directory.join("colors.toml"), "invalid = [").unwrap();
        assert!(loader.refresh().is_none());
        fs::remove_file(directory.join("colors.toml")).unwrap();
        assert!(loader.refresh().is_none());
        fs::write(
            directory.join("colors.toml"),
            COLORS.replace("\"dark\"", "\"light\""),
        )
        .unwrap();
        fs::remove_file(directory.join("shell.toml")).unwrap();
        let restored = loader.refresh().unwrap();
        assert!(!restored.dark);
        assert_eq!(restored.shell.font_size, 12.0);
        fs::write(directory.join("shell.toml"), SHELL.replace("14", "16")).unwrap();
        assert_eq!(loader.refresh().unwrap().shell.font_size, 16.0);
    }

    #[cfg(unix)]
    #[test]
    fn follows_replaced_theme_directory_symlinks() {
        let directory =
            std::env::temp_dir().join(format!("sensei-omarchy-symlink-{}", std::process::id()));
        fs::create_dir(&directory).unwrap();
        let _cleanup = Cleanup(directory.clone());
        for name in ["dark", "light"] {
            fs::create_dir(directory.join(name)).unwrap();
            fs::write(
                directory.join(name).join("colors.toml"),
                COLORS.replace("\"dark\"", &format!("\"{name}\"")),
            )
            .unwrap();
        }
        let active = directory.join("theme");
        std::os::unix::fs::symlink(directory.join("dark"), &active).unwrap();
        let mut loader = ThemeLoader::with_interval(Some(active.clone()), Duration::ZERO);
        assert!(loader.refresh().unwrap().dark);
        let next = directory.join("next");
        std::os::unix::fs::symlink(directory.join("light"), &next).unwrap();
        fs::rename(next, active).unwrap();
        assert!(!loader.refresh().unwrap().dark);
    }

    struct Cleanup(PathBuf);

    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}
