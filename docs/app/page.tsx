import { Prompt, REPO, Shell, Shot, Term } from "./components";

export default function Home() {
  return (
    <Shell current="home" title="Sensei">
      <div className="hero">
        <div>
          <h1>Sensei</h1>
          <p>Record audio, keep notes, and give your agents a memory.
            Work from the terminal or the desktop companion in your menu bar or system tray.</p>
          <div className="actions">
            <a href="#install">Install Sensei</a>
            <a href="/desktop">Desktop companion</a>
          </div>
        </div>
        <img src="/sensei.svg" alt="" width="172" height="172" />
      </div>

      <section id="what">
        <h2>Open the workspace</h2>
        <p>Run <code>sensei</code> in your terminal. Press Tab to switch between
          recordings, secrets in 1Password, notes in Notion, saved memories, and settings.
          Connect an MCP client to search <a href="/memory">Agent memory</a>.</p>
        <Term lines={["sensei"]} />
      </section>

      <section id="capabilities">
        <h2>What Sensei does</h2>
        <h3>
          <a href="/recording">Recording</a>
        </h3>
        <p>
          A library of WAVs, with names, metadata, transcripts, and agent-written summaries. Capture runs
          while you keep browsing. Recording supports macOS 15 or newer and is experimental on Linux.
        </p>
        <Shot
          src="/recording/library.png"
          alt="The Recording tab listing four recordings, with details for Weekly standup"
          caption="The library. Details for the selected recording are on the right."
        />
        <h3>
          <a href="/secrets">Secret storage</a>
        </h3>
        <p>
          Browse a 1Password vault, pull a file or a note, and add new items. Nothing is read until you pull
          it. Available on macOS and Linux.
        </p>
        <Shot
          src="/secrets/list.png"
          alt="The Secrets tab listing five vault items, with details for api-env"
          caption="Browse tagged vault items. Contents stay in the vault until you pull."
        />
        <h3>
          <a href="/notes">Notes</a>
        </h3>
        <p>
          Read and write markdown notes that stay in Notion. Sensei lists only the notes in the database
          it manages. Available on macOS and Linux.
        </p>
        <Shot
          src="/notes/list.png"
          alt="The Notes tab with Week review selected in a list of four notes"
          caption="Browse titles in the Sensei database and press Enter to read a note."
        />
        <h3><a href="/memory">Agent memory</a></h3>
        <p>
          Save a decision once and let another agent find it by meaning. Connect an MCP client,
          then choose which agents should look up relevant details before asking you again.
        </p>
        <Shot
          src="/memory/list.png"
          alt="The Memory tab listing five saved memories, with a global preference selected"
          caption="Browse and filter saved memories in the Memory tab."
        />
      </section>

      <section id="install">
        <h2>Install</h2>
        <p>
          Sensei targets Apple Silicon macOS and Linux, with Omarchy as the primary Linux desktop.
          Other Linux desktops are best effort. The CLI, terminal workspace and server also work
          on headless Linux. The companion and TUI follow Omarchy's active theme.
          Quick capture works through CLI actions, the optional{" "}
          <a href="/desktop#omarchy-widget">Omarchy bar widget</a>, and opt-in{" "}
          <a href="/desktop#hyprland-bindings">Hyprland bindings</a>.
        </p>
        <p>
          Windows support is discontinued with no final build. Existing{" "}
          <a href={`${REPO}/releases`}>Windows downloads</a> remain available but receive no further
          updates. Older Windows updaters may fail to find a newer download.
        </p>
        <p>
          Secrets requires the{" "}
          <a href="https://developer.1password.com/docs/cli/get-started/">1Password CLI</a> (<code>op</code>).
          Notes requires a Notion integration.
        </p>

        <h3 id="install-linux">Linux</h3>
        <p>
          On x86-64 or ARM64 Linux with glibc, install the CLI and desktop companion from
          the <a href={`${REPO}/releases/latest`}>release tarball</a>. On Arch/Omarchy, you can
          instead build the checked-in <a href={`${REPO}/tree/main/packaging/arch`}>Arch package recipe</a>.
          It is not published to the AUR.
        </p>
        <p>
          On glibc-based Linux systems, the installer detects your architecture, verifies the
          SHA-256 checksum and installs for your user, without sudo or package-manager changes.
          Binaries go into <code>~/.local/lib/sensei</code>, with links in <code>~/.local/bin</code>.
        </p>
        <Term lines={[
          "curl -fsSL https://raw.githubusercontent.com/iwonderdesigns/sensei/main/scripts/install.sh | sh",
          "sensei --version",
        ]} />
        <p>
          Open Sensei from the application menu or run <code>sensei companion</code>.
          See the <a href="/desktop#linux">desktop guide</a> for tray and audio requirements.
        </p>
        <p>For a custom install, download the script and choose one of these options.</p>
        <Term lines={[
          "curl -fsSLO https://raw.githubusercontent.com/iwonderdesigns/sensei/main/scripts/install.sh",
          { c: "CLI only, including the terminal workspace and server" },
          "sh install.sh --cli-only",
          { c: "Compatibility alias, all tarball installs are user-local" },
          "sh install.sh --user",
        ]} />
        <p>
          Add <code>~/.local/bin</code> to PATH. To upgrade, rerun the installer
          with the same options. To remove Sensei, add <code>--uninstall</code> to that command.
          Your catalog, recordings and catalog key stay in place. Tarball users install audio and
          desktop runtime dependencies separately; see the <a href="/desktop#linux">desktop guide</a>.
        </p>
        <h3 id="linux-package-migration">Migrating Linux packages</h3>
        <p>
          New releases no longer produce DEB or RPM packages. Existing downloads remain available.
          The installer refuses to install alongside a Sensei package or overwrite package-managed
          destination files. Finish recording, save drafts, and stop the server and companion first.
          Check which of <code>sensei-bundle</code>, <code>sensei</code> and <code>sensei-cli</code> you
          installed, then explicitly remove only those packages with APT or DNF, without purging data.
          Run the tarball installer as your normal user, or use the Arch recipe on Arch.
        </p>
        <p>
          Keep <code>~/.config/sensei/</code>, your configured recordings directory and the existing
          catalog key in Secret Service or <code>SENSEI_CATALOG_KEY</code>. No catalog conversion
          or new key is needed. Run <code>hash -r</code> and <code>type -a sensei sensei-desktop</code>{" "}
          to check for duplicate executables. Before moving from a user tarball to pacman, uninstall
          the user copy so its launcher cannot shadow the packaged one.
          See the <a href={`${REPO}#linux-package-migration`}>full migration guide</a>.
        </p>

        <h3>macOS with Homebrew</h3>
        <Term
          lines={[
            "brew install --cask iwonderdesigns/tap/sensei",
            "brew install --cask 1password-cli   # if you don't have op yet",
            "sensei --version",
          ]}
        />
        <p>On Apple Silicon Macs the cask installs a binary signed with a Developer ID and notarized by Apple.</p>

        <h3>Download a release</h3>
        <p>
          Every <a href={`${REPO}/releases`}>GitHub release</a> has an archive per platform plus{" "}
          <code>checksums.txt</code>. Here is an example for Apple Silicon.
        </p>
        <Term
          lines={[
            "version=0.4.0",
            'curl -LO "https://github.com/iwonderdesigns/sensei/releases/download/v$version/sensei_${version}_darwin_arm64.tar.gz"',
            'curl -LO "https://github.com/iwonderdesigns/sensei/releases/download/v$version/checksums.txt"',
            "shasum -a 256 -c --ignore-missing checksums.txt",
            'tar xzf "sensei_${version}_darwin_arm64.tar.gz" sensei',
            "install -m 0755 sensei ~/.local/bin/sensei",
          ]}
        />
        <p>
          Use <code>linux_amd64</code> or <code>linux_arm64</code> for Linux. Replace <code>0.4.0</code>{" "}
          with the tag you want.
        </p>

        <h3>From source</h3>
        <Term
          lines={[
            { c: "requires Rust 1.88+, CMake, and Xcode Command Line Tools" },
            "git clone https://github.com/iwonderdesigns/sensei.git && cd sensei",
            "cargo install --path . --locked",
          ]}
        />

        <h3>Staying current</h3>
        <Term
          lines={[
            "sensei update           # install the latest stable release",
            "sensei update --check   # only report whether a newer release exists",
          ]}
        />
        <p>
          Homebrew installs upgrade with Homebrew. Cargo installs rebuild the published tag. A downloaded
          binary is replaced in place after its checksum is verified. Linux user installs also
          update the companion if present. Arch package users rebuild the updated recipe and
          upgrade with pacman instead. DEB/RPM users must migrate explicitly.
        </p>
        <p>
          A running server and companion move to the new version on their own. <code>sensei update</code>{" "}
          restarts them as soon as it finishes. After any other upgrade, each notices its new executable
          within seconds and restarts. The server waits for a recording to finish, and the companion waits
          until its window is closed and nothing is in progress. Servers and companions from v0.19.1 or
          earlier need one manual restart.
        </p>
        <p>
          If the background server is older than the CLI, Sensei warns when the workspace opens.
          Run <code>sensei server restart</code> when you are ready, and check the running version with{" "}
          <code>sensei server status</code>. Restart MCP clients separately.
        </p>
      </section>

      <section id="contribute">
        <h2>Contribute</h2>
        <p>
          Issues and pull requests are welcome at <a href={REPO}>github.com/iwonderdesigns/sensei</a>.
        </p>
        <Term
          lines={[
            "cargo fmt --check",
            "cargo clippy --locked --all-targets -- -D warnings",
            "cargo test --locked",
          ]}
        />
        <ul>
          <li>
            Secret-storage tests run against a simulated 1Password CLI (<code>examples/fakeop.rs</code>).
            They never touch a real vault.
          </li>
          <li>
            Agent tests use <code>examples/fakeagent.rs</code>, so nothing asks a real coding agent.
          </li>
        </ul>
        <p>
          <a href={`${REPO}/issues`}>issues</a> · <a href={`${REPO}/pulls`}>pull requests</a> ·{" "}
          <a href={`${REPO}/releases`}>releases</a>
        </p>
      </section>

      <Prompt command="sensei" />
    </Shell>
  );
}
