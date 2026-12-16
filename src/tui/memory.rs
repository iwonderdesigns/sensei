use super::{
    editor::TextField,
    feature::Feature,
    mouse::ListHit,
    theme::theme,
    widgets::{self, Hint, printable},
};
use crate::catalog::{Catalog, MemoryEntry};
use anyhow::Result;
use crossterm::event::{KeyCode, KeyEvent};
use ratatui::{
    prelude::*,
    widgets::{List, ListItem, ListState, Paragraph},
};

pub(super) fn open() -> Result<Box<dyn Feature>> {
    Ok(Box::new(MemoryTab::new(Catalog::open_default()?)?))
}

/// A Memory tab over the given catalog, for help screenshots.
#[cfg(feature = "screenshots")]
pub(super) fn for_shots(catalog: Catalog) -> Result<Box<dyn Feature>> {
    Ok(Box::new(MemoryTab::new(catalog)?))
}

struct MemoryTab {
    catalog: Catalog,
    entries: Vec<MemoryEntry>,
    filter: TextField,
    filtering: bool,
    state: ListState,
    hits: ListHit,
    scroll: u16,
    quit: bool,
    failed: bool,
}

impl MemoryTab {
    fn new(catalog: Catalog) -> Result<Self> {
        let entries = catalog.browse_memories("")?;
        let selected = (!entries.is_empty()).then_some(0);
        Ok(Self {
            catalog,
            entries,
            state: ListState::default().with_selected(selected),
            filter: TextField::default(),
            filtering: false,
            hits: ListHit::default(),
            scroll: 0,
            quit: false,
            failed: false,
        })
    }

    fn refresh(&mut self) {
        let result = self.catalog.browse_memories(&self.filter);
        self.failed = result.is_err();
        self.entries = result.unwrap_or_default();
        self.hits.clear();
        self.select(0);
    }

    fn select(&mut self, index: usize) {
        self.state
            .select((!self.entries.is_empty()).then(|| index.min(self.entries.len() - 1)));
        self.scroll = 0;
    }
}

