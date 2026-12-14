# Sensei desktop companion

## Install

On Linux, the [Linux installer](../README.md#install-on-linux) adds the companion to the application menu.

For manual installs on Windows and Linux, extract both executables from a [release archive](https://github.com/kshehadeh/sensei/releases)
newer than v0.12.0. Keep them together and run `.\sensei.exe tray` in PowerShell
or `./sensei tray` on Linux. See [Windows and Linux](#windows-and-linux) for
source builds and tray requirements.

### macOS

On Apple Silicon with macOS 15 or later, the Homebrew cask installs both the app and the CLI. Use
`brew install --cask kshehadeh/tap/sensei`, then `sensei tray`.

With a standalone CLI newer than v0.12.0, run `sensei gui install` to install
or update the signed app in `~/Applications`. Run `sensei gui` to open it.
You can also unzip the Apple Silicon app download from GitHub Releases in Finder.
Quit the existing app before switching versions.

## Build from source on macOS

Build with Rust 1.92 or later on macOS 15 or later. The desktop package has its own lockfile and toolchain minimum so the terminal package keeps its existing Rust baseline. Run from the repository root.

```sh
task desktop:dev
```

Use `task desktop:build` to build the release app, `task desktop:run` to build and launch it, or `task desktop:install` to build and copy it to `/Applications/Sensei.app`. Quit the running companion before switching builds.

With the updated CLI on your PATH, run `sensei tray` or `sensei gui` from any directory. On macOS the CLI finds Sensei.app beside the executable, in ~/Applications or in /Applications.

The app appears in the menu bar as a bearded teacher in a wide hat. It bundles a matching copy of the CLI. If an older server is running, finish any recordings and restart it with the matching CLI using `sensei server restart`. The companion uses your existing catalog and configured note connections. Run `sensei notes setup` to add a destination.

| Action | Shortcut |
| --- | --- |
| Quick Note | ⌘⌥N |
| Add Memory | ⌘⌥M |
| Start or stop microphone and system recording | ⌘⌥R |
| Save | ⌘ Return |
| Hide and keep the draft | Esc |

Notes accept Markdown. Leave the title blank to use the first nonempty line. Memories default to global scope. Enter a project name to narrow the scope. Each editor keeps its own draft in memory until saved, discarded or quit. If a save is unconfirmed, check the destination before retrying.

The menu remains available when a shortcut conflicts. To change shortcuts, launch the executable with environment variables. For example, after quitting the companion, run

```sh
SENSEI_HOTKEY_NOTE=Cmd+Shift+N SENSEI_HOTKEY_MEMORY=Cmd+Shift+M \
SENSEI_HOTKEY_RECORD=Cmd+Shift+R target/debug/Sensei.app/Contents/MacOS/sensei-desktop
```

## Recording

Choose **Record System Audio Only** for playback without microphone input. The shortcut starts both sources and stops either recording. The server owns recordings started from the menu. The elapsed timer appears after capture starts. macOS may request Microphone and Screen & System Audio Recording access. Check the menu for a failed start. The server uses the configured recording directory and idle timeout. Quitting the app leaves the recording running. Reopen it to stop, or use

```sh
target/debug/sensei server recording
target/debug/sensei server recording --stop
```

The CLI and TUI still manage their own foreground recordings. A per-catalog lock prevents overlapping captures across the three clients. Stop foreground recordings in the client that started them.

## Development

The companion sends JSON through standard input to the bundled CLI, which uses Sensei's existing private local HTTP transport. Capture text stays out of process arguments. Only a fixed set of operations is accepted. Status checks do not start the server. Writes are never automatically retried.

```sh
cargo test --locked
cargo test --locked --manifest-path desktop/Cargo.toml
```

The build script signs locally with an ad hoc signature by default. Set `SENSEI_SIGN_IDENTITY` for a stable signing identity and `PROFILE=release` for optimized builds. The script does not notarize or install the app. To start at login, add the built app in System Settings → General → Login Items.

### Windows and Linux

These builds are experimental. From the repository root, build matching binaries with
`cargo build --locked --bin sensei` and
`cargo build --locked --manifest-path desktop/Cargo.toml --target-dir target`.
Keep both executables together and launch the companion with `target/debug/sensei tray`.

Use the tray menu or Ctrl+Alt+R to start and stop recording. Windows captures
the default WASAPI playback device. Linux needs PulseAudio or PipeWire-Pulse
with `pactl` and `parec` on PATH. Restart the server and companion after installing
the tools. Linux uses the StatusNotifierItem tray backend and requires X11 for
global shortcuts. See [recording requirements](../README.md#requirements)
and [saved-file transcription](../README.md#transcription).

On Linux the companion starts with the editor closed. Right-click the Sensei
tray icon and choose **Quick Note** or **Add Memory**. On Sway or Hyprland
with Waybar, add `"tray"` to the existing `modules-right` list in your Waybar
configuration and reload Waybar. The bar and Sensei must run in the same
D-Bus user session. Run `sensei tray` in a terminal to check for a missing
tray host on systems with `busctl`.
