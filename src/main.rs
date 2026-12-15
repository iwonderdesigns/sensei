use clap::Parser;
use sensei::{
    catalog::Catalog,
    cli::{Cli, Command, KeyCommand, Reported},
    process::Cancelled,
};

fn main() -> std::process::ExitCode {
    let cli = Cli::parse();
    configure_model_cache();
    if !matches!(
        cli.command,
        None | Some(Command::Tui | Command::Server { .. })
    ) && let Some(message) = sensei::server::startup_warning()
    {
        eprintln!("warning: {message}");
    }
    let result = match cli.command {
        None | Some(Command::Tui) => sensei::tui::run(),
        Some(Command::Tray { command: None }) => launch_tray(),
        Some(Command::Tray {
            command: Some(sensei::cli::TrayCommand::Install),
        }) => sensei::update::install_gui(),
        Some(Command::Devices) => sensei::backend::devices().map(|devices| {
            println!("System playback: use --source system");
            println!("Microphones (use an ID with --input-device):");
            for device in devices {
                println!(
                    "{}\t{}{}",
                    device.id,
                    device.name,
                    if device.is_default { " (default)" } else { "" }
                );
            }
        }),
        Some(Command::Record(args)) => sensei::recorder::record(args),
        Some(Command::Secrets(args)) => sensei::secrets::run(args),
        Some(Command::Notes(args)) => sensei::notes::run(args),
        Some(Command::Memory { command }) => command.run(),
        Some(Command::Server { command }) => command.run(),
        Some(Command::Mcp) => sensei::mcp::run(),
        Some(Command::Agent { command }) => sensei::agent::run(command),
        Some(Command::Key { command }) => match command {
            KeyCommand::Export { file } => Catalog::export_key(&file)
                .map(|()| println!("Catalog key exported to {}", file.display())),
            KeyCommand::Import { file, replace } => Catalog::import_key(&file, replace)
                .map(|()| println!("Catalog key imported into the system credential store")),
        },
        Some(Command::Update { check }) => sensei::update::run(check),
    };
    match result {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(error) => {
            if error.is::<Cancelled>() {
                eprintln!("{error}");
                // The conventional exit code after Ctrl+C.
                return std::process::ExitCode::from(130);
            }
            if !error.is::<Reported>() {
                eprintln!("sensei: {error:#}");
            }
            std::process::ExitCode::FAILURE
        }
    }
}

fn configure_model_cache() {
    if std::env::var_os("FASTEMBED_CACHE_DIR").is_none() && std::env::var_os("HF_HOME").is_none() {
        let Ok(dir) = sensei::paths::sensei_dir() else {
            return;
        };
        let cache = dir.join("models");
        // FastEmbed's Candle backend configures its cache through the environment.
        // SAFETY: This runs on the main thread before starting the Tokio runtime or any workers.
        unsafe { std::env::set_var("FASTEMBED_CACHE_DIR", cache) };
    }
}

fn launch_tray() -> anyhow::Result<()> {
    use anyhow::{Context, ensure};
    use std::process::{Command, Stdio};

    // Resolve relative to the CLI, never a potentially untrusted working directory.
    let exe = std::env::current_exe()?;
    let dir = exe
        .parent()
        .context("Cannot locate the Sensei installation")?;
    let desktop = dir.join(format!("sensei-desktop{}", std::env::consts::EXE_SUFFIX));
    #[cfg(target_os = "macos")]
    let desktop = {
        let mut roots = vec![
            dir.join("Sensei.app/Contents/MacOS/sensei-desktop"),
            desktop.clone(),
        ];
        if let Some(home) = dirs::home_dir() {
            roots.push(home.join("Applications/Sensei.app/Contents/MacOS/sensei-desktop"));
        }
        roots.push("/Applications/Sensei.app/Contents/MacOS/sensei-desktop".into());
        roots
            .into_iter()
            .find(|path| path.is_file())
            .unwrap_or(desktop)
    };
    ensure!(
        desktop.is_file(),
        "Sensei companion not found. On macOS run `sensei gui install`, or install sensei-desktop alongside the CLI."
    );
    // ksni waits for a tray host even when the session has none.
    #[cfg(target_os = "linux")]
    if let Ok(probe) = Command::new("busctl")
        .args([
            "--user",
            "--timeout=1s",
            "get-property",
            "org.kde.StatusNotifierWatcher",
            "/StatusNotifierWatcher",
            "org.kde.StatusNotifierWatcher",
            "IsStatusNotifierHostRegistered",
        ])
        .output()
        && (!probe.status.success() || probe.stdout.trim_ascii() == b"b false")
    {
        eprintln!(
            "Could not detect a system tray. Sensei needs a StatusNotifierItem host. On Sway or Hyprland, enable the Waybar tray module."
        );
    }
    let mut command = Command::new(desktop);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut command, 0x00000008 | 0x00000200);
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("Cannot launch the Sensei companion")?;
    Ok(())
}
