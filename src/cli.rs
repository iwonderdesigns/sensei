pub mod agent;
pub mod memory;
pub mod notes;
pub mod secrets;

use clap::{Args, Parser, Subcommand, ValueEnum};
use std::{path::PathBuf, time::Duration};

pub(crate) const VERSION: &str = match option_env!("SENSEI_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

#[derive(Debug, Parser)]
#[command(
    name = "sensei",
    version = VERSION,
    about = "Record audio, use stored secrets, and keep notes from the terminal"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Subcommand)]
pub enum OmarchyCommand {
    /// Install or update the Sensei bar widget for this user
    InstallPlugin {
        /// Do nothing unless this is an Omarchy system
        #[arg(long)]
        auto: bool,
        /// Add the widget to the bar on its first installation
        #[arg(long)]
        enable: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Subcommand)]
pub enum CompanionCommand {
    /// Show and raise the companion, starting it if necessary
    Show,
    /// Open a recent item from the desktop panel
    #[command(hide = true)]
    Select {
        target: crate::companion_ipc::Selection,
    },
    /// Show or hide the companion, starting it if necessary
    Toggle,
    /// Open the quick note editor, keeping any draft
    Note,
    /// Open the quick memory editor, keeping any draft
    Memory,
    /// Reconcile server state, then start or stop recording
    Record,
    /// Launch the companion in the background unless it is already running
    Start,
    /// Quit the running companion
    Stop,
    /// Quit any running companion and launch a new one
    Restart,
    /// Show whether the companion is running
    Status,
    /// Install or update the signed Mac companion in ~/Applications
    Install,
    /// Restart the companion if this PID still runs it; a companion runs this
    /// when it finds its executable updated.
    #[command(hide = true)]
    Replace { pid: u32 },
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Open the full-screen Sensei workspace
    Tui,
    /// Control the desktop companion (opens the window by default on Linux)
    Companion {
        #[command(subcommand)]
        command: Option<CompanionCommand>,
    },
    /// Record system playback, microphone input, or both to a WAV file
    Record(RecordArgs),
    /// List available microphone IDs and the default input
    Devices,
    /// Use files and text stored in a password manager such as 1Password
    Secrets(secrets::SecretsArgs),
    /// Keep markdown notes in Notion
    Notes(notes::NotesArgs),
    /// Serve the local memory store to an MCP client over stdio
    Mcp {
        #[command(subcommand)]
        command: Option<McpCommand>,
    },
    /// Manage the local Sensei background server
    Server {
        #[command(subcommand)]
        command: crate::server::Command,
    },
    /// Manage the optional Omarchy desktop integration
    Omarchy {
        #[command(subcommand)]
        command: OmarchyCommand,
    },
    /// Search memories and configure agent recall
    Memory {
        #[command(subcommand)]
        command: memory::MemoryCommand,
    },
    /// Choose the coding agent that Sensei asks for suggestions
    Agent {
        #[command(subcommand)]
        command: agent::AgentCommand,
    },
    /// Back up or restore the catalog encryption key
    Key {
        #[command(subcommand)]
        command: KeyCommand,
    },
    /// Update Sensei to the latest stable release from GitHub
    Update {
        /// Check for a newer release without installing it
        #[arg(long)]
        check: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum McpCommand {
    /// Install the Sensei MCP server in project or global agent configuration
    ///
    /// Choose from the installed agents with a multiselect, or name them with
    /// --agent. Choose project or global scope, or pass --scope to skip that prompt.
    /// Supports Codex, Factory Droid, Claude Code, Kiro, Antigravity and OpenCode.
    Init {
        /// Choose named agents without the agent picker (repeat or comma-separate)
        ///
        /// Names: codex, factory, claude, kiro, antigravity, opencode.
        #[arg(long = "agent", value_delimiter = ',', value_name = "NAME")]
        agents: Vec<String>,
        /// Where to add a new server (required without a terminal)
        #[arg(long, value_enum)]
        scope: Option<McpScope>,
        /// Print the configuration without writing it
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::ValueEnum)]
pub enum McpScope {
    Project,
    Global,
}

#[derive(Debug, Subcommand)]
pub enum KeyCommand {
    /// Save the catalog key to a new file (the exported key is unencrypted)
    Export {
        /// File to create
        file: PathBuf,
    },
    /// Restore a catalog key from a file into the system credential store
    Import {
        /// File previously written by key export
        file: PathBuf,
        /// Replace a different stored key after checking the local catalog
        #[arg(long)]
        replace: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Source {
    Both,
    System,
    Mic,
}

impl Source {
    pub fn system(self) -> bool {
        self != Self::Mic
    }
    pub fn mic(self) -> bool {
        self != Self::System
    }
}

impl std::fmt::Display for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Both => "system + microphone",
            Self::System => "system",
            Self::Mic => "microphone",
        })
    }
}

