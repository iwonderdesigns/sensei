use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
};

/// The Sensei CLI installed beside this companion.
fn cli() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name("sensei"))
}

/// Ask the CLI beside this companion, which an update has replaced, to
/// restart the companion. It stops this process, so it runs on its own.
pub fn replace_companion() -> bool {
    let Some(cli) = cli() else {
        return false;
    };
    let mut cmd = Command::new(cli);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    cmd.args(["companion", "replace", &std::process::id().to_string()])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .is_ok()
}

/// Stops a request, which can wait for the user to approve access elsewhere.
#[derive(Clone, Default)]
pub struct Cancel(Arc<Mutex<Canceling>>);

#[derive(Default)]
struct Canceling {
    canceled: bool,
    /// The request's process, until it is reaped and its ID can be reused.
    process: Option<u32>,
}

impl Cancel {
    /// Ask the CLI to stop. It cleans up before it exits.
    pub fn cancel(&self) {
        let mut state = self.0.lock().unwrap();
        state.canceled = true;
        if let Some(process) = state.process.take() {
            terminate(process);
        }
    }

    #[cfg(test)]
    pub fn is_canceled(&self) -> bool {
        self.0.lock().unwrap().canceled
    }

    fn started(&self, process: u32) {
        let mut state = self.0.lock().unwrap();
        if state.canceled {
            terminate(process);
        } else {
            state.process = Some(process);
        }
    }

    fn finished(&self) {
        self.0.lock().unwrap().process = None;
    }
}

fn terminate(process: u32) {
    #[cfg(unix)]
    if let Ok(process) = libc::pid_t::try_from(process) {
        // SAFETY: this signals a child that has not been reaped yet.
        unsafe { libc::kill(process, libc::SIGTERM) };
    }
    #[cfg(not(unix))]
    let _ = process;
}

pub fn call(path: &str, body: Value) -> Option<Value> {
    call_with(path, body, &Cancel::default())
}

pub fn call_with(path: &str, body: Value, cancel: &Cancel) -> Option<Value> {
    let mut cmd = Command::new(cli()?);
    let mut child = cmd
        .args(["server", "desktop"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    cancel.started(child.id());
    let written = child
        .stdin
        .take()?
        .write_all(&serde_json::to_vec(&json!({"path":path,"body":body})).ok()?);
    let mut output = Vec::new();
    let read = child.stdout.take()?.read_to_end(&mut output);
    // The process is done or ending. Forget it before its ID can be reused.
    cancel.finished();
    let status = child.wait().ok()?;
    written.ok()?;
    read.ok()?;
    if !status.success() {
        return None;
    }
    serde_json::from_slice(&output).ok()
}
