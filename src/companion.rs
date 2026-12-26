//! Starts, stops and reports on the separately packaged desktop companion.
//!
//! The companion holds `<catalog>.desktop.lock` while it runs and records its
//! process ID in `<catalog>.desktop.pid`. The lock is the source of truth: a
//! PID is only signalled while the lock is held, so a stale file never stops
//! an unrelated process.
use crate::{
    cli::CompanionCommand,
    companion_ipc::{self as ipc, Action},
};
use anyhow::{Context, Result, bail, ensure};
use fs4::FileExt;
use std::{
    fs::{self, File},
    path::PathBuf,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

const STARTUP: Duration = Duration::from_secs(15);
const SHUTDOWN: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(100);

pub fn run(command: Option<CompanionCommand>) -> Result<()> {
    let companion = Companion::open()?;
    let default = if cfg!(target_os = "linux") {
        CompanionCommand::Show
    } else {
        CompanionCommand::Start
    };
    match command.unwrap_or(default) {
        CompanionCommand::Show => companion.action(Action::Show),
        CompanionCommand::Select { target } => companion.action(Action::Select(target)),
        CompanionCommand::Toggle => companion.action(Action::Toggle),
        CompanionCommand::Note => companion.action(Action::Note),
        CompanionCommand::Memory => companion.action(Action::Memory),
        CompanionCommand::Record => companion.action(Action::Record),
        CompanionCommand::Start => companion.start(),
        CompanionCommand::Stop => {
            if companion.stop()? {
                println!("Sensei companion stopped");
            } else {
                println!("Sensei companion is not running");
            }
            Ok(())
        }
        CompanionCommand::Restart => {
            companion.stop()?;
            companion.start()
        }
        // A companion replacing itself after an update. Skip it when
        // something else, such as `sensei update`, already restarted it.
        CompanionCommand::Replace { pid } => {
            if companion.running()? && companion.pid() == Some(pid) {
                companion.stop()?;
                companion.start()?;
            }
            Ok(())
        }
        CompanionCommand::Status => {
            if !companion.running()? {
                println!("Sensei companion stopped");
            } else if let Some(pid) = companion.pid() {
                println!("Sensei companion running (PID {pid})");
            } else {
                println!("Sensei companion running");
            }
            Ok(())
        }
        CompanionCommand::Install => crate::update::install_gui(),
    }
}

pub(crate) fn running() -> Result<bool> {
    Companion::open()?.running()
}

struct Companion {
    paths: ipc::Paths,
    lock: PathBuf,
    pid: PathBuf,
}

impl Companion {
    fn open() -> Result<Self> {
        let paths = ipc::Paths::discover()?;
        Ok(Self {
            lock: paths.sidecar(".desktop.lock"),
            pid: paths.sidecar(".desktop.pid"),
            paths,
        })
    }

    /// Whether a companion holds the instance lock.
    fn running(&self) -> Result<bool> {
        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&self.lock)?;
        match FileExt::try_lock(&file) {
            Ok(()) => {
                FileExt::unlock(&file)?;
                Ok(false)
            }
            Err(fs4::TryLockError::WouldBlock) => Ok(true),
            Err(e) => Err(e.into()),
        }
    }

    fn pid(&self) -> Option<u32> {
        fs::read_to_string(&self.pid).ok()?.trim().parse().ok()
    }

    fn start(&self) -> Result<()> {
        if self.running()? {
            match self.pid() {
                Some(pid) => println!("Sensei companion already running (PID {pid})"),
                None => println!("Sensei companion already running"),
            }
            return Ok(());
        }
        self.ensure_ready()?;
        match self.pid() {
            Some(pid) => println!("Sensei companion started (PID {pid})"),
            None => println!("Sensei companion started"),
        }
        Ok(())
    }

    fn ensure_ready(&self) -> Result<()> {
        let start = Instant::now();
        // Serialize cold launches across CLI processes, not the actions themselves.
        let startup = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(self.paths.sidecar(".desktop.start.lock"))?;
        loop {
            match FileExt::try_lock(&startup) {
                Ok(()) => break,
                Err(fs4::TryLockError::WouldBlock) => {
                    ensure!(
                        start.elapsed() < STARTUP,
                        "Another companion startup is still pending; no action was sent"
                    );
                    thread::sleep(POLL);
                }
                Err(e) => return Err(e.into()),
            }
        }
        let endpoint = self.paths.endpoint()?;
        let mut child = if self.running()? {
            None
        } else {
            Some(launch(&self.paths.catalog)?)
        };
        loop {
            if self.running()?
                && let Ok(stream) = std::os::unix::net::UnixStream::connect(&endpoint)
                && ipc::request(stream, Action::Ping).is_ok_and(|reply| reply == "ok")
            {
                return Ok(());
            }
            if let Some(child) = &mut child
                && let Some(status) = child.try_wait()?
            {
                // Another launch may have won the instance lock.
                ensure!(
                    self.running()?,
                    "Sensei companion exited during startup ({status})"
                );
            }
            ensure!(
                start.elapsed() < STARTUP,
                "Sensei companion command socket is not ready. Check `sensei companion status`; restart an older companion with `sensei companion restart`"
            );
            thread::sleep(POLL);
        }
    }

    fn action(&self, action: Action) -> Result<()> {
        self.ensure_ready()?;
        let stream = std::os::unix::net::UnixStream::connect(self.paths.endpoint()?)
            .context("Cannot connect to the companion; no action was sent")?;
        let reply = ipc::request(stream, action)
            .context("Companion action unconfirmed. It was not retried; check Sensei before invoking it again")?;
        match reply.as_str() {
            "ok" => println!("Sensei companion {} accepted", action.name()),
            "busy" => bail!("Recording control is busy; this command was not queued"),
            _ => bail!(
                "Companion action unconfirmed. It was not retried; check Sensei before invoking it again"
            ),
        }
        Ok(())
    }

    /// Stop a running companion. Returns false when none was running.
    fn stop(&self) -> Result<bool> {
        if !self.running()? {
            return Ok(false);
        }
        // A starting companion takes the lock just before it writes its PID.
        let start = Instant::now();
        let pid = loop {
            if !self.running()? {
                return Ok(true);
            }
            if let Some(pid) = self.pid() {
                break pid;
            }
            ensure!(
                start.elapsed() < Duration::from_secs(2),
                "This Sensei companion predates `sensei companion stop`. Quit it from its menu instead"
            );
            thread::sleep(POLL);
        };
        // Check the lock again right before signalling the recorded PID.
        if !self.running()? {
            return Ok(true);
        }
        terminate(pid)?;
        while self.running()? {
            ensure!(
                start.elapsed() < SHUTDOWN,
                "Sensei companion has not stopped yet. Check sensei companion status"
            );
            thread::sleep(POLL);
        }
        // A terminated companion cannot remove its own PID file.
        let _ = fs::remove_file(&self.pid);
        Ok(true)
    }
}

