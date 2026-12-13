use serde_json::{Value, json};
use std::{
    io::Write,
    process::{Command, Stdio},
};

pub fn call(path: &str, body: Value) -> Option<Value> {
    let executable = std::env::current_exe()
        .ok()?
        .with_file_name(if cfg!(windows) {
            "sensei.exe"
        } else {
            "sensei"
        });
    let mut cmd = Command::new(executable);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x08000000);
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
