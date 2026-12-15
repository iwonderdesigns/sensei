use super::*;
use crate::agent::{
    Agent, Preferences,
    presets::{PRESETS, Preset, Search},
};
use std::path::PathBuf;

pub(super) struct Agents {
    path: PathBuf,
    prefs: Preferences,
    installed: Vec<&'static Preset>,
    selected: usize,
    notice: String,
}

impl Agents {
    pub fn open() -> Result<Self> {
        let path = crate::paths::config_path()?;
        let search = Search::system();
        Ok(Self {
            prefs: Preferences::load(&path)?,
            path,
            installed: PRESETS
                .iter()
                .filter(|p| p.resolve(&search).is_ok())
                .collect(),
            selected: 0,
            notice: String::new(),
        })
    }

    fn change(&mut self) -> Result<()> {
        let mut next = self.prefs.clone();
        if let Some(p) = self.installed.get(self.selected) {
            if let Some(i) = next.disabled.iter().position(|n| n == p.name) {
                next.disabled.remove(i);
            } else {
                anyhow::ensure!(
                    next.rename.as_deref() != Some(p.name)
                        && next.summarize.as_deref() != Some(p.name)
                        && !matches!(&next.default,Some(Agent::Named(n)) if n==p.name),
                    "Change the assignment before disabling this agent."
                );
                next.disabled.push(p.name.into());
            }
        } else {
            let cycle = |current: Option<&str>| {
                let mut names = self
                    .installed
                    .iter()
                    .map(|p| p.name)
                    .filter(|name| !self.prefs.disabled.iter().any(|n| n == name));
                if let Some(current) = current
                    && !names.any(|n| n == current)
                {
                    return None;
                }
                names.next().map(String::from)
            };
            if self.selected == self.installed.len() {
                next.default = match &next.default {
                    Some(Agent::Named(n)) => cycle(Some(n)),
                    Some(Agent::Command(_)) => {
                        anyhow::bail!("Use sensei agent set to replace the custom command.")
                    }
                    None => cycle(None),
                }
                .map(Agent::Named);
            } else if self.selected == self.installed.len() + 1 {
                next.rename = cycle(next.rename.as_deref());
            } else {
                next.summarize = cycle(next.summarize.as_deref());
            }
        }
        anyhow::ensure!(next != self.prefs, "Enable an installed agent first.");
        next.save(&self.path, &self.prefs)?;
        self.prefs = next;
        Ok(())
    }

    pub fn key(&mut self, key: KeyCode) {
        self.notice.clear();
        match key {
            KeyCode::Up => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down => self.selected = (self.selected + 1).min(self.installed.len() + 2),
            KeyCode::Enter | KeyCode::Char(' ') => {
                self.notice = match self.change() {
                    Ok(()) => "Saved".into(),
                    Err(e) => e.to_string(),
                }
            }
            _ => {}
        }
    }

    fn label(&self, name: &str) -> String {
        self.installed
            .iter()
            .find(|p| p.name == name)
            .map_or_else(|| format!("{name} (unavailable)"), |p| p.display.into())
    }

