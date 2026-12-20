# Sensei platform strategy: macOS and Omarchy

Approved 2026-12-20. Milestone 1 is the initial implementation scope.

**On approval, I’ll save this roadmap in `plans/omarchy-platform.md` and implement milestone 1 locally.** Milestones 2–5 are planned follow-up work. No publishing, tagging, or changes to your desktop configuration.

## Goals and support policy

Make macOS and Omarchy the two first-class desktop experiences. Keep one Rust core, one encrypted catalog, and one recording coordinator. On Omarchy, capturing a note, saving a memory, and controlling recording should work from any workspace without opening the tray.

| Platform | Commitment |
|---|---|
| macOS, Apple Silicon | Preserve the menu bar, shortcuts, signed app, Homebrew and native capture. |
| Omarchy | Primary Linux desktop. Test the Hyprland overlay, shell widget, shortcuts, theme changes and Arch installation. |
| Other Linux desktops | Best effort. Keep the layer-shell and normal-window fallbacks, without requiring Omarchy. |
| Headless Linux | Keep the CLI, TUI and server independent of the desktop. |
| Windows | Retire immediately. No final build. Keep existing downloads intact. |

Linux distribution will use an Arch package recipe and portable x86-64 and ARM64 tarballs. Retire DEB and RPM packages. No full Qt rewrite, direct PipeWire rewrite, catalog migration or new credential storage.

## Architecture

```mermaid
flowchart LR
    Keys[Hyprland keys] --> CLI[Sensei CLI]
    Bar[Omarchy widget] --> CLI
    CLI -->|local actions| UI[egui companion]
    Tray[Tray or menu bar] --> UI
    UI -->|server desktop| CLI
    CLI -->|Unix socket| Server[Local server]
    Server --> Audio[Audio capture]
    Server --> DB[Encrypted catalog]
    Theme[Omarchy theme] --> UI
    Theme --> TUI[Terminal UI]
```

Keep the existing egui editors and browser. The new QML widget is a thin control surface, not another client for the database. UI actions target the companion; authoritative recording state stays in the server.

## 1. Retire Windows now

- Remove Windows capture, named pipes, platform dependencies, process handling, updater branches, credential and clipboard integrations, and desktop launch special cases. Simplify Unix paths where both remaining targets behave identically. Preserve handling of imported Windows-style paths and required transitive dependencies.
- Remove Windows from CI, release artifact discovery and rebuilds, GoReleaser, candidate scripts and development tasks. Preserve macOS signing, both Linux architectures and existing Linux packaging until milestone 2.
- Update the README, companion guide and docs site. State that older Windows builds receive no further updates and may fail to find a newer download. Do not modify old releases or user data.

**Exit check:** Validate both Rust packages on Linux, run relevant tests, formatting and lint checks, check release configuration and scripts, and verify that release jobs no longer expect a Windows artifact. Check affected documentation. Identify macOS-only checks that need a native runner before release.

## 2. Transition Linux distribution

- Make the installer use verified tarballs on every Linux distribution. Preserve CLI-only installation, desktop launcher integration and matching executable versions. Add a `PKGBUILD` using the same release assets and checksums. Leave AUR publication separate.
- Remove DEB/RPM generation, the dependency-pinning script and its CI/release callers together. Document migration from existing packages, including avoiding duplicate executables and preserving catalog, recordings and key access. Never silently remove installed packages or overwrite package-managed files.

**Exit check:** Exercise clean install, upgrade, uninstall and package migration in isolated environments. Verify both tarball architectures, checksums, desktop launch and headless use. Build and inspect the Arch package.

## 3. Make quick capture work without the tray

- Add `sensei companion toggle`, `note`, `memory` and `record`. Route actions through a private, per-catalog Unix socket into the existing companion event channel. Start one instance on demand, wait for readiness and acknowledge actions without replaying ambiguous requests. Preserve existing lifecycle commands.
- Support operating without a tray host. Keep the tray optional and supply opt-in Hyprland binding examples. Reconcile server state before toggling recording and use the observed session ID to stop it.

**Exit check:** On Omarchy, test cold and warm starts, simultaneous invocations, multiple monitors, missing tray, focus return, draft retention, save failures and repeated recording commands. Confirm a companion restart does not interrupt server-owned capture.

## 4. Follow Omarchy’s appearance

- Read the active `colors.toml` and relevant `shell.toml` roles from `~/.local/state/omarchy/current/theme/`. Replace fixed Linux colors with semantic styles, follow the configured font and border treatment, and reload on theme replacement without losing drafts or selection.
- Preserve terminal font ownership, `NO_COLOR`, `TERM=dumb`, existing macOS styling and sensible defaults when theme files are absent or invalid.

**Exit check:** Switch between light and dark themes while editing. Verify contrast, focus, selection, errors and recording indicators. Exercise malformed and missing themes and refresh affected desktop and TUI screenshots.

## 5. Add the native Omarchy widget

- Ship an opt-in Quickshell bar widget and popup with recording state, elapsed time, start/stop, Add Note, Add Memory and Open Sensei. Use Omarchy’s own UI components. Keep note contents, secrets and file paths out of the shell.
- Expose a minimal read-only recording status interface backed by the existing server. Use state-change notifications rather than repeated idle process launches. Show unknown state on disconnect and disable unsafe controls until reconciled. Update elapsed time locally only during capture.
- Document installation, removal, shortcut setup and fallback behavior. Keep the widget optional and avoid modifying packaged Omarchy files.

**Exit check:** Validate and render the plugin, then test it in a real Omarchy session. Verify recording changes from other clients, shell reload, server loss, unavailable audio, idle behavior and removal without disrupting the companion.

## Rollout

Keep milestones independently reviewable. Before release, require macOS and Omarchy smoke tests plus a non-Omarchy Linux fallback check. If an integration fails, users can disable the widget or use the existing normal-window fallback without changing their catalog or recordings.
