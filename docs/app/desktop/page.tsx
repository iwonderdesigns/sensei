import { Keys, REPO, Shell, Term } from "../components";

export const metadata = { title: "Mac companion" };

export default function Desktop() {
  return (
    <Shell current="desktop" title="Mac companion">
      <p>
        Click the Teacher icon in the menu bar or use a shortcut to capture a note,
        save a memory, or start a recording without opening a terminal.
      </p>
      <figure className="capture">
        <img src="/quick-note.png" width="540" height="312" alt="Quick Note with the Notion destination selected, an optional title and a Markdown editor" />
      </figure>
      <h2>Install on macOS</h2>
      <p>
        Starting with the first release that includes a universal Mac ZIP, the Homebrew cask
        installs the companion and links its bundled CLI. Launch the menu bar app when you need it.
      </p>
      <Term lines={["brew install --cask kshehadeh/tap/sensei", "sensei tray"]} />
      <p>
        Already using a standalone CLI newer than v0.10.0? Add the app to <code>~/Applications</code> without
        replacing the CLI. Repeat the install command to update the app.
      </p>
      <Term lines={["sensei gui install", "sensei gui"]} />
      <h2>Build from source</h2>
      <p>
        On macOS 15 or later, install
        Rust 1.92 or later and Xcode Command Line Tools, then run these commands
        from the root of the <a href={REPO}>Sensei repository</a>.
      </p>
      <Term lines={["./scripts/build-desktop.sh", "./target/debug/sensei tray"]} />
      <p>
        With <a href="https://taskfile.dev/">Task</a> installed, use <code>task desktop:dev</code> to
        build and launch in one step. For a release build, use <code>task desktop:run</code> or
        install it in Applications with <code>task desktop:install</code>.
        Quit the companion before switching builds.
      </p>
      <h2>Keyboard shortcuts</h2>
      <Keys rows={[
        ["⌘⌥N", "Open Quick Note"],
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
        Choose <strong>Record System Audio Only</strong> to capture playback without a microphone.
        Check <a href="/recording">recording permissions</a> if capture fails.
        Quitting the companion leaves the recording running. Reopen the app or
        use the CLI to check its status and stop it.
      </p>
      <Term lines={["sensei server recording", "sensei server recording --stop"]} />
    </Shell>
  );
}
