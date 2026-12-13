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
    assert!(!captured(command("test.db", "run")).status.success());
    let other = captured(command("other.db", "status"));
    assert!(String::from_utf8(other.stdout).unwrap().contains("stopped"));
    let second = run("restart");
    assert_ne!(first, second);
    assert_eq!(second, run("status"));
    run("stop");
    assert!(run("status").contains("stopped"));
    run("stop");
}
