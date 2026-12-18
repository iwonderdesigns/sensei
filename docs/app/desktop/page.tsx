import { Keys, REPO, Shell, Term } from "../components";

export const metadata = { title: "Desktop companion" };

export default function Desktop() {
  return (
    <Shell current="desktop" title="Desktop companion">
      <p>
        Click the Teacher icon in the menu bar or system tray or use a shortcut to capture a note,
        save a memory, or start a recording without opening a terminal.
      </p>
      <figure className="capture">
        <img src="/quick-note.png" width="540" height="312" alt="Quick Note with the Notion destination selected, an optional title and a Markdown editor" />
      </figure>
      <h2 id="linux">Install on Linux</h2>
      <p>
        Follow the <a href="/#install-linux">Linux installation guide</a> to install the bundle.
        Open Sensei from the application menu or launch the tray companion from a terminal.
      </p>
      <Term lines={["sensei companion"]} />
      <p>
        The editor stays closed until you choose Show Companion, Add Note or Add Memory from the tray menu.
        If the icon is missing, check that your desktop supports StatusNotifierItem tray icons.
        On Sway or Hyprland with Waybar, add <code>&quot;tray&quot;</code> to your existing
        <code> modules-right</code> list and reload Waybar. Right-click the icon to open the menu.
        On X11, press <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>R</kbd> to start or stop recording.
        On Wayland, use the tray menu.
      </p>
      <p>
        Recording requires a running PulseAudio or PipeWire-Pulse session and the
        <code> pactl</code> and <code>parec</code> commands. The desktop packages include
        <code> pulseaudio-utils</code> as a dependency. For a user-local installation on
        Ubuntu, Debian or Fedora, install it separately and restart the server and companion.
      </p>
      <h2 id="windows">Install on Windows (experimental)</h2>
      <p>
        Download the <code>windows_amd64</code> <code>.zip</code> from the{" "}
        <a href={`${REPO}/releases/latest`}>latest release</a>. Extract both executables into the same
        folder, then start the tray companion from PowerShell in that folder.
      </p>
      <Term lines={[".\\sensei.exe companion"]} />
      <p>
        Use the tray menu or <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>R</kbd> to start or stop recording.
        Windows captures the default playback device. See{" "}
        <a href="/recording#permissions">recording requirements</a>. To update, quit the companion and
        replace both files from the new archive.
      </p>
      <h2>Install on macOS</h2>
      <p>
        On Apple Silicon Macs, the Homebrew cask
        installs the companion and links its bundled CLI. Launch the menu bar app when you need it.
      </p>
      <Term lines={["brew install --cask iwonderdesigns/tap/sensei", "sensei companion"]} />
      <p>
        Using a standalone CLI newer than v0.12.0? Add the app to <code>~/Applications</code> without
        replacing the CLI. Repeat the install command to update the app.
      </p>
      <Term lines={["sensei companion install", "sensei companion"]} />
      <h2>Build from source on macOS</h2>
      <p>
        On macOS 15 or later, install
        Rust 1.92 or later and Xcode Command Line Tools, then run these commands
        from the root of the <a href={REPO}>Sensei repository</a>.
      </p>
      <Term lines={["./scripts/build-desktop.sh", "./target/debug/sensei companion"]} />
      <p>
        With <a href="https://taskfile.dev/">Task</a> installed, use <code>task desktop:dev</code> to
        build and launch in one step. For a release build, use <code>task desktop:run</code> or
        install it in Applications with <code>task desktop:install</code>.
        Quit the companion before switching builds.
      </p>
      <h2 id="manage">Start, stop and restart</h2>
      <p>
        Manage the running companion from the CLI on any platform. <code>sensei companion</code> on its
        own is the same as <code>start</code>. After an update, the companion restarts itself once its
        window is closed and nothing is in progress.
      </p>
      <Term lines={[
        "sensei companion start",
        "sensei companion stop",
        "sensei companion restart",
        "sensei companion status",
      ]} />
      <h2>macOS keyboard shortcuts</h2>
      <Keys rows={[
        ["⌘⌥N", "Open Add Note"],
        ["⌘⌥M", "Open Add Memory"],
        ["⌘⌥R", "Start microphone and system audio capture or stop the current recording"],
        ["⌘ Return", "Save the current draft"],
        ["Esc", "Hide the editor and keep the draft until you quit"],
      ]} />
      <p>
        <a href="/notes">Connect Notion</a> before saving a note. Leave the title blank
        to use the first line. In Add Memory, enter a project to limit the scope or
        leave it blank for a <a href="/memory">global memory</a>.
      </p>
      <h2>Record system audio</h2>
      <p>
        Open the arrow beside <strong>Record</strong> at the top of the window and choose{" "}
        <strong>Record system audio only</strong> to capture playback without a microphone.
        Check <a href="/recording">recording permissions</a> if capture fails.
        Quitting the companion leaves the recording running. Reopen the app or
        use the CLI to check its status and stop it.
      </p>
      <Term lines={["sensei server recording", "sensei server recording --stop"]} />
    </Shell>
  );
}
