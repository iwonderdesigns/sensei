//! Local background services, scoped to one catalog.
mod binary;
mod desktop;
mod http;
mod recordings;
mod transport;
use crate::catalog::{Catalog, knowledge};
use crate::cli::VERSION;
use anyhow::{Context, Result, ensure};
use fs4::FileExt;
use serde_json::Value;
use std::{
    fs::{self, File},
    path::PathBuf,
    process::{self, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Debug, clap::Subcommand)]
pub enum Command {
    /// Start the server in the background, unless one is already running
    Start,
    /// Show whether the server is running
    Status,
    /// Stop after the current source finishes
    Stop,
    /// Stop any running server and start a new one in the background
    Restart,
    /// Check the server-owned recording, or request that it stop
    Recording {
        #[arg(long)]
        stop: bool,
    },
    #[command(hide = true)]
    Desktop,
    /// Restart the server if this PID still serves; a server runs this when
    /// it finds its executable updated.
    #[command(hide = true)]
    Replace { pid: u32 },
    /// The background server process itself, as start and restart launch it.
    #[command(hide = true)]
    Serve,
}

struct Server {
    lock: File,
    pid: PathBuf,
}

impl Command {
    pub fn run(self) -> Result<()> {
        let server = Server::open()?;
        // Serialize explicit lifecycle changes with client auto-starts.
        let _gate = match self {
            Self::Start | Self::Stop | Self::Restart | Self::Replace { .. } => {
                Some(server.startup_lock()?)
            }
            _ => None,
        };
        match self {
            Self::Recording { stop } => {
                if server.idle()? {
                    println!("No server recording");
                    return Ok(());
                }
                let rt = runtime()?;
                let mut status =
                    rt.block_on(http::call(&server, "/v1/recordings/status", Value::Null))?;
                if stop && status["id"].is_string() {
                    status = rt.block_on(http::call(
                        &server,
                        "/v1/recordings/stop",
                        serde_json::json!({"id":status["id"]}),
                    ))?;
                }
                println!("{status}");
            }
            Self::Desktop => desktop::run()?,
            // Skip it when something else, such as `sensei update`, already
            // restarted the server.
            Self::Replace { pid } => {
                if !server.idle()? && server.pid() == Some(pid) {
                    server.stop()?;
                    server.launch()?;
                }
            }
            Self::Serve => server.serve()?,
            Self::Status | Self::Start | Self::Restart => {
                if matches!(self, Self::Restart) {
                    server.stop()?;
                }
                if !matches!(self, Self::Status) && server.idle()? {
                    server.launch()?;
                }
                if server.idle()? {
                    println!("Sensei server stopped");
                } else if let Some(pid) = server.pid() {
                    let status =
                        runtime()?.block_on(http::call(&server, "/v1/status", Value::Null))?;
                    ensure!(status["pid"] == pid, "Server identity changed");
                    let version = status["version"].as_str();
                    println!(
                        "Sensei server running (PID {pid}, version {})",
                        version.unwrap_or("unknown")
                    );
                    if let Some(message) = version_warning(version, VERSION) {
                        eprintln!("warning: {message}");
                    }
                } else {
                    println!("Sensei server starting");
                }
            }
            Self::Stop => {
                server.stop()?;
                println!("Sensei server stopped");
            }
        }
        Ok(())
    }
}

fn runtime() -> Result<tokio::runtime::Runtime> {
    Ok(tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?)
}

// git describe counts commits *after* a tag, unlike a SemVer prerelease.
fn version_key(raw: &str) -> Option<(semver::Version, u64)> {
    let raw = raw.strip_prefix('v').unwrap_or(raw);
    let (base, distance) = raw
        .rsplit_once("-g")
        .filter(|(_, hash)| !hash.is_empty() && hash.bytes().all(|b| b.is_ascii_hexdigit()))
        .and_then(|(prefix, _)| prefix.rsplit_once('-'))
        .and_then(|(tag, count)| Some((tag, count.parse().ok()?)))
        .unwrap_or((raw, 0));
    let mut version = semver::Version::parse(base).ok()?;
    version.build = semver::BuildMetadata::EMPTY;
    Some((version, distance))
}

