# Sensei desktop companion

## Install

On Linux, the [Linux installer](../README.md#install-on-linux) adds the companion to the application menu.

For manual installs on Windows and Linux, extract both executables from a [release archive](https://github.com/iwonderdesigns/sensei/releases)
newer than v0.12.0. Keep them together and run `.\sensei.exe tray` in PowerShell
or `./sensei companion` on Linux. See [Windows and Linux](#windows-and-linux) for
source builds and tray requirements.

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
task desktop:dev
```

Use `task desktop:build` to build the release app, `task desktop:run` to build and launch it, or `task desktop:install` to build and copy it to `/Applications/Sensei.app`. Quit the running companion before switching builds.

With the updated CLI on your PATH, run `sensei companion` from any directory. On macOS the CLI finds Sensei.app beside the executable, in ~/Applications or in /Applications.

Manage the running companion from the CLI:

```sh
sensei companion start    # launch it unless it is already running (same as sensei companion)
sensei companion stop     # quit it
sensei companion restart  # quit it and launch it again
sensei companion status   # show whether it is running, and its PID
```

After an update the companion restarts itself, once its window is closed and no request or draft is in progress.

The app appears in the menu bar as a bearded teacher in a wide hat. It bundles a matching copy of the CLI. If an older server is running, finish any recordings and restart it with the matching CLI using `sensei server restart`. The companion uses your existing catalog and configured note connections. Run `sensei notes setup` to add a destination.

| Action | Shortcut |
| --- | --- |
| Add Note | ⌘⌥N |
| Add Memory | ⌘⌥M |
| Start or stop microphone and system recording | ⌘⌥R |
| Save | ⌘ Return |
| Hide and keep the draft | Esc |

The window has three tabs: **Recordings**, **Notes** and **Memories**. Each shows a searchable list on the left and the selected item on the right. Use **+** in the Notes or Memories list to write a new one in place of the details. The capture shortcuts open the editor directly and keep the window above other apps until you save, discard or hide it. Saving from a shortcut hides the window; otherwise the new item is selected in its list.

Notes accept Markdown. Leave the title blank to use the first nonempty line. With several notes connections, choose which one to browse above the list; new notes go to the same destination. Memories default to global scope. Enter a project name to narrow the scope. Each editor keeps its own draft in memory until saved, discarded or quit. If a save is unconfirmed, check the destination before retrying.

The menu remains available when a shortcut conflicts. To change shortcuts, launch the executable with environment variables. For example, after quitting the companion, run

```sh
SENSEI_HOTKEY_NOTE=Cmd+Shift+N SENSEI_HOTKEY_MEMORY=Cmd+Shift+M \
SENSEI_HOTKEY_RECORD=Cmd+Shift+R target/debug/Sensei.app/Contents/MacOS/sensei-desktop
```

## Browsing

Choose **Show Companion** from the menu to open the window, or **Hide Companion** to close it. Clicking the menu bar or tray icon while the window is open also brings it to the front. Then open the Recordings tab. Select a recording to read its transcript, its Markdown summary and its details. **Copy** copies the open transcript, summary, note or memory. The recordings list refreshes when a recording finishes. Browsing recordings and memories reads the catalog directly, and browsing notes reads the notes connection, so neither starts the server.

**Rename** and **Delete** sit beside the selected item's title. Renaming a recording to a blank name shows its file name again. Renaming a note changes only its title. Deleting asks first. A deleted recording loses its transcript and summary, its audio file moves to the Trash, and notes made from its summary stay in Notes. Moving the audio to the Trash works only on macOS, so elsewhere a recording whose file still exists is not deleted. You can't delete a recording while it is being transcribed or summarized. A deleted note goes to Notion's trash. A deleted memory is gone for good. Memories can't be renamed because their text is the memory itself.

A recording without a transcript offers **Transcribe** on its Transcript tab. Transcription runs on this computer, with Apple Speech on macOS and Whisper elsewhere. Once a recording has a transcript, its Summary tab offers **Summarize**. That sends the transcript to the agent chosen in the TUI under Settings → Agents → Summarize transcripts, saves the summary, and adds it to the default notes destination, just as the TUI does. **Regenerate**, beside **Copy**, does either again after you confirm. A new transcript removes the old summary, so you can summarize again. A new summary replaces the saved one and is added to Notes as a new note; the earlier note stays in Notes. Both keep running while you browse other recordings or hide the window, and the result appears above the tab when they finish.

## Recording

**Record**, beside the tabs, captures microphone and system audio from any tab. Open the arrow beside it and choose **Record system audio only** for playback alone. While a recording runs, the same place shows its elapsed time and **Stop**, then a saving indicator while it finishes. The window also notices recordings started from the CLI or TUI. If recording is unavailable or the last recording failed or saved a partial file, the Recordings tab says so above the list until you dismiss it.

Use **Record system audio only** for playback without microphone input. **Start Recording** in the menu and the shortcut start both sources and stop either recording. The server owns recordings started from the menu. The elapsed timer appears after capture starts. macOS may request Microphone and Screen & System Audio Recording access. Check the menu for a failed start. The server uses the configured recording directory and idle timeout. Quitting the app leaves the recording running. Reopen it to stop, or use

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
Keep both executables together and launch the companion with `target/debug/sensei companion`.

Use the tray menu or Ctrl+Alt+R to start and stop recording. Windows captures
the default WASAPI playback device. Linux needs PulseAudio or PipeWire-Pulse
with `pactl` and `parec` on PATH. Restart the server and companion after installing
the tools. Linux uses the StatusNotifierItem tray backend and requires X11 for
global shortcuts. See [recording requirements](../README.md#requirements)
and [saved-file transcription](../README.md#transcription).

On Linux the companion starts with the editor closed. Right-click the Sensei
tray icon and choose **Show Companion**, **Add Note** or **Add Memory**. On Sway or Hyprland
with Waybar, add `"tray"` to the existing `modules-right` list in your Waybar
configuration and reload Waybar. The bar and Sensei must run in the same
D-Bus user session. Run `sensei companion` in a terminal to check for a missing
tray host on systems with `busctl`.