    pub fn draw(&self, f: &mut Frame, a: Rect, sidebar: bool, targets: &mut Vec<(Rect, usize)>) {
        let t = theme();
        let n = self.installed.len();
        let default = match &self.prefs.default {
            Some(Agent::Named(name)) => self.label(name),
            Some(Agent::Command(_)) => "Custom command".into(),
            None => "None".into(),
        };
        let assignment = |choice: Option<&str>| {
            choice.map_or_else(
                || format!("Use default ({default})"),
                |name| self.label(name),
            )
        };
        let heading = if sidebar {
            "Agents   → Open"
        } else {
            "Available agents"
        };
        let mut rows = vec![(None, heading.to_owned())];
        if n == 0 {
            rows.push((None, "None found · sensei agent list".into()));
        }
        for (i, p) in self.installed.iter().enumerate() {
            let mark = if self.prefs.disabled.iter().any(|name| name == p.name) {
                " "
            } else {
                "x"
            };
            rows.push((Some(i), format!("[{mark}] {}", p.display)));
        }
        rows.push((Some(n), format!("Default   {default}")));
        rows.push((None, "".into()));
        rows.push((None, "Interactions".into()));
        rows.push((
            Some(n + 1),
            format!(
                "Rename secrets   {}",
                assignment(self.prefs.rename.as_deref())
            ),
        ));
        rows.push((
            Some(n + 2),
            format!(
                "Summarize transcripts   {}",
                assignment(self.prefs.summarize.as_deref())
            ),
        ));
        let cursor = rows
            .iter()
            .position(|(i, _)| *i == Some(self.selected))
            .unwrap_or_default();
        let height = usize::from(a.height.saturating_sub(2)).max(1);
        let start = if sidebar {
            0
        } else {
            (cursor + 1).saturating_sub(height)
        };
        let mut lines = vec![];
        for (index, text) in rows.into_iter().skip(start).take(height) {
            let style = if let Some(i) = index {
                targets.push((
                    Rect::new(a.x, a.y.saturating_add(lines.len() as u16), a.width, 1),
                    i,
                ));
                if i == self.selected && !sidebar {
                    t.selected()
                } else {
                    Style::default()
                }
            } else {
                t.title()
            };
            lines.push(Line::styled(
                super::super::widgets::truncate(&text, a.width.into()),
                style,
            ));
        }
        let hint = if !self.notice.is_empty() {
            &self.notice
        } else if self.selected < n {
            "Space enables or disables this agent."
        } else {
            "Space cycles choices. Changes save immediately."
        };
        lines.push(Line::styled(hint, t.muted()));
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), a);
    }
    pub fn click(&mut self, i: usize) {
        self.selected = i;
        self.key(KeyCode::Enter);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn assignments_follow_the_default_until_overridden() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("config.toml");
        let mut page = Agents {
            prefs: Preferences::load(&path)?,
            path: path.clone(),
            installed: PRESETS[..3].iter().collect(),
            selected: 0,
            notice: String::new(),
        };
        let effective = || Preferences::load(&path)?.for_rename();
        let named = |i: usize| Some(Agent::Named(PRESETS[i].name.into()));
        page.click(0);
        page.click(3);
        assert_eq!(effective()?, named(1));
        page.click(4);
        page.click(4);
        assert_eq!(effective()?, named(2));
        assert_eq!(Preferences::load(&path)?.default, named(1));
        page.click(2);
        assert_eq!(Preferences::load(&path)?.disabled, vec![PRESETS[0].name]);
        page.click(4);
        assert_eq!(effective()?, named(1));
        page.click(3);
        assert_eq!(effective()?, named(2));
        page.click(3);
        assert_eq!(effective()?, None);
        Ok(())
    }

    #[test]
    fn summaries_can_override_and_return_to_the_default() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("config.toml");
        let mut page = Agents {
            prefs: Preferences::load(&path)?,
            path: path.clone(),
            installed: PRESETS[..3].iter().collect(),
            selected: 3,
            notice: String::new(),
        };
        let summary = || Preferences::load(&path)?.for_summary();
        let named = |i: usize| Some(Agent::Named(PRESETS[i].name.into()));
        page.key(KeyCode::Enter);
        assert_eq!(summary()?, named(0));
        page.click(1);
        page.click(4);
        page.key(KeyCode::Down);
        page.key(KeyCode::Char(' '));
        page.key(KeyCode::Enter);
        assert_eq!(summary()?, named(2));
        assert_eq!(Preferences::load(&path)?.for_rename()?, named(0));
        page.click(2);
        assert_eq!(Preferences::load(&path)?.disabled, vec![PRESETS[1].name]);
        page.click(5);
        assert_eq!(Preferences::load(&path)?.summarize, None);
        assert_eq!(summary()?, named(0));
        Ok(())
    }

    #[test]
    fn empty_page_renders_and_handles_input() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("config.toml");
        let mut page = Agents {
            prefs: Preferences::load(&path)?,
            path,
            installed: vec![],
            selected: 0,
            notice: String::new(),
        };
        page.key(KeyCode::Down);
        page.key(KeyCode::Enter);
        assert!(!page.path.exists());
        for width in [32, 80, 120] {
            let mut term = Terminal::new(ratatui::backend::TestBackend::new(width, 14))?;
            let mut targets = vec![];
            term.draw(|f| page.draw(f, f.area(), false, &mut targets))?;
            assert_eq!(targets.len(), 3);
        }
        Ok(())
    }
}