#[cfg(unix)]
fn terminate(pid: u32) -> Result<()> {
    let pid = libc::pid_t::try_from(pid).context("Invalid companion PID")?;
    // SAFETY: kill has no memory-safety requirements.
    if unsafe { libc::kill(pid, libc::SIGTERM) } != 0 {
        let error = std::io::Error::last_os_error();
        // The companion exited on its own in the meantime.
        if error.raw_os_error() != Some(libc::ESRCH) {
            return Err(error).context("Cannot stop the Sensei companion");
        }
    }
    Ok(())
}

#[cfg(not(unix))]
fn terminate(_: u32) -> Result<()> {
    bail!("Stopping the Sensei companion is not supported on this platform")
}

fn launch(catalog: &std::path::Path) -> Result<std::process::Child> {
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
    if !desktop.is_file() {
        bail!(
            "Sensei companion not found. On macOS run `sensei companion install`, or install sensei-desktop alongside the CLI."
        );
    }
    let mut command = Command::new(desktop);
    // Wait for the requested action so a cold toggle opens the window and
    // recording controls can run without opening one.
    #[cfg(target_os = "linux")]
    command.arg("--background");
    command.env("SENSEI_CATALOG", catalog);
    #[cfg(unix)]
    {
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        crate::process::pass_only_stdio(&mut command);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .context("Cannot launch the Sensei companion")
}

/// The app menu entry this version expects, with `/usr/bin/sensei` standing
/// in for the executable.
#[cfg(any(target_os = "linux", test))]
const LAUNCHER: &str = include_str!("../packaging/linux/com.iwonderdesigns.sensei.desktop");

/// Bring a user-local app menu entry in line with this version.
///
/// `install.sh --user` writes the entry, but `sensei update` replaces only the
/// executables, and an older CLI performs that update. Without this, an entry
/// from an earlier release keeps running a command that no longer exists.
/// Package installs ship their own entry and are left alone.
#[cfg(target_os = "linux")]
pub fn refresh_launcher() {
    let Ok(executable) = std::env::current_exe().and_then(fs::canonicalize) else {
        return;
    };
    let data = std::env::var_os("XDG_DATA_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|home| home.join(".local/share")));
    if let Some(data) = data {
        let launcher = data.join("applications/com.iwonderdesigns.sensei.desktop");
        let _ = migrate_launcher(&launcher, &executable, LAUNCHER);
    }
}

/// Rewrite `launcher` from `template` when it launches `executable` and is
/// out of date. Returns whether it was rewritten.
#[cfg(any(target_os = "linux", test))]
fn migrate_launcher(
    launcher: &std::path::Path,
    executable: &std::path::Path,
    template: &str,
) -> std::io::Result<bool> {
    let current = match fs::read_to_string(launcher) {
        Ok(current) => current,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(e),
    };
    // install.sh writes `Exec="<path>" <args>`. Leave any other entry alone.
    let Some(quoted) = current
        .lines()
        .find_map(|line| line.strip_prefix("Exec=\""))
        .and_then(|rest| rest.split_once('"'))
        .map(|(path, _)| path)
    else {
        return Ok(false);
    };
    if quoted.is_empty() || fs::canonicalize(quoted).ok().as_deref() != Some(executable) {
        return Ok(false);
    }
    let expected = template.replace("/usr/bin/sensei", &format!("\"{quoted}\""));
    if expected == current {
        return Ok(false);
    }
    let dir = launcher
        .parent()
        .ok_or_else(|| std::io::Error::other("Missing directory"))?;
    let mut staged = tempfile::NamedTempFile::new_in(dir)?;
    std::io::Write::write_all(&mut staged, expected.as_bytes())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        staged
            .as_file()
            .set_permissions(fs::Permissions::from_mode(0o644))?;
    }
    staged.persist(launcher).map_err(|e| e.error)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn migrates_an_old_user_launcher() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = fs::canonicalize(dir.path())?;
        let executable = root.join("sensei");
        fs::write(&executable, "")?;
        let launcher = root.join("launcher.desktop");
        let old = LAUNCHER
            .replace("/usr/bin/sensei companion", "/usr/bin/sensei tray")
            .replace("/usr/bin/sensei", &format!("\"{}\"", executable.display()));
        fs::write(&launcher, &old)?;

        assert!(migrate_launcher(&launcher, &executable, LAUNCHER)?);
        let migrated = fs::read_to_string(&launcher)?;
        let exec = format!("Exec=\"{}\" companion", executable.display());
        assert!(migrated.lines().any(|line| line == exec), "{migrated}");
        // Already current.
        assert!(!migrate_launcher(&launcher, &executable, LAUNCHER)?);
        Ok(())
    }

    #[test]
    fn leaves_other_launchers_alone() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = fs::canonicalize(dir.path())?;
        let executable = root.join("sensei");
        fs::write(&executable, "")?;
        let launcher = root.join("launcher.desktop");
        // Missing.
        assert!(!migrate_launcher(&launcher, &executable, LAUNCHER)?);
        // Another installation.
        let other = root.join("other");
        fs::write(&other, "")?;
        let entry = format!("[Desktop Entry]\nExec=\"{}\" tray\n", other.display());
        fs::write(&launcher, &entry)?;
        assert!(!migrate_launcher(&launcher, &executable, LAUNCHER)?);
        // Not written by install.sh.
        fs::write(&launcher, "[Desktop Entry]\nExec=sensei tray\n")?;
        assert!(!migrate_launcher(&launcher, &executable, LAUNCHER)?);
        assert_eq!(
            fs::read_to_string(&launcher)?,
            "[Desktop Entry]\nExec=sensei tray\n"
        );
        Ok(())
    }
}