fn version_warning(server: Option<&str>, client: &str) -> Option<String> {
    let reason = match server {
        None => "This server predates version reporting.".to_owned(),
        Some(version) => {
            if version_key(version)? >= version_key(client)? {
                return None;
            }
            format!("Server {version} is older than Sensei {client}.")
        }
    };
    Some(format!(
        "{reason} Run `sensei server restart` to update it."
    ))
}

/// Best-effort startup check. Never start a server just to check its version.
pub fn startup_warning() -> Option<&'static str> {
    static WARNING: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    WARNING
        .get_or_init(|| {
            let mut pid_path = Catalog::default_path().ok()?.into_os_string();
            pid_path.push(".server.pid");
            if !std::path::Path::new(&pid_path).exists() {
                return None;
            }
            let server = Server::open().ok()?;
            if server.idle().ok()? {
                return None;
            }
            let pid = server.pid()?;
            let status = runtime()
                .ok()?
                .block_on(async {
                    tokio::time::timeout(
                        Duration::from_millis(300),
                        http::call(&server, "/v1/status", Value::Null),
                    )
                    .await
                })
                .ok()?
                .ok()?;
            if status["pid"] != pid {
                return None;
            }
            version_warning(status["version"].as_str(), VERSION)
        })
        .as_deref()
}

pub(crate) fn running() -> Result<bool> {
    Ok(!Server::open()?.idle()?)
}

pub(crate) fn index(command: knowledge::Command, queued: bool) -> Result<knowledge::State> {
    let path = if matches!(command, knowledge::Command::Status) {
        "/v1/index/status"
    } else if queued {
        "/v1/index/queue"
    } else {
        "/v1/index/command"
    };
    runtime()?.block_on(request(path, serde_json::to_value(command)?))
}

pub(crate) async fn request<T: serde::de::DeserializeOwned>(path: &str, body: Value) -> Result<T> {
    let server = Server::open()?;
    // Establish readiness before sending anything. Never replay a mutation.
    tokio::task::spawn_blocking(|| Server::open()?.ensure_started()).await??;
    Ok(serde_json::from_value(
        http::call(&server, path, body).await?,
    )?)
}

impl Server {
    fn open() -> Result<Self> {
        let path = Catalog::default_path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let sidecar = |suffix: &str| {
            let mut name = path.as_os_str().to_owned();
            name.push(suffix);
            PathBuf::from(name)
        };
        Ok(Self {
            lock: File::options()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(sidecar(".server.lock"))?,
            pid: sidecar(".server.pid"),
        })
    }

