import { Keys, Prompt, REPO, Shell, Shot, Term } from "../components";

export const metadata = { title: "Desktop companion" };

export default function Desktop() {
  return (
    <Shell current="desktop" title="Desktop companion">
      <p>
        The desktop companion runs with an optional menu bar or system tray icon so you can browse recordings,
        notes, and memories, transcribe and summarize audio, capture quick notes and memories, and
        control recordings without opening a terminal.
      </p>
      <p>
        On Omarchy, the companion and terminal workspace follow the active theme automatically.
        The companion uses the system monospace font, shell&apos;s font size and control borders. Theme changes preserve
        drafts and selection. Missing or invalid theme files fall back to default styling;
        macOS keeps its existing appearance.
      </p>
      <Shot
        src="/desktop/recordings.png"
        alt="The desktop companion showing the Recordings tab with Weekly standup selected and its Markdown summary open on the right"
        caption="Browse recordings with status icons, read transcripts and Markdown summaries, and start recording from the top row."
      />

      <h2 id="browse">Browse, transcribe and manage</h2>
      <p>
        The window has three tabs across the top: <strong>Recordings</strong>, <strong>Notes</strong>,
        and <strong>Memories</strong>. On macOS, the close, minimize, and zoom buttons sit at the left
        of the top row beside the tabs; drag empty space in that row to move the window, or
        double-click to zoom it. Each tab shows a resizable, searchable list on the left (with a
        refresh button and word filter) and the selected item on the right.
      </p>
      <ul>
        <li>
          <strong>Recordings:</strong> Each row shows its duration, date, and status icons
          (transcribed, summarized, partial file, missing audio file, or a spinner while working).
          Select a recording to read its <strong>Transcript</strong>, Markdown{" "}
          <strong>Summary</strong>, and <strong>Details</strong> underline tabs. Use the icon buttons
          at the right of the tab row to copy or regenerate (after confirming <strong>Replace</strong>).
          Empty tabs offer <strong>Transcribe</strong> (Apple Speech on macOS, Whisper on
          Linux) and <strong>Summarize</strong> (using the agent configured in the terminal workspace
          under <strong>Settings → Agents → Summarize transcripts</strong>, saving locally and adding
          a note to your default Notes connection). Both continue running while you browse other
          recordings or hide the window.
        </li>
        <li>
          <strong>Notes:</strong> Browse and read Markdown notes from <a href="/notes">Notion</a>.
          When several connections are configured, switch between them above the list. Click{" "}
          <strong>+</strong> to write a new note in place; leave the title blank to use the first
          nonempty line.
        </li>
        <li>
          <strong>Memories:</strong> Browse saved <a href="/memory">agent memories</a> newest-first by
          scope and update time. Click <strong>+</strong> to add a memory (global by default, or enter
          a project name to limit scope; a live counter tracks the 1,000-byte limit).
        </li>
      </ul>
      <p>
        Browsing recordings and memories reads your encrypted catalog directly, and browsing notes
        reads Notion directly, so neither starts the background server.
      </p>
      <Shot
        src="/desktop/notes.png"
        alt="The Notes tab in the desktop companion listing four notes from the work connection with Week review open on the right"
        caption="Read Markdown notes from Notion and switch between configured connections above the list."
      />
      <Shot
        src="/desktop/new-note.png"
        alt="The New note editor in the desktop companion with a connection picker, title field, Markdown body, Discard and Save controls"
        caption="Click + or press a capture shortcut to open the note or memory editor in place."
      />
      <Shot
        src="/desktop/memories.png"
        alt="The Memories tab in the desktop companion listing five saved memories with a global preference selected on the right"
        caption="Browse saved agent memories by scope and update time, or add a new one with +."
      />

      <h3>Rename and delete</h3>
      <p>
        Icon buttons beside the selected item&apos;s title offer <strong>Copy</strong> (for notes and
        memories), <strong>Rename</strong> (for recordings and notes), and <strong>Delete</strong>{" "}
        (for recordings, notes, and memories). You can also right-click any row in a list and choose{" "}
        <strong>Delete…</strong> from its context menu to select the item and open the same
        confirmation prompt.
      </p>
      <p>
        Renaming a recording to blank restores its file name, and renaming a note updates only its
        title. Memories cannot be renamed because their text is the memory itself. Deleting always
        asks first: a deleted recording loses its transcript and summary and moves its audio to Trash
        on macOS (elsewhere, only entries whose audio file is already missing can be removed), while
        summary notes in Notion stay. Recordings cannot be deleted while transcribing or summarizing,
        or while another change is running. Deleted notes go to Notion&apos;s trash; deleted memories
        are removed permanently.
      </p>

      <h2 id="recording">Record from the companion</h2>
      <p>
        <strong>Record</strong> sits at the right of the top row on every tab and captures microphone
        and system audio. Open the arrow beside it and choose{" "}
        <strong>Record system audio only</strong> to capture playback without a microphone. While a
        recording runs, the same spot shows <strong>Cancel</strong> while starting, then an elapsed
        timer and <strong>Stop</strong>, then a saving indicator while finalizing. It also reflects
        recordings started from the CLI or terminal workspace.
      </p>
      <p>
        If recording is unavailable or the last recording failed or saved a partial file, a
        dismissible warning appears above the <strong>Recordings</strong> list, and the tray menu
        shows the reason beneath the recording item. Check{" "}
        <a href="/recording#permissions">recording requirements</a> if capture fails. Recordings
        started from the companion are owned by the background server, so quitting the companion
        leaves capture running. Reopen the app or use the CLI to check its status and stop it.
      </p>
      <Term lines={["sensei server recording", "sensei server recording --stop"]} />

      <h2 id="tray">Menu bar and system tray</h2>
      <p>
        Click the Teacher icon in the menu bar (or right-click it in the system tray) to open the
        menu: <strong>Show Companion</strong> / <strong>Hide Companion</strong>,{" "}
        <strong>Bring to Front</strong> (enabled while the window is open),{" "}
        <strong>Start Recording</strong> / <strong>Stop Recording</strong>,{" "}
        <strong>Add Memory</strong>, <strong>Add Note</strong>,{" "}
        <strong>Quit Sensei Companion</strong>, and the companion and server versions at the bottom.
        Clicking the icon only opens the menu; choose <strong>Bring to Front</strong> to raise an
        open window above other apps.
      </p>
      <p>
        Choosing <strong>Add Note</strong> or <strong>Add Memory</strong> from the menu or pressing a
        capture shortcut opens the editor directly and floats the window above other apps until you
        save, discard, or press <kbd>Esc</kbd> to hide it. Saving from a shortcut hides the window;
        otherwise the new item is selected in its list. Each editor keeps its draft in memory until
        saved, discarded, or quit.
      </p>

      <h2 id="shortcuts">Keyboard shortcuts</h2>
      <p>
        Registered global shortcuts appear right-aligned in the tray menu as native accelerators. On
        Linux, native global shortcuts require X11 and the tray; on Wayland or without
        a tray, bind the CLI actions in your desktop.
      </p>
      <Keys rows={[
        ["⌘⌥N / Ctrl+Alt+N", "Open Add Note"],
        ["⌘⌥M / Ctrl+Alt+M", "Open Add Memory"],
        ["⌘⌥R / Ctrl+Alt+R", "Start microphone and system audio capture or stop the current recording"],
        ["⌘ Enter / Ctrl+Enter", "Save the current draft"],
        ["Esc", "Hide the window and keep any draft until you quit"],
      ]} />
      <p>
        If a shortcut conflicts with another app, the menu item stays available without an
        accelerator. You can override the defaults by launching <code>sensei-desktop</code> with{" "}
        <code>SENSEI_HOTKEY_NOTE</code>, <code>SENSEI_HOTKEY_MEMORY</code>, and{" "}
        <code>SENSEI_HOTKEY_RECORD</code>.
      </p>

      <h2 id="manage">Start, stop and restart</h2>
      <p>
        Open the window or a quick editor without a tray. These commands start one companion
        on demand and wait for its event loop to accept the action. Each catalog has a private
        Unix socket, including when you set <code>SENSEI_CATALOG</code>.
      </p>
      <Term lines={[
        "sensei companion show",
        "sensei companion toggle",
        "sensei companion note",
        "sensei companion memory",
        "sensei companion record",
      ]} />
      <p>
        Notes and memories keep existing drafts. Recording checks fresh server state before
        starting or stopping, using the observed session ID. An overlapping recording command
        returns busy instead of queuing another toggle. Acceptance does not confirm capture or a
        save. Check recording status for the result. Unconfirmed actions are never automatically
        retried; check Sensei before invoking them again. Restart an older running companion
        explicitly to enable the commands.
      </p>
      <p>
        Manage the running companion from the CLI on any platform. <code>sensei companion</code> on
        its own is the same as <code>start</code>. After an update, the companion notices its replaced
        executable and restarts itself once its window is closed, no request is running, and no draft
        holds text. Recordings continue in the server uninterrupted.
      </p>
      <Term lines={[
        "sensei companion start",
        "sensei companion stop",
        "sensei companion restart",
        "sensei companion status",
      ]} />

      <h2>Install on macOS</h2>
      <p>
        On Apple Silicon Macs, the Homebrew cask installs the companion and links its bundled CLI.
        Launch the menu bar app when you need it.
      </p>
      <Term lines={["brew install --cask iwonderdesigns/tap/sensei", "sensei companion"]} />
      <p>
        Using a standalone CLI newer than v0.12.0? Add the app to <code>~/Applications</code> without
        replacing the CLI. Repeat the install command to update the app.
      </p>
      <Term lines={["sensei companion install", "sensei companion"]} />

      <h2 id="linux">Install on Linux</h2>
      <p>
        Follow the <a href="/#install-linux">Linux installation guide</a> to install the bundle.
        Open Sensei from the application menu or launch the tray companion from a terminal.
      </p>
      <p>
        The Arch recipe declares the companion&apos;s runtime dependencies. With a portable
        tarball, install X11, xkbcommon and OpenGL libraries separately: <code>libx11</code>,{" "}
        <code>libxkbcommon</code> and <code>libglvnd</code> on Arch/Omarchy;{" "}
        <code>libx11-6</code>, <code>libxkbcommon0</code> and <code>libgl1</code> on Debian/Ubuntu;
        or <code>libX11</code>, <code>libxkbcommon</code> and <code>libglvnd-glx</code> on Fedora.
        A CLI-only headless install does not need the companion or a tray host.
      </p>
      <Term lines={["sensei companion"]} />
      <p>
        The window starts closed. Use <code>sensei companion toggle</code>,{" "}
        <code>note</code>, or <code>memory</code> to open it. A tray is optional. On Linux,
        the icon is enabled when <code>busctl</code> detects a StatusNotifierItem host in the same
        D-Bus user session. If detection fails, CLI actions still work. To disable the icon,
        quit and launch with <code>SENSEI_COMPANION_TRAY=0 sensei companion</code>.
      </p>
      <h3 id="omarchy-widget">Optional Omarchy bar widget</h3>
      <p>
        The QML widget runs in Omarchy&apos;s shell and follows its font, colors, spacing, and
        urgent recording color. Left click shows recording state and elapsed time, start/stop,
        Add Note, Add Memory, recent recording and note metadata, memory count, and Open Sensei.
        Click a recent recording or note to open the companion with that item selected.
        The full companion remains the place for search, editing, transcripts, summaries, and
        settings. Note bodies, memory text, credentials, and recording paths stay out of the
        shell.
      </p>
      <p>
        On Omarchy, the full tarball installer installs or updates the widget automatically and
        adds it to the right-hand bar section on first installation. The Arch package does the
        same for the current user when the companion first starts, because <code>pacman</code> must
        not write into home directories. <code>sensei update</code> and later companion starts
        keep the files in sync. A CLI-only install skips the widget.
      </p>
      <p>
        Installation replaces the whole plugin directory, removing stale files from
        older versions. Existing bar placement is preserved, and a git-managed plugin with the
        same id is not overwritten. To install or repair it explicitly:
      </p>
      <Term lines={["sensei omarchy install-plugin --enable"]} />
      <p>
        Ensure <code>sensei</code> is on the graphical session&apos;s PATH. Recent items load when
        the panel opens; a single long-lived status process follows recording changes. Removing
        the widget does not interrupt the server-owned recording. To hide
        it, remove its bar entry but keep the plugin directory; the companion reinstalls a missing
        directory and adds the entry again.
      </p>

      <h3 id="hyprland-bindings">Opt-in Hyprland bindings</h3>
      <p>
        Copy the <a href={`${REPO}/blob/main/packaging/linux/hyprland-bindings.lua`}>Lua example</a>{" "}
        into your user bindings file on Lua-based Omarchy. Older Hyprland configurations can use
        the <a href={`${REPO}/blob/main/packaging/linux/hyprland-bindings.conf`}>.conf example</a>{" "}
        instead. Both map Super+Ctrl+Alt+S/N/M/R to toggle, note, memory and recording.
        Check for conflicts first and ensure <code>sensei</code> is on your graphical session&apos;s
        PATH. After applying, run <code>hyprctl reload</code> and{" "}
        <code>hyprctl configerrors</code>. Remove the lines to undo. Sensei never installs
        bindings or changes your desktop configuration automatically.
      </p>
      <p>
        Recording requires a running PulseAudio or PipeWire-Pulse session and the{" "}
        <code>pactl</code> and <code>parec</code> commands. The Arch package depends on{" "}
        <code>libpulse</code>. Tarball users install audio tools separately:{" "}
        <code>libpulse</code> on Arch/Omarchy, or <code>pulseaudio-utils</code> on Debian,
        Ubuntu and Fedora. Restart the server and companion after installing them.
      </p>
      <p>
        On Wayland desktops with layer-shell support, including Hyprland and Sway, the companion
        opens as a centered overlay above applications instead of a tiled window or taskbar entry.
        It takes keyboard focus while shown. Press <kbd>Esc</kbd>, click the close button at the top
        right, or choose <strong>Hide Companion</strong> to dismiss it without losing drafts or
        background work. X11 and desktops without layer-shell, including GNOME, use a normal window.
        To force that fallback, quit the companion and launch it with{" "}
        <code>SENSEI_COMPANION_WINDOW=1 sensei companion</code>.
      </p>

      <h2 id="windows">Windows support discontinued</h2>
      <p>
        There is no final Windows build. Existing{" "}
        <a href={`${REPO}/releases`}>release downloads</a> remain available, but receive no further
        updates. Older Windows updaters may fail to find a newer download.
      </p>

      <h2>Build from source on macOS</h2>
      <p>
        On macOS 15 or later, install Rust 1.92 or later and Xcode Command Line Tools, then run these
        commands from the root of the <a href={REPO}>Sensei repository</a>.
      </p>
      <Term lines={["./scripts/build-desktop.sh", "./target/debug/sensei companion"]} />
      <p>
        With <a href="https://taskfile.dev/">Task</a> installed, use <code>task desktop:dev:mac</code> to
        build and launch in one step. For a release build, use <code>task desktop:run</code> or
        install it in Applications with <code>task desktop:install</code>. Quit the companion before
        switching builds.
      </p>
      <Prompt command="sensei companion" />
    </Shell>
  );
}
