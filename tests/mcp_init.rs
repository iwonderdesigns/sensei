use std::{
    path::Path,
    process::{Command, Stdio},
};

fn run(dir: &Path, args: &[&str]) -> std::process::Output {
    run_with_scope(dir, args, Some("project"))
}

fn run_with_scope(dir: &Path, args: &[&str], scope: Option<&str>) -> std::process::Output {
    let home = dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let mut command = Command::new(env!("CARGO_BIN_EXE_sensei"));
    command
        .args(["mcp", "init"])
        .args(args)
        .current_dir(dir)
        .env("HOME", &home)
        .env("USERPROFILE", &home);
    if let Some(scope) = scope {
        command.args(["--scope", scope]);
    }
    command.output().unwrap()
}

fn read(dir: &Path, path: &str) -> String {
    std::fs::read_to_string(dir.join(path)).unwrap()
}

#[test]
fn installs_project_level_config_for_each_agent() {
    let dir = tempfile::tempdir().unwrap();
    let output = run(
        dir.path(),
        &["--agent", "codex,factory,claude,kiro,antigravity,opencode"],
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let claude: serde_json::Value = serde_json::from_str(&read(dir.path(), ".mcp.json")).unwrap();
    assert_eq!(claude["mcpServers"]["sensei-memory"]["type"], "stdio");
    assert_eq!(claude["mcpServers"]["sensei-memory"]["command"], "sensei");
    assert_eq!(
        claude["mcpServers"]["sensei-memory"]["args"],
        serde_json::json!(["mcp"])
    );

    let factory: serde_json::Value =
        serde_json::from_str(&read(dir.path(), ".factory/mcp.json")).unwrap();
    assert_eq!(factory["mcpServers"]["sensei-memory"]["type"], "stdio");

    let kiro: serde_json::Value =
        serde_json::from_str(&read(dir.path(), ".kiro/settings/mcp.json")).unwrap();
    assert_eq!(kiro["mcpServers"]["sensei-memory"]["command"], "sensei");
    assert!(kiro["mcpServers"]["sensei-memory"].get("type").is_none());

    let antigravity: serde_json::Value =
        serde_json::from_str(&read(dir.path(), ".agents/mcp_config.json")).unwrap();
    assert_eq!(
        antigravity["mcpServers"]["sensei-memory"]["args"],
        serde_json::json!(["mcp"])
    );

    let opencode: serde_json::Value =
        serde_json::from_str(&read(dir.path(), "opencode.json")).unwrap();
    assert_eq!(opencode["$schema"], "https://opencode.ai/config.json");
    assert_eq!(opencode["mcp"]["sensei-memory"]["type"], "local");
    assert_eq!(
        opencode["mcp"]["sensei-memory"]["command"],
        serde_json::json!(["sensei", "mcp"])
    );
    assert_eq!(opencode["mcp"]["sensei-memory"]["enabled"], true);

    let codex = read(dir.path(), ".codex/config.toml");
    assert!(codex.contains("[mcp_servers.sensei-memory]"), "{codex}");
    assert!(codex.contains("command = \"sensei\""), "{codex}");
    assert!(codex.contains("args = [\"mcp\"]"), "{codex}");
}

#[test]
fn running_twice_preserves_the_entry_instead_of_duplicating_it() {
    let dir = tempfile::tempdir().unwrap();
    for _ in 0..2 {
        let output = run(dir.path(), &["--agent", "claude"]);
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let claude = read(dir.path(), ".mcp.json");
    assert_eq!(claude.matches("sensei-memory").count(), 1, "{claude}");
}

#[test]
fn existing_settings_and_comments_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("opencode.json"),
        "{\n  // keep this\n  \"theme\": \"dark\",\n  \"mcp\": {\n    \"other\": { \"type\": \"local\", \"command\": [\"other\"] }\n  }\n}\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.path().join(".codex")).unwrap();
    std::fs::write(
        dir.path().join(".codex/config.toml"),
        "model = \"o3\"\n\n[mcp_servers.other]\ncommand = \"other\"\n",
    )
    .unwrap();

    let output = run(dir.path(), &["--agent", "opencode,codex"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let opencode = read(dir.path(), "opencode.json");
    assert!(opencode.contains("// keep this"), "{opencode}");
    assert!(opencode.contains("\"theme\": \"dark\""), "{opencode}");
    assert!(opencode.contains("\"other\""), "{opencode}");
    assert!(opencode.contains("\"sensei-memory\""), "{opencode}");

    let codex = read(dir.path(), ".codex/config.toml");
    assert!(codex.contains("model = \"o3\""), "{codex}");
    assert!(codex.contains("[mcp_servers.other]"), "{codex}");
    assert!(codex.contains("[mcp_servers.sensei-memory]"), "{codex}");
}

#[test]
fn opencode_servers_follow_an_existing_servers_object() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("opencode.json"),
        "{\n  \"mcp\": {\n    \"servers\": {\n      \"other\": { \"type\": \"local\", \"command\": [\"other\"] }\n    },\n    \"sensei-memory\": { \"type\": \"local\", \"command\": [\"sensei\", \"old\"] }\n  }\n}\n",
    )
    .unwrap();
    let output = run(dir.path(), &["--agent", "opencode"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let config: serde_json::Value =
        serde_json::from_str(&read(dir.path(), "opencode.json")).unwrap();
    assert_eq!(
        config["mcp"]["servers"]["sensei-memory"]["command"],
        serde_json::json!(["sensei", "mcp"])
    );
    assert!(config["mcp"]["servers"].get("other").is_some());
    assert!(config["mcp"].get("sensei-memory").is_none());
}

#[test]
fn invalid_configs_are_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(".mcp.json"), "not json").unwrap();
    // The valid OpenCode config is rendered first, but nothing is written when
    // the later Claude config cannot be parsed.
    let output = run(dir.path(), &["--agent", "opencode,claude"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Cannot parse"));
    assert_eq!(read(dir.path(), ".mcp.json"), "not json");
    assert!(!dir.path().join("opencode.json").exists());
}

#[test]
fn unknown_agents_are_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let output = run(dir.path(), &["--agent", "unknown"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Unknown agent"), "{stderr}");
    assert!(stderr.contains("antigravity"), "{stderr}");
}

#[test]
fn without_a_terminal_it_asks_for_agent_names() {
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let claude = bin.join(format!("claude{}", std::env::consts::EXE_SUFFIX));
    std::fs::write(&claude, b"").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let output = Command::new(env!("CARGO_BIN_EXE_sensei"))
        .args(["mcp", "init"])
        .current_dir(dir.path())
        .env("PATH", &bin)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--agent"), "{stderr}");
    assert!(stderr.contains("claude"), "{stderr}");
}

#[test]
fn without_a_terminal_named_agents_require_a_scope() {
    let dir = tempfile::tempdir().unwrap();
    let output = run_with_scope(dir.path(), &["--agent", "claude"], None);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("--scope"));
    assert!(!dir.path().join(".mcp.json").exists());
}

#[test]
fn installs_global_config_for_each_agent() {
    let dir = tempfile::tempdir().unwrap();
    let output = run_with_scope(
        dir.path(),
        &["--agent", "codex,factory,claude,kiro,antigravity,opencode"],
        Some("global"),
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    for path in [
        ".codex/config.toml",
        ".factory/mcp.json",
        ".claude.json",
        ".kiro/settings/mcp.json",
        ".gemini/config/mcp_config.json",
        ".config/opencode/opencode.json",
    ] {
        assert!(
            read(&dir.path().join("home"), path).contains("sensei-memory"),
            "{path}"
        );
    }
    assert!(!dir.path().join(".mcp.json").exists());
    assert!(!dir.path().join(".codex").exists());
}

#[test]
fn correct_global_entry_with_a_custom_name_prevents_project_install() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("home")).unwrap();
    let existing = r#"{"mcpServers":{"Sensei":{"command":"/opt/sensei","args":["mcp"],"env":{"MODE":"custom"}}}}"#;
    std::fs::write(dir.path().join("home/.claude.json"), existing).unwrap();
    let output = run(dir.path(), &["--agent", "claude"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("already configured"));
    assert_eq!(read(dir.path(), "home/.claude.json"), existing);
    assert!(!dir.path().join(".mcp.json").exists());
}

#[test]
fn invalid_project_entry_is_repaired_even_when_global_scope_is_selected() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join(".mcp.json"),
        r#"{"mcpServers":{"custom":{"command":"/opt/sensei","args":[],"env":{"MODE":"custom"}}}}"#,
    )
    .unwrap();
    let output = run_with_scope(dir.path(), &["--agent", "claude"], Some("global"));
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let config: serde_json::Value = serde_json::from_str(&read(dir.path(), ".mcp.json")).unwrap();
    assert_eq!(config["mcpServers"]["custom"]["command"], "/opt/sensei");
    assert_eq!(
        config["mcpServers"]["custom"]["args"],
        serde_json::json!(["mcp"])
    );
    assert_eq!(config["mcpServers"]["custom"]["env"]["MODE"], "custom");
    assert_eq!(config["mcpServers"].as_object().unwrap().len(), 1);
    assert!(!dir.path().join("home/.claude.json").exists());
}

#[test]
fn dry_run_does_not_write_repairs_or_new_global_configs() {
    let dir = tempfile::tempdir().unwrap();
    let existing = r#"{"mcpServers":{"custom":{"command":"sensei","args":[]}}}"#;
    std::fs::write(dir.path().join(".mcp.json"), existing).unwrap();
    let output = run_with_scope(
        dir.path(),
        &["--agent", "claude,codex", "--dry-run"],
        Some("global"),
    );
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("custom") && stdout.contains("mcp"));
    assert!(stdout.contains(".codex/config.toml"));
    assert_eq!(read(dir.path(), ".mcp.json"), existing);
    assert!(!dir.path().join("home/.codex/config.toml").exists());
}

