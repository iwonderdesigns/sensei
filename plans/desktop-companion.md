# Sensei desktop companion

Proposed implementation plan · macOS first

Historical plan. The [macOS and Omarchy platform strategy](omarchy-platform.md)
supersedes the Windows and Linux support commitments below.

Deliver an optional menu bar app for capturing a note, saving an explicit memory, and starting or stopping audio recording without leaving the current app. Keep the existing terminal install usable on its own. Windows and Linux should share the UI and client, with platform-specific integration and independent capability checks.

## 1. Prove the macOS integration

Build a small `sensei-desktop` Cargo workspace member. Keep the root package as the default member. Select compatible versions of egui/eframe, tray-icon, global-hotkey and winit against the repo's Rust 1.88 baseline. Check the resolved winit version and run the existing build without GUI dependencies.

- Use one main-thread event loop. Configure macOS accessory activation through [eframe's event loop hook](https://docs.rs/eframe/latest/eframe/struct.NativeOptions.html) and [winit](https://docs.rs/winit/latest/winit/platform/macos/enum.ActivationPolicy.html). Create the [tray icon](https://docs.rs/tray-icon/latest/tray_icon/) and [shortcut manager](https://docs.rs/global-hotkey/latest/global_hotkey/) after initialization and retain them for the app lifetime.
- Start with a hidden window, a template menu bar icon, Quick Capture and Quit. Route menu clicks and shortcut presses through the same action channel. Wake the UI on events, including while hidden. Ignore release and key repeat. If eframe cannot reliably wake a hidden window, own the winit loop and integrate egui-winit directly.
- Test a signed app bundle with a distinct identifier and no Dock icon. Show, focus, hide and reopen the editor repeatedly across displays, Spaces and full-screen apps. Verify focus returns to the previous app and idle CPU stays low.
- Separately run a disposable capture test from the signed, background-launched Sensei server using the existing recorder. Check microphone, system audio and both, including denial and a relaunch. Identify which executable macOS attributes consent to. Review macos/Info.plist, entitlements and signing scripts. If background capture cannot obtain consent reliably, prototype a signed user-session capture helper before committing to server-owned capture.

**Exit check** — A tray click and a hotkey both open a focused text field from another app. Document the working capture process and permission flow. The capture experiment need not delay shipping text capture.

## 2. Ship a useful first slice with Add Memory

- Extract a small shared local client and wire types from src/server.rs, src/server/http.rs and src/server/transport*. Reuse catalog endpoint resolution, private Unix sockets and Windows named pipes. Keep model, database and provider dependencies out of the desktop crate.
- Separate a passive status probe from startup. On an explicit action, use the existing startup lock and launch the installed, trusted Sensei executable. The current startup code uses current_exe(), which would relaunch the desktop app. Resolve the packaged CLI explicitly and report missing or incompatible installs.
- Run IPC on a worker with timeouts. Return results to the main thread with request IDs. Add backward-compatible capability fields to GET /v1/status. Older servers should still support existing memory operations. Disable missing features with an upgrade hint.
- Offer Add Memory via the menu and a configurable shortcut. Show the destination scope explicitly, defaulting to global. Use POST /v1/memory/add. Cmd+Enter saves, Enter inserts a newline and Escape hides the window with its draft retained in memory. Clear only on confirmed success or explicit discard. Prevent duplicate submissions and never automatically replay an ambiguous write.
- Keep content out of logs, preferences and crash diagnostics. Store only nonsecret UI settings locally. Keep credentials in the encrypted catalog. Show shortcut conflicts per action and keep the menu usable.

**Exit check** — Start with the server stopped, save from another app and verify the memory through existing search. Test cold model startup, lost responses, unavailable server, conflicting shortcuts and launching the companion twice. A second launch should activate the existing instance.

## 3. Add Quick Note

Reuse the editor with separate drafts for notes and memories. Add a title, Markdown body and visible destination. Derive an editable title from the first nonempty line. Use the configured default connection when available, otherwise require an explicit destination.

- Add GET /v1/notes/destinations for safe IDs and display names and POST /v1/notes for destination ID, title and Markdown. Update method routing in src/server/http.rs, which currently allowlists GET paths.
- Reuse src/notes/provider.rs and existing connection resolution. Keep network calls off the UI thread and outside shared memory/index locks. Return a note ID on success. Explain how to configure a missing provider.
- Exercise success, invalid destination, expired credentials, provider timeout and ambiguous completion with a fake provider. Verify a saved note appears in the TUI.

**First release** — Package memory and note capture together for macOS. Include manual launch and Quit Companion. Closing the window hides it. Quitting leaves the server running.

## 4. Coordinate recording across clients

Use the process validated in step 1. Give each catalog one recording coordinator. Reuse recorder::run, its stop flag and events, including idle stop, partial files and device failure. Run capture independently of request lifetimes and embedding work.

| Proposed operation | Contract |
| --- | --- |
| GET /v1/recordings/status | State, session ID, source, elapsed time and last outcome |
| POST /v1/recordings/start | Source, optional name and request ID. Atomically reserve a session or return busy |
| POST /v1/recordings/stop | Require the observed session ID so a stale action cannot stop a later recording |

- Model idle, starting, recording and finalizing explicitly. Publish recording only after capture starts. Report saved, partial or failed outcomes after finalization. Guard server stop and restart while active, including restart logic in src/server.rs. Gracefully finalize on normal termination.
- Migrate src/tui/capture.rs and the CLI together before exposing tray recording. Preserve live meters, source selection, output options and Ctrl+C behavior. Provide a live event feed for meter data if needed. Avoid a second independent recorder when the server is unavailable.
- Start with status polling for the tray, faster during capture. Render elapsed time locally between updates. Show a visible recording indicator and named Start or Stop action. On connection loss show unknown status and reconcile before enabling controls. Quit Companion must leave capture running.
- Test simultaneous starts, repeated stop, stale session IDs, idle stop, device loss, permission denial and shutdown during finalization. Start in each client and stop from another. Verify exactly one catalog entry and a playable file, including after quitting the companion.

**Exit check** — The signed macOS build passes the cross-client tests and existing recorder tests. Unsupported capture backends leave both text actions available.

## 5. Distribution and portability

- Add a separate signed and notarized macOS app artifact. Test clean install, upgrade with an older running server and uninstall. Add opt-in launch at login after manual launch works. Keep CLI-only releases independent.
- Keep platform code limited to activation and focus, tray setup, shortcut registration, launch at login and executable discovery. Share editor state, actions, IPC and error handling. Map the primary modifier to Command on macOS and Control elsewhere.
- From the first slice, run shared logic tests on macOS, Windows and Linux. Add desktop build checks as each adapter lands. Test menu and hotkey behavior on real desktops before advertising support.
- Windows comes next with the notification area and named pipes. On Linux verify tray host support and X11 shortcuts. For Wayland evaluate the desktop portal or a desktop-configured shortcut that invokes Quick Capture. Provide a direct window launch when no tray is available.

Defer universal search, a full settings window and custom recording visualizations until the capture workflows are reliable.
