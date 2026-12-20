use crate::{omarchy_theme::REFRESH_INTERVAL, style};
use eframe::egui::{self, FontData, FontFamily};
use std::{fs, path::PathBuf, process::Command, time::Instant};

#[derive(Default)]
pub struct Fonts {
    last_poll: Option<Instant>,
    configuration: Vec<Option<Vec<u8>>>,
    enabled: bool,
}

impl Fonts {
    pub fn refresh(&mut self, ctx: &egui::Context, enabled: bool) {
        let id = egui::Id::new("sensei.system-fonts");
        let installed = ctx.data(|data| data.get_temp::<bool>(id).unwrap_or_default());
        if !enabled {
            if self.enabled {
                style::install_fonts(ctx);
                ctx.data_mut(|data| data.remove::<bool>(id));
                *self = Self::default();
            }
            return;
        }
        if installed
            && self
                .last_poll
                .is_some_and(|last| last.elapsed() < REFRESH_INTERVAL)
        {
            return;
        }
        self.last_poll = Some(Instant::now());
        let configuration = configuration();
        if installed && self.enabled && self.configuration == configuration {
            return;
        }
        self.enabled = true;
        self.configuration = configuration;
        let mut fonts = style::font_definitions();
        if let Some(font) = system_font() {
            fonts.font_data.insert("omarchy".into(), font.into());
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                let names = fonts.families.entry(family).or_default();
                names.insert(0, "omarchy".into());
            }
        }
        ctx.set_fonts(fonts);
        ctx.data_mut(|data| data.insert_temp(id, true));
    }
}

fn configuration() -> Vec<Option<Vec<u8>>> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.as_ref().map(|home| home.join(".config")));
    [
        config.map(|path| path.join("fontconfig/fonts.conf")),
        home.map(|path| path.join(".fonts.conf")),
    ]
    .into_iter()
    .map(|path| path.and_then(|path| fs::read(path).ok()))
    .collect()
}

fn system_font() -> Option<FontData> {
    // Omarchy writes its chosen family to fontconfig, not shell.toml.
    let output = Command::new("fc-match")
        .args(["-f", "%{file}\n%{index}\n", "monospace"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    font_from_match(std::str::from_utf8(&output.stdout).ok()?)
}

fn font_from_match(output: &str) -> Option<FontData> {
    let mut lines = output.lines();
    let bytes = fs::read(lines.next()?).ok()?;
    let index = lines.next()?.parse().ok()?;
    // egui panics on invalid font data instead of using its fallback fonts.
    ab_glyph::FontRef::try_from_slice_and_index(&bytes, index).ok()?;
    let mut font = FontData::from_owned(bytes);
    font.index = index;
    Some(font)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_and_invalid_fonts_keep_bundled_fallbacks() {
        assert!(font_from_match("").is_none());
        assert!(font_from_match("/does/not/exist\n0\n").is_none());
        assert!(font_from_match("/dev/null\n0\n").is_none());
        assert!(font_from_match("/dev/null\ninvalid\n").is_none());
    }

    #[test]
    fn disabling_theme_restores_bundled_fonts() {
        let ctx = egui::Context::default();
        let mut fonts = Fonts::default();
        fonts.refresh(&ctx, true);
        assert!(fonts.enabled);
        let last_poll = fonts.last_poll;
        fonts.refresh(&ctx, true);
        assert_eq!(fonts.last_poll, last_poll);
        fonts.refresh(&ctx, false);
        assert!(!fonts.enabled);
        assert!(fonts.last_poll.is_none());
    }

    #[test]
    fn reopening_a_window_installs_fonts_in_the_new_context() {
        let mut fonts = Fonts::default();
        let first = egui::Context::default();
        fonts.refresh(&first, true);
        let reopened = egui::Context::default();
        fonts.refresh(&reopened, true);
        assert_eq!(
            reopened.data(|data| data.get_temp::<bool>(egui::Id::new("sensei.system-fonts"))),
            Some(true)
        );
    }

    #[test]
    fn icon_font_does_not_replace_regular_text() {
        use ab_glyph::Font;
        let data = egui_phosphor::Variant::Regular.font_data();
        let font = ab_glyph::FontRef::try_from_slice(&data.font).unwrap();
        assert_eq!(font.glyph_id('A').0, 0);
        assert_ne!(
            font.glyph_id(style::icon::BRAIN.chars().next().unwrap()).0,
            0
        );
    }
}
