---
name: desktop-screenshots
description: >-
  Regenerate, update, and verify the desktop companion (egui/eframe) documentation
  screenshots using the `sensei-desktop-screenshots` fixture binary. Use when the
  companion UI (`desktop/src/`) or desktop docs (`docs/app/desktop/page.tsx`) change
  and screenshots need to be refreshed or extended.
---

# Desktop Companion Documentation Screenshots

Sensei renders desktop companion screenshots from the real `egui`/`eframe` draw
path (`App::draw_window`) using fixture data only. The generator does not take
the companion instance lock, register a tray icon or global hotkeys, invoke the
CLI, or read the user's catalog, Keychain, or Notion workspace.

## Regenerate screenshots

Run from the repository root:

```sh
cargo run --manifest-path desktop/Cargo.toml --bin sensei-desktop-screenshots --features screenshots -- docs/public/desktop
```

This opens a temporary borderless window at `860×560` in dark mode, captures
each fixture scene via `ViewportCommand::Screenshot`, writes PNGs, and exits:

- `docs/public/desktop/recordings.png` — Recordings tab with status badges, `Record` split button, underline tabs, and Markdown summary
- `docs/public/desktop/notes.png` — Notes tab with connection picker and rendered Markdown note
- `docs/public/desktop/new-note.png` — New note editor in place with destination picker, title, Markdown body, `Discard`, and `Save`
- `docs/public/desktop/memories.png` — Memories tab with global and project-scoped memories
- `docs/public/desktop/secrets.png` — Secrets tab with connection picker and a copy button for each field

The fixtures use a fixed synthetic Omarchy palette and bundled fonts, independent
of the active desktop theme and system font.

## Adding or editing scenes

1. Edit fixture scenes in `desktop/src/shots.rs` (entry point: `desktop/src/bin/sensei-desktop-screenshots.rs`).
2. Keep every scene purely in-memory:
   - Leave `tray: None`, `pending: false`, `poll: None`, and set `list.requested = true` on every tab so `draw_window` never spawns CLI calls.
   - Keep fixture names, dates, notes, and memories consistent with the TUI fixtures in `src/tui/shots.rs` and `src/tui/notes/fixtures.rs`.
   - Keep `Visuals::dark()` and symmetric `(16, 12)` top-row insets so captures are deterministic and avoid an empty macOS traffic-light gap.
   - Let each scene settle for a few frames (`settle >= 4`) before requesting `ViewportCommand::Screenshot` so fonts and CommonMark layout finish rendering.
3. If you add or rename a screenshot, update its `<Shot>` in `docs/app/desktop/page.tsx`.

## Verification

1. Visually inspect every generated PNG in `docs/public/desktop/` to confirm icons, alignment, focus rings, and Markdown rendering look clean.
2. Verify desktop formatting, Clippy, tests, and default (non-screenshot) build:

   ```sh
   cargo fmt --manifest-path desktop/Cargo.toml -- --check
   cargo clippy --locked --manifest-path desktop/Cargo.toml --lib --bins --features screenshots -- -D warnings
   cargo test --locked --manifest-path desktop/Cargo.toml
   cargo build --locked --manifest-path desktop/Cargo.toml
   ```

3. Rebuild the docs site to confirm `/desktop` compiles cleanly:

   ```sh
   cd docs && bun run build
   ```
