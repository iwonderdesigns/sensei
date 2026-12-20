---
name: tui-screenshots
description: >-
  Regenerate, update, and verify the terminal workspace (Ratatui TUI) documentation
  screenshots using the `sensei-screenshots` fixture binary. Use when TUI layouts,
  widgets, tabs, dialogs, or docs pages under `docs/app/{recording,secrets,notes,memory}/`
  change and screenshots need to be refreshed or extended.
---

# TUI Documentation Screenshots

Sensei renders terminal workspace screenshots from the real Ratatui draw path
using fixture data only. The generator never reads the user's catalog, Keychain,
1Password vault, or Notion workspace.

## Regenerate screenshots

Run from the repository root:

```sh
cargo run --bin sensei-screenshots --features screenshots -- docs/public
```

On Linux, set `SENSEI_SCREENSHOT_FONT` to an installed monospace TTF, for example
`SENSEI_SCREENSHOT_FONT=/usr/share/fonts/TTF/JetBrainsMonoNerdFont-Regular.ttf`.
The fixtures use a fixed synthetic Omarchy palette so the active desktop theme
does not change documentation images.

This writes PNGs to:

- `docs/public/recording/{library,sources,transcript,capture,summary}.png`
- `docs/public/secrets/{list,filter,pull,add,rename}.png`
- `docs/public/notes/{list,read,edit}.png`
- `docs/public/memory/list.png`

## Adding or editing scenes

1. Keep fixtures isolated and deterministic:
   - Entry point: `src/bin/sensei-screenshots.rs`
   - Orchestrator, Recording, and Memory scenes: `src/tui/shots.rs`
   - Secrets scenes: `screenshot_scenes()` in `src/tui/secrets/mod.rs`
   - Notes scenes: `src/tui/notes/fixtures.rs`
   - Tab constructors for shots: `RecordingTab::for_shots` (`src/tui/recording.rs`) and `memory::for_shots` (`src/tui/memory.rs`)
2. Always open temporary catalogs with `Catalog::open_for_tests(...)` and keep all secrets, notes, and recording fixtures synthetic.
3. If you add a new screenshot, embed it with `<Shot>` in the matching page under `docs/app/` and verify its `alt` text and `caption`.

## Verification

1. Visually inspect every changed PNG under `docs/public/{recording,secrets,notes,memory}/` to confirm layout, alignment, colors, and text wrapping look right.
2. Verify Rust formatting, tests, and compilation with and without the `screenshots` feature:

   ```sh
   cargo fmt --check
   cargo clippy --locked --all-targets --features screenshots -- -D warnings
   cargo test --locked
   ```

3. Rebuild the docs site to confirm all image paths and pages compile cleanly:

   ```sh
   cd docs && bun run build
   ```
