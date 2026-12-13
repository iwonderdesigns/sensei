//! Local background services, scoped to one catalog.
mod desktop;
mod http;
mod recordings;
mod transport;
use crate::catalog::{Catalog, knowledge};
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
    /// Run scheduled services in the foreground
    Run,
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
            Self::Stop | Self::Restart => Some(server.startup_lock()?),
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
            Self::Run => server.serve()?,
            Self::Status => {
                if server.idle()? {
                    println!("Sensei server stopped");
                } else if let Some(pid) = server.pid() {
                    let status =
                        runtime()?.block_on(http::call(&server, "/v1/status", Value::Null))?;
                    ensure!(status["pid"] == pid, "Server identity changed");
                    println!("Sensei server running (PID {pid})");
                } else {
                    println!("Sensei server starting");
                }
            }
            Self::Stop => {
                server.stop()?;
                println!("Sensei server stopped");
            }
            Self::Restart => {
                server.stop()?;
                server.launch()?;
                println!(
                    "Sensei server running (PID {})",
                    server.pid().context("Server stopped")?
                );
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
        let mut cmd = process::Command::new(std::env::current_exe()?);
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        #[cfg(windows)]
        {
            prevent_stdio_inheritance()?;
            std::os::windows::process::CommandExt::creation_flags(
                &mut cmd,
                0x00000008 | 0x00000200,
            );
        }
        let mut child = cmd
            .args(["server", "run"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("Cannot launch server")?;
        let start = Instant::now();
        loop {
            ensure!(
                child.try_wait()?.is_none(),
                "Server exited during startup. Run sensei server run for details"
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