impl Feature for MemoryTab {
    fn title(&self) -> &'static str {
        "Memory"
    }
    fn activate(&mut self) {
        self.refresh();
    }
    fn tick(&mut self) -> Result<()> {
        Ok(())
    }
    fn has_modal(&self) -> bool {
        self.filtering
    }
    fn take_quit_request(&mut self) -> bool {
        std::mem::take(&mut self.quit)
    }
    fn status(&self) -> Line<'static> {
        Line::default()
    }
    fn click(&mut self, position: Position) -> Result<()> {
        if let Some(index) = self.hits.item_at(position) {
            self.select(index);
        }
        Ok(())
    }
    fn paste(&mut self, text: &str) {
        if self.filtering {
            self.filter.paste_line(text);
            self.refresh();
        }
    }
    fn key(&mut self, key: KeyEvent) -> Result<()> {
        let current = self.state.selected().unwrap_or_default();
        match key.code {
            KeyCode::Esc if self.filtering || !self.filter.is_empty() => {
                self.filtering = false;
                self.filter.clear();
                self.refresh();
            }
            KeyCode::Up => self.select(current.saturating_sub(1)),
            KeyCode::Down => self.select(current + 1),
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(5),
            KeyCode::PageDown => self.scroll = self.scroll.saturating_add(5),
            KeyCode::Enter | KeyCode::Tab | KeyCode::BackTab => self.filtering = false,
            _ if self.filtering => {
                if self.filter.key(key) {
                    self.refresh();
                }
            }
            KeyCode::Char('/') => self.filtering = true,
            KeyCode::Char('j') => self.select(current + 1),
            KeyCode::Char('k') => self.select(current.saturating_sub(1)),
            KeyCode::Char('r') => self.refresh(),
            KeyCode::Esc | KeyCode::Char('q') => self.quit = true,
            _ => {}
        }
        Ok(())
    }
    fn hints(&self) -> (Vec<Hint>, Vec<Hint>) {
        if self.filtering {
            return (
                vec![("⏎", "keep filter"), ("↑↓", "browse"), ("^U", "clear")],
                vec![("esc", "clear & close")],
            );
        }
        let mut hints = vec![
            ("/", "filter"),
            ("↑↓", "browse"),
            ("PgUp/Dn", "scroll"),
            ("r", "refresh"),
        ];
        if !self.filter.is_empty() {
            hints.insert(1, ("esc", "clear"));
        }
        (hints, vec![("q", "quit")])
    }
    fn draw(&mut self, frame: &mut Frame, area: Rect) {
        let theme = theme();
        let beside = area.width >= 80;
        let layout = if beside {
            Layout::horizontal([Constraint::Percentage(45), Constraint::Fill(1)])
        } else {
            Layout::vertical([Constraint::Percentage(50), Constraint::Fill(1)])
        };
        let [left, detail] = layout.areas(area);
        let [head, second, body] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Min(0),
        ])
        .areas(left);
        frame.render_widget(
            Paragraph::new(widgets::heading("Memory", Some(self.entries.len()))),
            head,
        );
        if self.filtering || !self.filter.is_empty() {
            let [sign, text] =
                Layout::horizontal([Constraint::Length(2), Constraint::Min(0)]).areas(second);
            frame.render_widget(Paragraph::new("/").style(theme.key()), sign);
            if !text.is_empty() {
                widgets::input_text(frame, text, &self.filter, "text or scope", self.filtering);
            }
        } else {
            frame.render_widget(
                Paragraph::new("Recently updated").style(theme.muted()),
                second,
            );
        }
        let Some(entry) = self.state.selected().and_then(|i| self.entries.get(i)) else {
            let message = if self.failed {
                "Could not load memories. Press r to retry."
            } else if self.filter.trim().is_empty() {
                "No saved memories."
            } else {
                "Nothing matches the filter."
            };
            frame.render_widget(Paragraph::new(message).style(theme.muted()), body);
            return;
        };
        let items = self
            .entries
            .iter()
            .map(|item| {
                ListItem::new(widgets::truncate(
                    &printable(&item.text),
                    body.width.saturating_sub(2) as usize,
                ))
            })
            .collect();
        self.hits.render(
            frame,
            body,
            &mut self.state,
            List::default()
                .highlight_symbol("▌ ")
                .highlight_style(theme.selected()),
            items,
        );
        let inner = widgets::detail_pane(frame, detail, beside);
        if !inner.is_empty() {
            let lines = vec![
                Line::styled(
                    printable(entry.scope.as_deref().unwrap_or("Global")),
                    theme.heading(),
                ),
                Line::styled(printable(&entry.updated_at), theme.muted()),
                Line::default(),
                Line::raw(printable(&entry.text)),
            ];
            widgets::scroll_lines(frame, detail, inner, lines, &mut self.scroll);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;

    #[test]
    fn filter_searches_past_recent_entries_and_esc_restores_them() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let catalog = Catalog::open_for_tests(&dir.path().join("sensei.db"))?;
        let first = catalog.add_memory("Café shortcuts", Some("Project"), "test", &[1.])?;
        for i in 1..=11 {
            catalog.add_memory(&format!("Entry {i}"), None, "test", &[1.])?;
        }
        let mut tab = MemoryTab::new(catalog)?;
        assert_eq!(tab.entries.len(), 10);
        assert_eq!(tab.entries[0].text, "Entry 11");
        tab.key(KeyCode::Char('/').into())?;
        assert!(tab.has_modal());
        tab.key(KeyCode::Char('p').into())?;
        tab.paste("roject CAFÉ");
        assert_eq!(tab.entries.len(), 1);
        assert_eq!(tab.entries[0].text, "Café shortcuts");
        for (w, h) in [(100, 20), (40, 12)] {
            let mut terminal = Terminal::new(TestBackend::new(w, h))?;
            terminal.draw(|frame| tab.draw(frame, frame.area()))?;
            assert!(format!("{}", terminal.backend()).contains("Café shortcuts"));
        }
        tab.key(KeyCode::Enter.into())?;
        assert!(!tab.has_modal());
        assert_eq!(tab.entries.len(), 1);
        tab.key(KeyCode::Esc.into())?;
        assert_eq!(tab.entries.len(), 10);
        tab.catalog
            .update_memory(first.id, first.revision, "Updated", "test", &[1.])?;
        tab.activate();
        assert_eq!(tab.entries[0].text, "Updated");
        Ok(())
    }
}
