use std::process::Command;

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
        let output = command("test.db", action).output().unwrap();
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
            let _ = self.0.output();
        }
    }
    let _cleanup = Cleanup(command("test.db", "stop"));
    assert!(run("status").contains("stopped"));
    let first = run("restart");
    assert!(first.contains("running"));
    assert_eq!(first, run("status"));
    assert!(!command("test.db", "run").output().unwrap().status.success());
    let other = command("other.db", "status").output().unwrap();
    assert!(String::from_utf8(other.stdout).unwrap().contains("stopped"));
    let second = run("restart");
    assert_ne!(first, second);
    assert_eq!(second, run("status"));
    run("stop");
    assert!(run("status").contains("stopped"));
    run("stop");
}