#[test]
fn claude_private_project_entries_are_detected_and_preserved() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("home")).unwrap();
    let project = dir.path().canonicalize().unwrap();
    let config = serde_json::json!({
        "projects": {
            project.to_string_lossy().as_ref(): {
                "mcpServers": {"private": {"command": "/opt/sensei", "args": ["mcp"]}}
            }
        }
    })
    .to_string();
    std::fs::write(dir.path().join("home/.claude.json"), &config).unwrap();
    let output = run(dir.path(), &["--agent", "claude"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(read(dir.path(), "home/.claude.json"), config);
    assert!(!dir.path().join(".mcp.json").exists());
}

#[test]
fn claude_global_and_private_repairs_are_combined_without_touching_other_projects() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("home")).unwrap();
    let project = dir.path().canonicalize().unwrap();
    let config = serde_json::json!({
        "mcpServers": {"global": {"command": "/opt/sensei", "args": []}},
        "projects": {
            project.to_string_lossy().as_ref(): {
                "mcpServers": {"private": {"command": "sensei", "args": []}}
            },
            "/another-project": {
                "mcpServers": {"private": {"command": "sensei", "args": ["unchanged"]}}
            }
        }
    });
    std::fs::write(dir.path().join("home/.claude.json"), config.to_string()).unwrap();
    let output = run(dir.path(), &["--agent", "claude"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let updated: serde_json::Value =
        serde_json::from_str(&read(dir.path(), "home/.claude.json")).unwrap();
    assert_eq!(
        updated["mcpServers"]["global"]["args"],
        serde_json::json!(["mcp"])
    );
    assert_eq!(
        updated["projects"][project.to_string_lossy().as_ref()]["mcpServers"]["private"]["args"],
        serde_json::json!(["mcp"])
    );
    assert_eq!(
        updated["projects"]["/another-project"],
        config["projects"]["/another-project"]
    );
    assert!(!dir.path().join(".mcp.json").exists());
}

#[cfg(windows)]
#[test]
fn windows_global_install_uses_userprofile_instead_of_home_or_known_folder() {
    let dir = tempfile::tempdir().unwrap();
    let profile = dir.path().join("profile");
    let home = dir.path().join("different-home");
    std::fs::create_dir_all(&profile).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_sensei"))
        .args(["mcp", "init", "--agent", "claude", "--scope", "global"])
        .current_dir(dir.path())
        .env("USERPROFILE", &profile)
        .env("HOME", &home)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(profile.join(".claude.json").exists());
    assert!(!home.join(".claude.json").exists());
    assert!(!dir.path().join(".mcp.json").exists());
}

#[cfg(windows)]
#[test]
fn windows_claude_project_aliases_keep_valid_entries_and_repair_invalid_entries() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("home")).unwrap();
    let canonical = dir
        .path()
        .canonicalize()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let plain = canonical.strip_prefix(r"\\?\").unwrap().to_owned();
    let alternate = plain.replace('\\', "/").to_ascii_uppercase();
    let other = format!("{plain}-other");
    let config = serde_json::json!({"projects": {
        &canonical: {"mcpServers": {"correct": {"command": "sensei", "args": ["mcp"], "env": {"MODE": "custom"}}}},
        &alternate: {"mcpServers": {"broken": {"command": "sensei", "args": []}}},
        &plain: {"mcpServers": {"other": {"command": "other"}}},
        &other: {"mcpServers": {"broken": {"command": "sensei", "args": []}}}
    }});
    std::fs::write(dir.path().join("home/.claude.json"), config.to_string()).unwrap();
    let output = run(dir.path(), &["--agent", "claude"]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let updated: serde_json::Value =
        serde_json::from_str(&read(dir.path(), "home/.claude.json")).unwrap();
    assert_eq!(
        updated["projects"][&canonical],
        config["projects"][&canonical]
    );
    assert_eq!(updated["projects"][&plain], config["projects"][&plain]);
    assert_eq!(updated["projects"][&other], config["projects"][&other]);
    assert_eq!(
        updated["projects"][&alternate]["mcpServers"]["broken"]["args"],
        serde_json::json!(["mcp"])
    );
    assert_eq!(updated["projects"].as_object().unwrap().len(), 4);
    assert!(!dir.path().join(".mcp.json").exists());
}
