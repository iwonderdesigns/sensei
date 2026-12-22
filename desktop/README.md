# Sensei desktop companion

## Install

On Linux, the [Linux installer](../README.md#install-on-linux) adds the companion to the application menu.

For manual installs on Linux, extract both executables from a [release archive](https://github.com/iwonderdesigns/sensei/releases)
newer than v0.12.0. Keep them together and run `./sensei companion`. See [Linux](#linux) for
source builds and optional tray integration.

macOS and Omarchy are the first-class desktop targets; other Linux desktops are
best effort. The companion and TUI follow Omarchy's active theme. Quick capture
is available through CLI commands, the optional [Omarchy bar widget](#omarchy-bar-widget),
and opt-in bindings below.
Windows support is discontinued with no
final build. Existing downloads remain available but receive no further updates;
older Windows updaters may fail to find a newer download.

### macOS

On Apple Silicon with macOS 15 or later, the Homebrew cask installs both the app and the CLI. Use
`brew install --cask iwonderdesigns/tap/sensei`, then `sensei companion`.

With a standalone CLI newer than v0.12.0, run `sensei companion install` to install
or update the signed app in `~/Applications`. Run `sensei companion` to open it.
You can also unzip the Apple Silicon app download from GitHub Releases in Finder.
Quit the existing app before switching versions.

## Build from source on macOS

Build with Rust 1.92 or later on macOS 15 or later. The desktop package has its own lockfile and toolchain minimum so the terminal package keeps its existing Rust baseline. Run from the repository root.

```sh
task desktop:dev:mac
```

Use `task desktop:build` to build the release app, `task desktop:run` to build and launch it, or `task desktop:install` to build and copy it to `/Applications/Sensei.app`. Quit the running companion before switching builds.

With the updated CLI on your PATH, run `sensei companion` from any directory. On macOS the CLI finds Sensei.app beside the executable, in ~/Applications or in /Applications.

Manage the running companion from the CLI:

```sh
sensei companion start    # launch it unless it is already running (same as sensei companion)
sensei companion stop     # quit it
sensei companion restart  # quit it and launch it again
sensei companion status   # show whether it is running, and its PID
sensei companion show     # show and raise the window; start on demand
sensei companion toggle   # show or hide the window; start on demand
sensei companion note     # open the quick note editor; keep its draft
sensei companion memory   # open the quick memory editor; keep its draft
sensei companion record   # reconcile server state, then start or stop recording
```

The action commands use a private Unix socket scoped to the catalog,
including `SENSEI_CATALOG`. Concurrent cold invocations share one startup.
Success means the event loop accepted the action, not that a note was saved or
audio capture succeeded. Check the recording status for the result. A recording
command already in progress returns a busy error instead of queuing another toggle.
Actions with an unconfirmed acknowledgement are never automatically replayed;
check Sensei before invoking them again. An older running companion needs an
explicit `sensei companion restart` before it accepts these commands.

After an update the companion restarts itself, once its window is closed, no request is running and no draft holds text. Recordings run in the server, so a restart never interrupts one.

When enabled, the app appears in the menu bar or system tray as a bearded teacher in a wide hat. On macOS it bundles a matching copy of the CLI. If an older server is running, finish any recordings and restart it with the matching CLI using `sensei server restart`. The companion uses your existing catalog and configured note connections. Run `sensei notes setup` to add a destination.

The tray menu offers **Show Companion** / **Hide Companion**, **Bring to Front** (enabled while the window is open), **Start Recording** / **Stop Recording**, **Add Memory**, **Add Note**, **Quit Sensei Companion**, and the companion and server versions at the bottom. Clicking the icon opens the menu; use **Bring to Front** to raise an open window above other apps. Registered global shortcuts appear right-aligned in the menu as native accelerators.

| Action | macOS | Linux (X11) |
| --- | --- | --- |
| Add Note | ⌘⌥N | Ctrl+Alt+N |
| Add Memory | ⌘⌥M | Ctrl+Alt+M |
| Start or stop microphone and system recording | ⌘⌥R | Ctrl+Alt+R |
| Save | ⌘ Enter | Ctrl+Enter |
| Hide and keep the draft | Esc | Esc |

The window has three tabs: **Recordings**, **Notes** and **Memories**. On macOS, the close, minimize and zoom buttons sit at the left of the top row beside the tabs; drag empty space in that row to move the window, or double-click to zoom it. Each tab shows a searchable list on the left (with a refresh button and word filter) and the selected item on the right. Empty lists, selections, transcripts and summaries show a prompt with the action that fills them. Use **+** in the Notes or Memories list to write a new one in place of the details. The capture shortcuts and **Add Note** / **Add Memory** menu items open the editor directly and keep the window above other apps until you save, discard or hide it. Saving from a shortcut hides the window; otherwise the new item is selected in its list.

Notes accept Markdown. Leave the title blank to use the first nonempty line. With several notes connections, choose which one to browse above the list; new notes go to the same destination. Memories default to global scope and show a live byte counter up to 1,000 bytes. Enter a project name to narrow the scope. Each editor keeps its own draft in memory until saved, discarded or quit. If a save is unconfirmed, check the destination before retrying.

The menu remains available when a shortcut conflicts. To change shortcuts, launch the executable with environment variables. For example, after quitting the companion, run

```sh
SENSEI_HOTKEY_NOTE=Cmd+Shift+N SENSEI_HOTKEY_MEMORY=Cmd+Shift+M \
SENSEI_HOTKEY_RECORD=Cmd+Shift+R target/debug/Sensei.app/Contents/MacOS/sensei-desktop
```

## Browsing

Choose **Show Companion** from the menu to open the window, **Bring to Front** to raise an open window, or **Hide Companion** to close it. In **Recordings**, each row shows its duration, date and status icons (transcribed, summarized, partial file, missing audio file, or a spinner while working). Select a recording to read its **Transcript**, Markdown **Summary** and **Details** underline tabs. The **Copy** icon button copies the open transcript, summary, note or memory. The recordings list refreshes when a recording finishes. Browsing recordings and memories reads the catalog directly, and browsing notes reads the notes connection, so neither starts the server.

Icon buttons beside the selected item's title offer **Rename** (for recordings and notes) and **Delete** (for recordings, notes and memories). You can also right-click any row in a list and choose **Delete…** from its context menu, which selects the item and asks for the same confirmation. Renaming a recording to a blank name shows its file name again. Renaming a note changes only its title. Deleting asks first. A deleted recording loses its transcript and summary, its audio file moves to the Trash, and notes made from its summary stay in Notes. Moving the audio to the Trash works only on macOS, so elsewhere a recording whose file still exists is not deleted. You can't delete a recording while it is being transcribed or summarized, or while another change is running. A deleted note goes to Notion's trash. A deleted memory is gone for good. Memories can't be renamed because their text is the memory itself.

A recording without a transcript offers **Transcribe** on its Transcript tab. Transcription runs on this computer, with Apple Speech on macOS and Whisper elsewhere. Once a recording has a transcript, its Summary tab offers **Summarize**. That sends the transcript to the agent chosen in the TUI under Settings → Agents → Summarize transcripts, saves the summary, and adds it to the default notes destination, just as the TUI does. The regenerate icon button beside **Copy** does either again after you confirm **Replace**. A new transcript removes the old summary, so you can summarize again. A new summary replaces the saved one and is added to Notes as a new note; the earlier note stays in Notes. Both keep running while you browse other recordings or hide the window, and the result appears above the tab when they finish.

## Recording

**Record**, beside the tabs at the right of the top row, captures microphone and system audio from any tab. Open the arrow beside it and choose **Record system audio only** for playback alone. While a recording runs, the same place shows **Cancel** while starting, then its elapsed time and **Stop**, then a saving indicator while it finishes. The window also notices recordings started from the CLI or TUI. If recording is unavailable or the last recording failed or saved a partial file, the Recordings tab shows a dismissible warning above the list.

**Start Recording** in the menu and the shortcut start both sources and stop either recording. The server owns recordings started from the companion. The elapsed timer appears in the window and tray after capture starts. macOS may request Microphone and Screen & System Audio Recording access. Check the menu or the Recordings tab for a failed start. The server uses the configured recording directory and idle timeout. Quitting the app leaves the recording running. Reopen it to stop, or use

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

### Linux

Use the [portable tarball installer](../README.md#install-on-linux) on any
supported glibc distribution, or the [Arch recipe](../packaging/arch/README.md)
on Arch/Omarchy. The tarball installer is always user-local; `--user` remains
a compatibility alias. New releases no longer include DEB or RPM packages.
Existing package users must [migrate explicitly](../README.md#linux-package-migration).
Both installation methods keep the CLI and companion versions together.

On Omarchy, the companion and TUI read `colors.toml` and `shell.toml` from
`~/.local/state/omarchy/current/theme/`. They reload changes automatically,
including replacement of the theme directory. The companion follows the shell's
base font size, system monospace font family, control borders, focus and selection colors.
Font family changes follow Omarchy's fontconfig settings when `fc-match` is available,
with bundled fonts as a fallback. Theme changes keep
drafts and selection intact. The TUI leaves font choice to your terminal and
respects `NO_COLOR` and `TERM=dumb`, with 16-color and 256-color fallbacks.
Missing or malformed palettes use the existing default styling; missing or
malformed shell settings use palette-based defaults. macOS styling is unchanged.

From the repository root, build matching binaries with
`cargo build --locked --bin sensei` and
`cargo build --locked --manifest-path desktop/Cargo.toml --target-dir target`.
Keep both executables together and launch the companion with `target/debug/sensei companion`.
With [Task](https://taskfile.dev/) installed, `task desktop:dev:linux`
runs these builds and launches the companion in one step.

Use the CLI actions, optional tray menu, or X11 global shortcuts (`Ctrl+Alt+N`, `Ctrl+Alt+M`, `Ctrl+Alt+R`) to add notes and memories or start and stop recording. Linux needs PulseAudio or PipeWire-Pulse
with `pactl` and `parec` on PATH (`libpulse` on Arch, `pulseaudio-utils` on
Debian/Ubuntu/Fedora). The Arch package declares these runtime dependencies;
tarball users install them separately. Restart the server and companion after installing
the tools. Linux uses the StatusNotifierItem tray backend and requires X11 for
global shortcuts. See [recording requirements](../README.md#requirements)
and [saved-file transcription](../README.md#transcription).

On Linux the companion starts with its window closed. Use `sensei companion toggle`,
`note` or `memory` to open it without a tray. When `busctl` detects a registered
StatusNotifierItem host in the same D-Bus user session, the companion also adds a
tray icon. Without a host (or if detection fails), it runs without an icon.
To disable the tray explicitly, quit it and start with
`SENSEI_COMPANION_TRAY=0 sensei companion`. Native X11 shortcuts are registered
with the tray; without it, use desktop bindings to the CLI actions.

#### Omarchy bar widget

The optional QML widget runs inside Omarchy's shell. Its Sensei teacher mark is painted
with the bar's foreground and urgent recording color, so it follows theme changes without
a separate icon or color configuration. Left click opens a compact panel:

- Recording state and elapsed time, with Start/Stop Recording.
- Add Note and Add Memory, which open the existing companion editors.
- Recent recordings and note titles, plus a memory count and last-updated time.
- Open Sensei, which shows and raises the full companion instead of toggling it.

The full companion remains the place for search, editing, transcripts, summaries and
settings. The widget receives only bounded metadata: note bodies, memory text, catalog
credentials and recording paths stay out of the shell. Recent items load when the panel
opens or refreshes. One long-lived status process avoids repeatedly launching the CLI
while idle. Closing the shell or removing the widget does not stop a recording.

On Omarchy, the full tarball installer installs or updates the widget automatically and
adds it to the right-hand bar section on its first installation. The Arch package does
the same for the current user when the companion first starts, since `pacman` must not
write into home directories. `sensei update` and subsequent companion starts keep the
widget files in sync. A `--cli-only` install skips the widget.

Installation stages the new files, then swaps the whole plugin directory, so stale files
from older versions are removed and a failed swap restores the old copy. An existing bar placement is left alone, and a git-managed plugin
with the same id is not overwritten. To install or repair it explicitly:

```sh
sensei omarchy install-plugin --enable
```

For development from a source checkout, `task omarchy:plugin:install` or
`sh scripts/install-omarchy-plugin.sh` still copy the working-tree files into the same
user plugin directory.

The widget lives in `~/.config/omarchy/plugins/iwonderdesigns.sensei`; Sensei never edits
`/usr/share/omarchy`. Ensure `sensei` is on
the graphical session's PATH, as for the optional Hyprland bindings. If the status
process cannot start, the widget shows unknown recording status and disables unsafe
controls.

To take it off the bar, delete the `iwonderdesigns.sensei` object from the relevant
section of `bar.layout` in `~/.config/omarchy/shell.json`. The bar hot-reloads, and later
updates do not add the entry back. Keep the plugin directory: if it is missing, the next
companion start treats it as a first installation and restores both the files and the bar
entry.

If you are uninstalling Sensei, remove the directory too, after the companion has quit:

```sh
rm -rf "$HOME/.config/omarchy/plugins/iwonderdesigns.sensei"
```

Removing the widget does not change the companion, catalog, recordings or server.

#### Opt-in Hyprland bindings

Ensure `sensei` is on your graphical session's PATH. Check existing bindings
before choosing keys (`omarchy menu keybindings --print` on current Omarchy).
Copy the [Lua example](../packaging/linux/hyprland-bindings.lua) into your
user `~/.config/hypr/bindings.lua` on Lua-based Omarchy:

```lua
o.bind("SUPER + CTRL + ALT + S", "Sensei", "sensei companion toggle")
o.bind("SUPER + CTRL + ALT + N", "Sensei note", "sensei companion note")
o.bind("SUPER + CTRL + ALT + M", "Sensei memory", "sensei companion memory")
o.bind("SUPER + CTRL + ALT + R", "Sensei recording", "sensei companion record")
```

If a key is occupied, choose another or use `o.rebind` deliberately. For older
Hyprland `.conf` configurations, use the
[`.conf` example](../packaging/linux/hyprland-bindings.conf) in your user bindings
file instead. Do not use both examples. Run `hyprctl reload` and
`hyprctl configerrors` after applying bindings. Remove those lines to undo them.
Nothing installs these bindings or changes your desktop configuration automatically.

On Wayland desktops with layer-shell support (including Hyprland and Sway), the
companion opens as a centered overlay above applications, not as a tiled window
or a taskbar entry. It takes keyboard focus while shown. Press **Esc**, click the
**×** button at the top right, or choose **Hide Companion** to dismiss it. Drafts
and background work stay in memory, and the tray remains available. Quick captures
also dismiss the overlay after saving or discarding.

On X11 and desktops without layer-shell (including GNOME), the companion uses a
normal window. To explicitly use that fallback on a supported desktop, quit the
companion and launch `SENSEI_COMPANION_WINDOW=1 sensei companion`.