#[derive(Debug, Args)]
pub struct RecordArgs {
    /// Sources to record (both are mixed into one stereo file)
    #[arg(long, value_enum, default_value = "both")]
    pub source: Source,
    /// Destination WAV file; otherwise saves in the recordings folder (default: ~/.config/sensei/recordings)
    #[arg(short, long)]
    pub output: Option<PathBuf>,
    /// Display name shown in the workspace (the file name is unchanged)
    #[arg(long)]
    pub name: Option<String>,
    /// Microphone ID from `sensei devices`; otherwise use the default input
    #[arg(long)]
    pub input_device: Option<String>,
    /// Stop after a duration, such as 30s, 5m, 1h, or 1m30s
    #[arg(long, value_parser = parse_duration)]
    pub duration: Option<Duration>,
    /// Stop after this long without speech, e.g. 10m, or use off (default: 10m, configurable)
    #[arg(long, value_parser = parse_idle_timeout)]
    pub idle_timeout: Option<IdleTimeout>,
    /// Replace an existing output only after a recording has been finalized
    #[arg(long)]
    pub overwrite: bool,
    /// Show live transcription and save it with the recording when Apple Speech is available
    #[arg(long)]
    pub live_transcription: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdleTimeout {
    After(Duration),
    Off,
}

impl Default for IdleTimeout {
    fn default() -> Self {
        Self::After(Duration::from_secs(10 * 60))
    }
}

pub(crate) fn parse_idle_timeout(value: &str) -> Result<IdleTimeout, String> {
    if value == "off" {
        Ok(IdleTimeout::Off)
    } else {
        parse_duration(value)
            .map(IdleTimeout::After)
            .map_err(|error| format!("{error}, or use off"))
    }
}

/// A failure the command has already explained, so only the exit code is left.
#[derive(Debug)]
pub struct Reported;

impl std::fmt::Display for Reported {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("The command failed")
    }
}
impl std::error::Error for Reported {}