    fn startup_lock(&self) -> Result<File> {
        let gate = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.pid.with_extension("startup"))?;
        FileExt::lock(&gate)?;
        Ok(gate)
    }

    fn ensure_started(&self) -> Result<()> {
        let _gate = self.startup_lock()?;
        if self.idle()? {
            self.launch()?;
        }
        let start = Instant::now();
        while self.pid().is_none() {
            ensure!(
                start.elapsed() < Duration::from_secs(30),
                "Server startup timed out"
            );
            thread::sleep(Duration::from_millis(50));
        }
        Ok(())
    }

    // The OS releases this lock on exit. Never signal a potentially stale PID.
    fn acquire(&self) -> Result<bool> {
        match FileExt::try_lock(&self.lock) {
            Ok(()) => Ok(true),
            Err(fs4::TryLockError::WouldBlock) => Ok(false),
            Err(e) => Err(e.into()),
        }
    }

    fn idle(&self) -> Result<bool> {
        if !self.acquire()? {
            return Ok(false);
        }
        FileExt::unlock(&self.lock)?;
        Ok(true)
    }

    fn pid(&self) -> Option<u32> {
        fs::read_to_string(&self.pid).ok()?.parse().ok()
    }

    fn serve(&self) -> Result<()> {
        ensure!(self.acquire()?, "Sensei server already running");
        if self.pid.try_exists()? {
            fs::remove_file(&self.pid)?;
        }
        let interrupted = Arc::new(AtomicBool::new(false));
        let signal = interrupted.clone();
        ctrlc::set_handler(move || signal.store(true, Ordering::Release))?;
        let result = runtime()?.block_on(http::serve(self, interrupted));
        let _ = fs::remove_file(&self.pid);
        result
    }

    fn stop(&self) -> Result<()> {
        if self.idle()? {
            return Ok(());
        }
        let start = Instant::now();
        while self.pid().is_none() {
            if self.idle()? {
                return Ok(());
            }
            ensure!(
                start.elapsed() < Duration::from_secs(30),
                "Server still starting"
            );
            thread::sleep(Duration::from_millis(100));
        }
        runtime()?.block_on(http::call(self, "/v1/server/stop", Value::Null))?;
        while !self.idle()? {
            ensure!(
                start.elapsed() < Duration::from_secs(30),
                "Server has not stopped yet. Check sensei server status"
            );
            thread::sleep(Duration::from_millis(100));
        }
        Ok(())
    }

    fn launch(&self) -> Result<()> {
        let mut child = detached(&std::env::current_exe()?, &["server", "serve"])
            .context("Cannot launch server")?;
        let start = Instant::now();
        loop {
            ensure!(
                child.try_wait()?.is_none(),
                "Server exited during startup. Run sensei server serve for details"
            );
            if self.pid() == Some(child.id()) && !self.idle()? {
                // The adapter may outlive a server stopped by another client.
                thread::spawn(move || {
                    let _ = child.wait();
                });
                return Ok(());
            }
            ensure!(
                start.elapsed() < Duration::from_secs(30),
                "Server startup still pending. Check sensei server status"
            );
            thread::sleep(Duration::from_millis(100));
        }
    }
}

/// Start `exe` in the background, in its own process group, with no stdio.
fn detached(exe: &std::path::Path, args: &[&str]) -> Result<process::Child> {
    let mut cmd = process::Command::new(exe);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
        crate::process::pass_only_stdio(&mut cmd);
    }
    #[cfg(windows)]
    {
        prevent_stdio_inheritance()?;
        std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x00000008 | 0x00000200);
    }
    Ok(cmd
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?)
}

// Windows can pass inheritable handles to a child even when its own stdio
// points at NUL. A duplicate of a launcher's output pipe prevents the
// caller of "server restart" from seeing EOF until the daemon exits.
#[cfg(windows)]
fn prevent_stdio_inheritance() -> std::io::Result<()> {
    use std::{io, os::windows::io::AsRawHandle};
    use windows_sys::Win32::Foundation::{
        ERROR_INVALID_HANDLE, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE, SetHandleInformation,
    };
    for handle in [
        io::stdin().as_raw_handle(),
        io::stdout().as_raw_handle(),
        io::stderr().as_raw_handle(),
    ] {
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            continue;
        }
        // SAFETY: These are borrowed standard handles. Only the inheritance
        // flag is changed. Detached processes may have no console handles.
        if unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) } == 0 {
            let error = io::Error::last_os_error();
            if error.raw_os_error() != Some(ERROR_INVALID_HANDLE as i32) {
                return Err(error);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod version_tests {
    use super::version_warning;

    #[test]
    fn warns_for_older_and_legacy_servers() {
        assert!(version_warning(Some("v0.10.0"), "v0.10.0-3-gabc").is_some());
        assert!(version_warning(Some("v0.10.0-3-gabc"), "v0.10.0").is_none());
        for version in [None, Some("v0.9.9"), Some("0.10.0-rc.1")] {
            assert!(
                version_warning(version, "v0.10.0")
                    .unwrap()
                    .contains("sensei server restart")
            );
        }
        for version in ["0.10.0", "v0.10.0+build", "v0.11.0", "unknown"] {
            assert!(version_warning(Some(version), "v0.10.0").is_none());
        }
    }
}
