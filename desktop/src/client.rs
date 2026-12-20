use serde_json::{Value, json};
use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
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

pub fn call(path: &str, body: Value) -> Option<Value> {
    let mut cmd = Command::new(cli()?);
    let mut child = cmd
        .args(["server", "desktop"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let written = child
        .stdin
        .take()?
        .write_all(&serde_json::to_vec(&json!({"path":path,"body":body})).ok()?);
    let output = child.wait_with_output().ok()?;
    written.ok()?;
    if !output.status.success() {
        return None;
    }
    serde_json::from_slice(&output.stdout).ok()
}
