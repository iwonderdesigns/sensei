use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Command, Stdio},
};

#[test]
fn stdio_server_lists_memory_tools_without_loading_a_model() {
    let dir = tempfile::tempdir().unwrap();
    let mut server = Command::new(env!("CARGO_BIN_EXE_sensei"))
        .arg("mcp")
        .env("SENSEI_CATALOG", dir.path().join("sensei.db"))
        .env("FASTEMBED_CACHE_DIR", dir.path().join("models"))
        .env_remove("HF_HOME")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = server.stdin.take().unwrap();
    let mut output = BufReader::new(server.stdout.take().unwrap());

    let mut send = |message: Value| writeln!(input, "{message}").unwrap();
    let mut receive = || {
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        serde_json::from_str::<Value>(&line).unwrap()
    };

    send(json!({
        "jsonrpc": "2.0", "id": 1, "method": "initialize",
        "params": {
            "protocolVersion": "2025-11-25",
            "capabilities": {},
            "clientInfo": { "name": "sensei-test", "version": "1" }
        }
    }));
    let initialized = receive();
    assert_eq!(initialized["result"]["serverInfo"]["name"], "sensei");
    send(json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }));
    send(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }));
    let listed = receive();
    let mut tool_names: Vec<_> = listed["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    tool_names.sort_unstable();
    assert_eq!(
        tool_names,
        [
            "knowledge_search",
            "memory_add",
            "memory_delete",
            "memory_search",
            "memory_update"
        ]
    );

    send(json!({
        "jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": { "name": "memory_add", "arguments": { "text": "   " } }
    }));
    let invalid = receive();
    assert_eq!(invalid["result"]["isError"], true);
    assert!(!dir.path().join("models").exists());
    assert!(!dir.path().join("sensei.db.server.lock").exists());
    drop(input);
    assert!(server.wait().unwrap().success());
}

#[test]
fn concurrent_adapters_share_a_server_with_the_cli() {
    let dir = tempfile::tempdir().unwrap();
    let catalog = dir.path().join("sensei.db");
    let cli = |args: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_sensei"));
        cmd.env("SENSEI_CATALOG", &catalog).args(args);
        cmd
    };
    struct Stop(Command);
    impl Drop for Stop {
        fn drop(&mut self) {
            let _ = self.0.output();
        }
    }
    let _cleanup = Stop(cli(&["server", "stop"]));
    let barrier = std::sync::Barrier::new(2);
    let client = || {
        let mut adapter = cli(&["mcp"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut input = adapter.stdin.take().unwrap();
        let mut lines = BufReader::new(adapter.stdout.take().unwrap()).lines();
        let mut send = |v: Value| writeln!(input, "{v}").unwrap();
        send(
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
        );
        lines.next().unwrap().unwrap();
        send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
        barrier.wait();
        // A missing revision exercises the database without downloading a model.
        send(
            json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"memory_delete","arguments":{"id":1,"revision":1}}}),
        );
        let reply = lines.next().unwrap().unwrap();
        assert!(reply.contains("changed or deleted"), "{reply}");
        drop(input);
        assert!(adapter.wait().unwrap().success());
        let status = cli(&["server", "status"]).output().unwrap();
        assert!(status.status.success());
        String::from_utf8(status.stdout).unwrap()
    };
    let pid = std::thread::scope(|scope| {
        let a = scope.spawn(client);
        let b = scope.spawn(client);
        let first = a.join().unwrap();
        assert_eq!(first, b.join().unwrap());
        first
    });
    assert!(pid.contains("running"));
    let version = option_env!("SENSEI_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
    assert!(pid.contains(&format!("version {version})")), "{pid}");
    assert!(
        cli(&["memory", "index", "configure", "--interval", "30m"])
            .status()
            .unwrap()
            .success()
    );
    let info = cli(&["memory", "index", "status"]).output().unwrap();
    assert!(
        String::from_utf8(info.stdout)
            .unwrap()
            .contains("30 minutes")
    );
    assert_eq!(
        cli(&["server", "status"]).output().unwrap().stdout,
        pid.as_bytes()
    );
}
