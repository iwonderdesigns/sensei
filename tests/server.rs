use std::{
    process::{Command, Output},
    time::Duration,
};

// Check that callers capturing stdout see EOF while the server is still alive.
fn captured(mut command: Command) -> Output {
    let label = format!("{command:?}");
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(command.output());
    });
    rx.recv_timeout(Duration::from_secs(70))
        .unwrap_or_else(|e| panic!("{label} failed to return: {e}"))
        .unwrap()
}

#[test]
fn server_lifecycle_is_scoped_to_the_catalog() {
    let dir = tempfile::tempdir().unwrap();
    let command = |catalog: &str, action: &str| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sensei"));
        cmd.env("SENSEI_CATALOG", dir.path().join(catalog))
            .args(["server", action]);
        cmd
    };
    let run = |action| {
        let output = captured(command("test.db", action));
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    };
    struct Cleanup(Command);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = self
                .0
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
    }
    let _cleanup = Cleanup(command("test.db", "stop"));
    assert!(run("status").contains("stopped"));
    let first = run("restart");
    assert!(first.contains("running"));
    assert_eq!(first, run("status"));
    // Start leaves a running server alone, and a second one cannot serve.
    assert_eq!(first, run("start"));
    assert!(!captured(command("test.db", "serve")).status.success());
    let other = captured(command("other.db", "status"));
    assert!(String::from_utf8(other.stdout).unwrap().contains("stopped"));
    let second = run("restart");
    assert_ne!(first, second);
    assert_eq!(second, run("status"));
    run("stop");
    assert!(run("status").contains("stopped"));
    let started = run("start");
    assert!(started.contains("running"));
    assert_ne!(second, started);
    run("stop");
    assert!(run("status").contains("stopped"));
    run("stop");
}

#[test]
fn desktop_bridge_limits_operations_and_probes_without_startup() {
    use std::{io::Write, process::Stdio};
    let dir = tempfile::tempdir().unwrap();
    let cli = || {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sensei"));
        cmd.env("SENSEI_CATALOG", dir.path().join("test.db"))
            .arg("server");
        cmd
    };
    let bridge = |path: &str| {
        let mut child = cli()
            .arg("desktop")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        write!(
            child.stdin.take().unwrap(),
            "{}",
            serde_json::json!({"path":path,"body":{}})
        )
        .unwrap();
        let output = child.wait_with_output().unwrap();
        output
            .status
            .success()
            .then(|| serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap())
    };
    let idle = bridge("/v1/recordings/status").unwrap();
    assert_eq!(idle["state"], "idle");
    assert_eq!(idle["available"], sensei::backend::available());
    assert!(
        String::from_utf8(cli().arg("status").output().unwrap().stdout)
            .unwrap()
            .contains("stopped")
    );
    let notes = bridge("/v1/notes/destinations");
    let blocked = bridge("/v1/server/stop");
    let status = bridge("/v1/recordings/status");
    let invalid = bridge("/v1/recordings/start");
    let stopped = cli().arg("stop").output().unwrap();
    assert!(stopped.status.success());
    assert_eq!(notes.unwrap()["ids"], serde_json::json!([]));
    assert!(blocked.is_none());
    assert!(invalid.is_none());
    let status = status.unwrap();
    assert_eq!(status["state"], "idle");
    assert_eq!(status["available"], idle["available"]);

    // Ambient panel reads never start the server and expose no memory text.
    let recent = cli().args(["panel", "recent"]).output().unwrap();
    assert!(recent.status.success());
    let recent: serde_json::Value = serde_json::from_slice(&recent.stdout).unwrap();
    assert_eq!(recent["recordings"], serde_json::json!([]));
    assert_eq!(recent["memories"]["count"], 0);
    let panel_notes = cli().args(["panel", "notes"]).output().unwrap();
    assert!(panel_notes.status.success());
    let panel_notes: serde_json::Value = serde_json::from_slice(&panel_notes.stdout).unwrap();
    assert_eq!(panel_notes["configured"], false);
    let status = String::from_utf8(cli().arg("status").output().unwrap().stdout).unwrap();
    assert!(status.contains("stopped"), "{status}");
}

#[cfg(unix)]
#[test]
fn server_replaces_itself_after_its_executable_is_updated() {
    let dir = tempfile::tempdir().unwrap();
    let exe = dir.path().join("sensei");
    std::fs::copy(env!("CARGO_BIN_EXE_sensei"), &exe).unwrap();
    let command = |args: &[&str]| {
        let mut cmd = Command::new(&exe);
        cmd.env("SENSEI_CATALOG", dir.path().join("test.db"))
            .arg("server")
            .args(args);
        cmd
    };
    let pid = || {
        let output = captured(command(&["status"]));
        let stdout = String::from_utf8(output.stdout).unwrap();
        let rest = stdout.split_once("(PID ")?.1;
        rest.split(|c: char| !c.is_ascii_digit())
            .next()?
            .parse::<u32>()
            .ok()
    };
    struct Cleanup(Command);
    impl Drop for Cleanup {
        fn drop(&mut self) {
            let _ = self
                .0
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        }
    }
    let _cleanup = Cleanup(command(&["stop"]));
    assert!(captured(command(&["start"])).status.success());
    let first = pid().expect("server running");

    // Another PID means something else already replaced the server.
    let other = (first + 1).to_string();
    assert!(captured(command(&["replace", &other])).status.success());
    assert_eq!(pid(), Some(first));

    // Install an update the way installers do: write it aside, then rename it in.
    let staged = dir.path().join("sensei.staged");
    std::fs::copy(env!("CARGO_BIN_EXE_sensei"), &staged).unwrap();
    std::fs::rename(&staged, &exe).unwrap();
    let start = std::time::Instant::now();
    let replaced = loop {
        match pid() {
            Some(pid) if pid != first => break pid,
            _ => {}
        }
        assert!(
            start.elapsed() < Duration::from_secs(40),
            "server did not replace itself"
        );
        std::thread::sleep(Duration::from_millis(250));
    };
    // The new server watches the new file, so it stays put.
    std::thread::sleep(Duration::from_secs(12));
    assert_eq!(pid(), Some(replaced));
}

// A launcher can hold descriptors its own parent leaked to it, such as another
// process's pipe. The long-lived server must not keep them open.
#[cfg(unix)]
#[test]
fn server_does_not_keep_descriptors_its_launcher_inherited() {
    use std::{fs::File, io::Read, os::fd::FromRawFd};
    let dir = tempfile::tempdir().unwrap();
    let command = |action: &str| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sensei"));
        cmd.env("SENSEI_CATALOG", dir.path().join("test.db"))
            .args(["server", action]);
        cmd
    };
    let _cleanup = Stop(command("stop"));
    let mut fds = [0; 2];
    // SAFETY: pipe writes two descriptors into the array. Neither is close-on-exec.
    assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
    // SAFETY: each descriptor is owned once, by these files.
    let (mut read, write) = unsafe { (File::from_raw_fd(fds[0]), File::from_raw_fd(fds[1])) };
    let mut start = command("start");
    start.stdout(std::process::Stdio::null());
    assert!(start.status().unwrap().success());
    drop(write);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || tx.send(read.read(&mut [0; 1]).unwrap()));
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(10)),
        Ok(0),
        "the server kept the leaked pipe open"
    );
}

#[cfg(unix)]
struct Stop(Command);
#[cfg(unix)]
impl Drop for Stop {
    fn drop(&mut self) {
        let _ = self
            .0
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}
