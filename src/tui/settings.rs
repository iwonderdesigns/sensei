mod agents;
use super::{feature::Feature, theme::theme, widgets::Hint};
use crate::catalog::{Catalog, knowledge::*};
use anyhow::Result;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    prelude::*,
    widgets::{Block, Borders, Paragraph, Wrap},
};
use std::time::{Duration, Instant};
pub(super) fn open() -> Result<Box<dyn Feature>> {
    with_backend(None)
}
fn with_backend(db: Option<Catalog>) -> Result<Box<dyn Feature>> {
    let state = request(&db, Command::Status)?;
    Ok(Box::new(Settings {
        rows: state.rows,
        minutes: state.minutes,
        db,
        selected: 0,
        last: Instant::now(),
        dialog: None,
        notice: String::new(),
        quit: false,
        targets: vec![],
        sidebar: false,
        agents: None,
        nav: [Rect::default(); 2],
    }))
}
fn request(db: &Option<Catalog>, command: Command) -> Result<State> {
    if let Some(db) = db {
        return command.execute(db, &mut crate::memory::local_embedder(), None);
    }
    crate::server::index(command.with_vault_listings()?, true)
}
struct Settings {
    db: Option<Catalog>,
    rows: Vec<Row>,
    minutes: i64,
    selected: usize,
    last: Instant,
    dialog: Option<char>,
    notice: String,
    quit: bool,
    targets: Vec<(Rect, usize)>,
    sidebar: bool,
    agents: Option<agents::Agents>,
    nav: [Rect; 2],
}
impl Settings {
    fn page(&mut self, agents: bool) {
        self.targets.clear();
        self.notice.clear();
        self.agents = if agents {
            match agents::Agents::open() {
                Ok(page) => Some(page),
                Err(_) => {
                    self.notice = "Cannot load agent settings. Check config.toml.".into();
                    None
                }
            }
        } else {
            None
        };
    }
    fn refresh(&mut self) -> Result<()> {
        let state = request(&self.db, Command::Status)?;
        let next = state.rows;
        self.selected = self
            .rows
            .get(self.selected)
            .and_then(|old| {
                next.iter()
                    .position(|r| r.kind == old.kind && r.conn == old.conn)
            })
            .unwrap_or(next.len());
        self.rows = next;
        self.minutes = state.minutes;
        self.last = Instant::now();
        Ok(())
    }
    fn apply(&mut self, k: char) -> Result<()> {
        let row = self.rows.get(self.selected);
        let command = if k == ' ' {
            if let Some(r) = row {
                let target = Target {
                    source: r.kind.clone(),
                    connection: Some(r.conn.clone()),
                };
                if r.id == 0 {
                    Command::Enable(target)
                } else {
                    Command::Disable(target)
                }
            } else {
                let minutes = match self.minutes {
                    0 => 5,
                    5 => 15,
                    15 => 30,
                    30 => 60,
                    _ => 0,
                };
                Command::Configure {
                    manual: minutes == 0,
                    interval: Some(format!("{minutes}m")),
                }
            }
        } else {
            let filter = if k.is_uppercase() {
                Filter::default()
            } else {
                let Some(r) = row.filter(|r| r.id != 0) else {
                    return Ok(());
                };
                Filter {
                    source: Some(r.kind.clone()),
                    connection: Some(r.conn.clone()),
                    ..Default::default()
                }
            };
            if k.eq_ignore_ascii_case(&'r') {
                Command::Rebuild(filter)
            } else {
                Command::Sync(filter)
            }
        };
        request(&self.db, command)?;
        self.refresh()
    }
    fn action(&mut self, k: char) {
        self.notice.clear();
        if self.apply(k).is_err() {
            self.notice = "Could not save settings. Retry.".into();
        }
    }
}
impl Feature for Settings {
    fn title(&self) -> &'static str {
        "Settings"
    }
    fn status(&self) -> Line<'static> {
        if self.agents.is_some() {
            "Agents"
        } else {
            "Memory"
        }
        .into()
    }
    fn has_modal(&self) -> bool {
        self.dialog.is_some()
    }
    fn take_quit_request(&mut self) -> bool {
        std::mem::take(&mut self.quit)
    }
    fn tick(&mut self) -> Result<()> {
        if self.agents.is_none()
            && self.dialog.is_none()
            && self.last.elapsed() > Duration::from_secs(2)
        {
            self.last = Instant::now();
            if self.db.is_none() && !crate::server::running().unwrap_or(false) {
                self.notice = "Server stopped. A memory action will start it.".into();
            } else if self.refresh().is_err() {
                self.notice = "Unable to refresh settings".into();
            }
        }
        Ok(())
    }
    fn key(&mut self, key: KeyEvent) -> Result<()> {
        use KeyCode::*;
        if let Some(k) = self.dialog.take() {
            if k != '?' && matches!(key.code, Char('y') | Enter) {
                self.action(k);
            }
            return Ok(());
        }
        match key.code {
            Char('q') => self.quit = true,
            Left | Esc => self.sidebar = true,
            Right | Enter if self.sidebar => self.sidebar = false,
            Char('a') => {
                self.page(true);
                self.sidebar = false;
            }
            Char('m') => {
                self.page(false);
                self.sidebar = false;
            }
            Down if self.sidebar => self.page(true),
            Up if self.sidebar => self.page(false),
            _ if self.sidebar => {}
            Char('r') if self.agents.is_some() => self.page(true),
            code if self.agents.is_some() => self.agents.as_mut().unwrap().key(code),
            Char('?') => self.dialog = Some('?'),
            Down => self.selected = (self.selected + 1).min(self.rows.len()),
            Up => self.selected = self.selected.saturating_sub(1),
            Char(' ') | Enter => {
                if self.rows.get(self.selected).is_some_and(|r| r.id != 0) {
                    self.dialog = Some(' ')
                } else {
                    self.action(' ')
                }
            }
            Char(k @ ('s' | 'S')) => self.action(k),
            Char(k @ ('r' | 'R'))
                if k == 'R' || self.rows.get(self.selected).is_some_and(|r| r.id != 0) =>
            {
                self.dialog = Some(k)
            }
            _ => {}
        }
        Ok(())
    }
    fn click(&mut self, p: Position) -> Result<()> {
        if self.dialog.is_none()
            && let Some(index) = self.nav.iter().position(|rect| rect.contains(p))
        {
            self.page(index == 1);
            self.sidebar = false;
            return Ok(());
        }
        if self.dialog.is_none()
            && let Some(&(_, i)) = self.targets.iter().find(|(a, _)| a.contains(p))
        {
            self.sidebar = false;
            if let Some(page) = &mut self.agents {
                page.click(i);
                return Ok(());
            }
            self.selected = i;
            self.key(KeyCode::Enter.into())?;
        }
        Ok(())
    }
    fn hints(&self) -> (Vec<Hint>, Vec<Hint>) {
        if self.agents.is_some() {
            return (
                vec![
                    ("m", "Memory"),
                    ("↑↓", "Select"),
                    ("Space", "Change"),
                    ("r", "Reload"),
                ],
                vec![("q", "Quit")],
            );
        }
        (
            vec![
                ("a", "Agents"),
                ("↑↓", "Select"),
                ("Space", "Change"),
                ("s", "Sync"),
                ("r", "Rebuild"),
                ("?", "Help"),
            ],
            vec![("q", "Quit")],
        )
    }
    fn draw(&mut self, f: &mut Frame, area: Rect) {
        let t = theme();
        self.targets.clear();
        let mut a = area.inner(Margin::new(1, 0));
        self.nav.fill(Rect::default());
        if a.width >= 82 {
            let [nav, main] = Layout::horizontal([Constraint::Length(16), Constraint::Min(0)])
                .spacing(1)
                .areas(a);
            let divider = Block::new()
                .borders(Borders::RIGHT)
                .border_style(t.border());
            let inner = divider.inner(nav);
            f.render_widget(divider, nav);
            for (i, (name, description)) in [("Memory", "Data sources"), ("Agents", "AI defaults")]
                .into_iter()
                .enumerate()
            {
                let active = i == usize::from(self.agents.is_some());
                let mut style = if active { t.key() } else { Style::default() };
                if active && self.sidebar {
                    style = style.add_modifier(Modifier::UNDERLINED);
                }
                let bar = super::widgets::selection_bar(active);
                let lines = vec![
                    Line::from(vec![bar.clone(), Span::styled(name, style)]),
                    Line::from(vec![bar, Span::styled(description, t.muted())]),
                ];
                let y = inner.y.saturating_add(3 * i as u16);
                self.nav[i] = Rect::new(inner.x, y, inner.width, 2).intersection(inner);
                f.render_widget(Paragraph::new(lines), self.nav[i]);
            }
            a = main;
        }
        if let Some(page) = &self.agents {
            page.draw(f, a, self.sidebar, &mut self.targets);
            return;
        }
        let label = if self.sidebar {
            "Memory   → Open"
        } else {
            "Memory  /  Knowledge sources"
        };
        let mut lines = vec![Line::styled(label, t.title())];
        let height = usize::from(a.height.saturating_sub(7)).max(1);
        let offset = (self.selected + 1).saturating_sub(height);
        for i in (offset..=self.rows.len()).take(height) {
            let y = a.y.saturating_add(lines.len() as u16);
            self.targets.push((Rect::new(a.x, y, a.width, 1), i));
            let text = if let Some(r) = self.rows.get(i) {
                format!("{:<16} {}", r.state, r.label())
            } else if self.minutes == 0 {
                "Sync interval    Manual only".into()
            } else {
                format!("Sync interval    {} minutes", self.minutes)
            };
            lines.push(Line::styled(
                super::widgets::truncate(&text, a.width as usize),
                if i == self.selected && !self.sidebar {
                    t.selected()
                } else {
                    Style::default()
                },
            ));
        }
        let total: i64 = self.rows.iter().map(|r| r.items).sum();
        let chunks: i64 = self.rows.iter().map(|r| r.chunks).sum();
        let pending = self
            .rows
            .iter()
            .filter(|r| matches!(r.state.as_str(), "Pending" | "Indexing"))
            .count();
        let failed = self
            .rows
            .iter()
            .filter(|r| r.state == "Needs attention")
            .count();
        lines.push(Line::styled(
            format!(
                "Total {total} items · {chunks} passages · {pending} pending · {failed} failed"
            ),
            t.muted(),
        ));
        if let Some(r) = self.rows.get(self.selected) {
            let when = if r.synced == 0 {
                "Never".into()
            } else {
                chrono::DateTime::from_timestamp(r.synced, 0)
                    .map(|x| {
                        x.with_timezone(&chrono::Local)
                            .format("%b %d %H:%M")
                            .to_string()
                    })
                    .unwrap_or_default()
            };
            lines.push(Line::styled(
                format!(
                    "{} items · {} passages · Last sync {}",
                    r.items, r.chunks, when
                ),
                t.title(),
            ));
            lines.push(Line::from(match r.kind.as_str(){"notes"=>"Agents can search notes. Only embeddings and references are saved. Excerpts load live.","secrets"=>"Agents can search titles, categories and tags. Secret values are excluded.",_=>"Agents can search local transcripts and see timestamps."}));
            if r.state == "Needs attention" {
                lines.push(Line::from(
                    "Check provider and model access, then press s to retry.",
                ));
            }
        } else {
            lines.push(Line::from(
                "Space cycles manual, 5, 15, 30 and 60 minutes. Runs while Sensei or MCP is open.",
            ));
        }
        lines.push(Line::styled(self.notice.clone(), t.muted()));
        if let Some(k) = self.dialog {
            lines = vec![
                Line::styled("Memory", t.title()),
                Line::from(match k {
                    '?' => {
                        "↑↓ Select · Space Toggle or change interval · s Sync · S Sync all · r Rebuild · R Rebuild all · Esc Back · → Open · Tab Next tab"
                    }
                    ' ' => "Disable selected source and erase its index? Originals are preserved.",
                    'R' => "Rebuild all enabled indexes? Originals are preserved.",
                    _ => "Rebuild selected index? Originals are preserved.",
                }),
                Line::from(if k == '?' {
                    "Any key to close"
                } else {
                    "Enter Confirm    Esc Cancel"
                }),
            ];
        }
        f.render_widget(Paragraph::new(lines).wrap(Wrap { trim: false }), a);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_toggle_confirm_and_resize() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("test.db");
        let mut tab = with_backend(Some(Catalog::open_for_tests(&path)?))?;
        for width in [32, 80, 84, 120] {
            let mut terminal = Terminal::new(ratatui::backend::TestBackend::new(width, 18))?;
            terminal.draw(|f| tab.draw(f, f.area()))?;
            if width >= 84 {
                let buffer = terminal.backend().buffer();
                assert_eq!(buffer[(14, 1)].symbol(), "s");
                assert_eq!(buffer[(15, 1)].symbol(), " ");
                assert_eq!(buffer[(16, 1)].symbol(), "│");
                assert_eq!(buffer[(1, 0)].symbol(), "▌");
                assert_eq!(buffer[(1, 1)].symbol(), "▌");
                assert_eq!(buffer[(3, 4)].symbol(), "A");
                tab.key(KeyCode::Left.into())?;
                terminal.draw(|f| tab.draw(f, f.area()))?;
                assert!(
                    terminal.backend().buffer()[(3, 0)]
                        .modifier
                        .contains(Modifier::UNDERLINED)
                );
                tab.key(KeyCode::Right.into())?;
            }
        }
        tab.key(KeyCode::Char(' ').into())?;
        tab.key(KeyCode::Enter.into())?;
        assert!(tab.has_modal());
        tab.key(KeyCode::Esc.into())?;
        let c = Catalog::open_for_tests(&path)?;
        assert_ne!(rows(&c)?[0].id, 0);
        tab.key(KeyCode::Enter.into())?;
        tab.key(KeyCode::Enter.into())?;
        assert_eq!(rows(&c)?[0].id, 0);
        tab.key(KeyCode::Down.into())?;
        tab.key(KeyCode::Enter.into())?;
        assert_eq!(interval(&c)?, 30);
        Ok(())
    }
}
