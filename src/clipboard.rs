//! Copies secrets without leaving them in clipboard history.

use anyhow::Result;
use arboard::Clipboard;

/// Copy a secret, asking clipboard history tools not to keep it.
pub(crate) fn copy_secret(clipboard: &mut Option<Clipboard>, text: &str) -> Result<()> {
    // On Linux the clipboard handle must stay alive to serve paste requests.
    let clipboard = match clipboard {
        Some(clipboard) => clipboard,
        None => clipboard.insert(Clipboard::new()?),
    };
    unrecorded(clipboard.set()).text(text)?;
    Ok(())
}

fn unrecorded(set: arboard::Set<'_>) -> arboard::Set<'_> {
    #[cfg(target_os = "macos")]
    return arboard::SetExtApple::exclude_from_history(set);
    #[cfg(target_os = "linux")]
    return arboard::SetExtLinux::exclude_from_history(set);
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    set
}

/// Copy a secret from a process that is about to exit.
pub(crate) fn leave_secret(text: &str) -> Result<()> {
    // Integration tests run a debug binary and must not replace the user's
    // clipboard. A release binary never writes a secret to a file here.
    if cfg!(debug_assertions)
        && let Some(path) = std::env::var_os("SENSEI_TEST_CLIPBOARD")
    {
        return Ok(std::fs::write(path, text)?);
    }
    #[cfg(target_os = "linux")]
    return linux::hand_over(text);
    #[cfg(not(target_os = "linux"))]
    copy_secret(&mut None, text)
}

/// Linux clipboards ask the process that copied for the text on every paste,
/// so another process has to outlive the one that read the secret.
#[cfg(target_os = "linux")]
pub(crate) mod linux {
    use super::unrecorded;
    use anyhow::{Context, Result, bail};
    use std::{
        io::{self, Read, Write},
        os::unix::process::CommandExt,
        process::{Command, Stdio},
        thread,
        time::{Duration, Instant},
    };
    use zeroize::Zeroizing;

    /// How long to watch for the holder failing to reach the clipboard.
    const STARTUP: Duration = Duration::from_millis(500);

    pub fn hand_over(text: &str) -> Result<()> {
        let mut command = Command::new(std::env::current_exe()?);
        // The secret goes through stdin, since arguments are visible to other
        // processes. The other streams must not keep the caller's pipes open.
        command
            .args(["server", "hold-clipboard"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // SAFETY: setsid is async-signal-safe and runs only in the child.
        unsafe {
            command.pre_exec(|| match libc::setsid() {
                -1 => Err(io::Error::last_os_error()),
                _ => Ok(()),
            });
        }
        let mut child = command.spawn().context("Cannot start the clipboard")?;
        child
            .stdin
            .take()
            .context("Missing clipboard input")?
            .write_all(text.as_bytes())?;
        let started = Instant::now();
        while started.elapsed() < STARTUP {
            match child.try_wait()? {
                // Something else was copied already.
                Some(status) if status.success() => return Ok(()),
                Some(_) => bail!("Cannot reach the clipboard"),
                None => thread::sleep(Duration::from_millis(20)),
            }
        }
        Ok(())
    }

    /// Serve the text on stdin until something else is copied.
    pub fn hold() -> Result<()> {
        let mut text = Zeroizing::new(String::new());
        io::stdin().read_to_string(&mut text)?;
        let mut clipboard = arboard::Clipboard::new()?;
        arboard::SetExtLinux::wait(unrecorded(clipboard.set())).text(text.as_str())?;
        Ok(())
    }
}