pub fn parse_duration(value: &str) -> Result<Duration, String> {
    let invalid =
        || "Use a positive duration such as 30s, 5m, 1h, or 1m30s (maximum 6h)".to_string();
    let mut rest = value;
    let mut seconds = 0_u64;
    while !rest.is_empty() {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return Err(invalid());
        }
        let number = rest[..digits].parse::<u64>().map_err(|_| invalid())?;
        rest = &rest[digits..];
        let multiplier = match rest.as_bytes().first() {
            Some(b's') => 1,
            Some(b'm') => 60,
            Some(b'h') => 3600,
            _ => return Err(invalid()),
        };
        rest = &rest[1..];
        seconds = seconds
            .checked_add(number.checked_mul(multiplier).ok_or_else(invalid)?)
            .ok_or_else(invalid)?;
    }
    if seconds == 0 || seconds > 6 * 3600 {
        return Err(invalid());
    }
    Ok(Duration::from_secs(seconds))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workspace_and_existing_entry_points() {
        assert!(Cli::try_parse_from(["sensei"]).unwrap().command.is_none());
        assert!(matches!(
            Cli::try_parse_from(["sensei", "companion"])
                .unwrap()
                .command,
            Some(Command::Companion { command: None })
        ));
        for removed in ["tray", "gui"] {
            assert!(Cli::try_parse_from(["sensei", removed]).is_err());
        }
        for (arg, expected) in [
            ("start", CompanionCommand::Start),
            ("stop", CompanionCommand::Stop),
            ("restart", CompanionCommand::Restart),
            ("status", CompanionCommand::Status),
            ("install", CompanionCommand::Install),
            ("show", CompanionCommand::Show),
            ("toggle", CompanionCommand::Toggle),
            ("note", CompanionCommand::Note),
            ("memory", CompanionCommand::Memory),
            ("record", CompanionCommand::Record),
        ] {
            assert!(matches!(
                Cli::try_parse_from(["sensei", "companion", arg])
                    .unwrap()
                    .command,
                Some(Command::Companion { command: Some(command) }) if command == expected
            ));
        }
        let help = Cli::try_parse_from(["sensei", "--help"])
            .unwrap_err()
            .to_string();
        assert!(help.contains("companion"), "{help}");
        assert!(!help.contains("tray ") && !help.contains("gui"), "{help}");
        assert!(matches!(
            Cli::try_parse_from(["sensei", "tui"]).unwrap().command,
            Some(Command::Tui)
        ));
        assert!(matches!(
            Cli::try_parse_from(["sensei", "devices"]).unwrap().command,
            Some(Command::Devices)
        ));
        assert!(matches!(
            Cli::try_parse_from(["sensei", "mcp"]).unwrap().command,
            Some(Command::Mcp { command: None })
        ));
        assert!(matches!(
            Cli::try_parse_from(["sensei", "mcp", "init"])
                .unwrap()
                .command,
            Some(Command::Mcp {
                command: Some(McpCommand::Init { .. })
            })
        ));
        assert!(Cli::try_parse_from(["sensei", "mcp", "unknown"]).is_err());
        assert!(matches!(
            Cli::try_parse_from(["sensei", "update"]).unwrap().command,
            Some(Command::Update { check: false })
        ));
        assert!(matches!(
            Cli::try_parse_from(["sensei", "update", "--check"])
                .unwrap()
                .command,
            Some(Command::Update { check: true })
        ));
        assert!(matches!(
            Cli::try_parse_from(["sensei", "omarchy", "install-plugin"])
                .unwrap()
                .command,
            Some(Command::Omarchy {
                command: OmarchyCommand::InstallPlugin {
                    auto: false,
                    enable: false
                }
            })
        ));
        assert!(matches!(
            Cli::try_parse_from(["sensei", "omarchy", "install-plugin", "--auto", "--enable"])
                .unwrap()
                .command,
            Some(Command::Omarchy {
                command: OmarchyCommand::InstallPlugin {
                    auto: true,
                    enable: true
                }
            })
        ));
        let cli = Cli::try_parse_from([
            "sensei",
            "record",
            "--source",
            "mic",
            "--input-device",
            "test",
            "--duration",
            "5m",
            "--idle-timeout",
            "off",
            "--output",
            "custom.wav",
            "--overwrite",
            "--name",
            "Standup",
            "--live-transcription",
        ])
        .unwrap();
        let Some(Command::Record(args)) = cli.command else {
            panic!()
        };
        assert_eq!(args.source, Source::Mic);
        assert_eq!(args.input_device.as_deref(), Some("test"));
        assert_eq!(args.duration.unwrap().as_secs(), 300);
        assert_eq!(args.idle_timeout, Some(IdleTimeout::Off));
        assert_eq!(args.output.unwrap(), PathBuf::from("custom.wav"));
        assert!(args.overwrite);
        assert_eq!(args.name.as_deref(), Some("Standup"));
        assert!(args.live_transcription);
    }
    #[test]
    fn parses_duration_units_and_rejects_bad_values() {
        for (text, seconds) in [
            ("30s", 30),
            ("5m", 300),
            ("1h", 3600),
            ("1m30s", 90),
            ("6h", 21600),
        ] {
            assert_eq!(parse_duration(text).unwrap().as_secs(), seconds);
        }
        for text in [
            "",
            "0s",
            "5",
            "-1s",
            "NaNs",
            "1.5s",
            "7h",
            "9999999999999999999999h",
            "1mé",
        ] {
            assert!(parse_duration(text).is_err(), "{text}");
        }
    }
    #[test]
    fn recording_defaults_and_flags() {
        let Cli {
            command: Some(Command::Record(args)),
        } = Cli::try_parse_from(["sensei", "record"]).unwrap()
        else {
            panic!()
        };
        assert_eq!(args.source, Source::Both);
        assert!(!args.live_transcription);
        assert!(args.output.is_none());
        assert!(args.idle_timeout.is_none());
        assert!(!args.overwrite);
        assert!(Cli::try_parse_from(["sensei", "record", "--source", "video"]).is_err());
        assert!(Cli::try_parse_from(["sensei", "record", "--duration", "0s"]).is_err());
    }
}
