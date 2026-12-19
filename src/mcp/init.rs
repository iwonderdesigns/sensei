//! `sensei mcp init`: add the Sensei MCP server to agents' configuration.

use crate::{
    agent::presets::Search,
    cli::{McpCommand, McpScope},
};
use anyhow::{Context, Result, ensure};
use jsonc_parser::{
    ParseOptions,
    cst::{CstInputValue, CstObject, CstRootNode},
    json,
};
use std::{
    ffi::OsStr,
    fs,
    io::{self, IsTerminal},
    path::{Path, PathBuf},
};
use toml_edit::{Array, DocumentMut, Item, Table, value};

/// The name Sensei uses in each agent's configuration.
const SERVER: &str = "sensei-memory";

pub fn run(command: McpCommand) -> Result<()> {
    match command {
        McpCommand::Init {
            agents,
            scope,
            dry_run,
        } => init(agents, scope, dry_run),
    }
}

fn init(agents: Vec<String>, scope: Option<McpScope>, dry_run: bool) -> Result<()> {
    let root = std::env::current_dir().context("Cannot determine the project folder")?;
    let targets = if agents.is_empty() {
        choose_installed()?
    } else {
        resolve(&agents)?
    };
    let scope = match scope {
        Some(scope) => scope,
        None => choose_scope()?,
    };
    let home = home_dir().context("Cannot determine the home folder")?;
    // Render everything first so one bad file does not leave a partial install.
    let mut rendered = vec![];
    for target in targets {
        for (path, contents) in prepare(target, &root, &home, scope)? {
            rendered.push((target, path, contents));
        }
    }
    for (target, path, contents) in rendered {
        if dry_run {
            println!("{}\n{contents}", path.display());
        } else {
            write(&path, &contents)?;
            println!("Configured {} in {}", target.display, path.display());
        }
    }
    Ok(())
}

fn home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        home_dir_with_profile(std::env::var_os("USERPROFILE"))
    }
    #[cfg(not(windows))]
    {
        dirs::home_dir()
    }
}

#[cfg(any(windows, test))]
fn home_dir_with_profile(profile: Option<std::ffi::OsString>) -> Option<PathBuf> {
    // The Windows known-folder API ignores a redirected USERPROFILE.
    profile
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(dirs::home_dir)
}

fn claude_project_keys(config: &serde_json::Value, project: &Path) -> Vec<String> {
    config["projects"]
        .as_object()
        .into_iter()
        .flat_map(|projects| projects.keys())
        .filter(|key| project_matches(key, project))
        .cloned()
        .collect()
}

fn project_matches(configured: &str, project: &Path) -> bool {
    #[cfg(windows)]
    {
        // Resolving the path also expands 8.3 short names such as RUNNER~1,
        // which string normalization alone cannot match.
        let forms = |path: &Path| {
            let mut forms = vec![normalize_windows_project(&path.to_string_lossy())];
            if let Ok(resolved) = std::fs::canonicalize(path) {
                forms.push(normalize_windows_project(&resolved.to_string_lossy()));
            }
            forms
        };
        let project = forms(project);
        forms(Path::new(configured))
            .iter()
            .any(|form| project.contains(form))
    }
    #[cfg(not(windows))]
    {
        Path::new(configured) == project
    }
}

#[cfg(any(windows, test))]
fn normalize_windows_project(path: &str) -> String {
    // canonicalize() adds a verbatim prefix; client configs also use ordinary paths.
    let path = path.replace('\\', "/");
    let path = match path.strip_prefix("//?/UNC/") {
        Some(unc) => format!("//{unc}"),
        None => path.strip_prefix("//?/").unwrap_or(&path).to_owned(),
    };
    path.to_ascii_lowercase()
}

fn choose_scope() -> Result<McpScope> {
    ensure!(
        io::stdin().is_terminal() && io::stderr().is_terminal(),
        "Choose a configuration scope with --scope project or --scope global"
    );
    let selected = crate::tui::prompt::choose(
        "Where should Sensei MCP be configured?",
        &[
            "Project (this project only)".into(),
            "Global (all projects)".into(),
        ],
    )?;
    Ok(if selected == 0 {
        McpScope::Project
    } else {
        McpScope::Global
    })
}

fn prepare(
    target: &Target,
    root: &Path,
    home: &Path,
    scope: McpScope,
) -> Result<Vec<(PathBuf, String)>> {
    let project = root.join(target.path);
    let global = home.join(target.global_path);
    let mut paths = vec![project.clone()];
    if global != project {
        paths.push(global.clone());
    }
    if target.name == "opencode" {
        paths.extend([
            project.with_extension("jsonc"),
            global.with_extension("jsonc"),
        ]);
    }
    let mut found = false;
    let mut updates = vec![];
    for path in &paths {
        let entries = target.format.existing(path)?;
        found |= !entries.is_empty();
        let mut contents = if entries.iter().any(|entry| !entry.valid) {
            Some(target.format.render(path)?)
        } else {
            None
        };
        let local = if target.name == "claude" && path == &global {
            let config = read_json(path)?;
            claude_project_keys(&config, root)
                .into_iter()
                .flat_map(|key| json_entries(&config["projects"][&key]["mcpServers"], false))
                .collect()
        } else {
            vec![]
        };
        found |= !local.is_empty();
        if local.iter().any(|entry| !entry.valid) {
            contents = Some(render_claude_local(path, root, contents.as_deref())?);
        }
        if let Some(contents) = contents {
            updates.push((path.clone(), contents));
        } else if !entries.is_empty() || !local.is_empty() {
            println!(
                "{} already configured in {}",
                target.display,
                path.display()
            );
        }
    }
    if !found {
        let mut path = match scope {
            McpScope::Project => project,
            McpScope::Global => global,
        };
        if target.name == "opencode" && path.with_extension("jsonc").exists() {
            path.set_extension("jsonc");
        }
        updates.push((path.clone(), target.format.render(&path)?));
    }
    Ok(updates)
}

fn read_json(path: &Path) -> Result<serde_json::Value> {
    let text = read(path)?;
    let root = CstRootNode::parse(
        if text.trim().is_empty() { "{}" } else { &text },
        &ParseOptions::default(),
    )
    .with_context(|| format!("Cannot parse {}", path.display()))?;
    let config = root
        .to_serde_value()
        .with_context(|| format!("{} must contain a JSON object", path.display()))?;
    ensure!(
        config.is_object(),
        "{} must contain a JSON object",
        path.display()
    );
    Ok(config)
}

fn render_claude_local(path: &Path, project: &Path, contents: Option<&str>) -> Result<String> {
    let text = match contents {
        Some(contents) => contents.to_owned(),
        None => read(path)?,
    };
    let root = CstRootNode::parse(&text, &ParseOptions::default())
        .with_context(|| format!("Cannot parse {}", path.display()))?;
    let config = root
        .to_serde_value()
        .context("Claude configuration must be an object")?;
    for key in claude_project_keys(&config, project) {
        if !json_entries(&config["projects"][&key]["mcpServers"], false)
            .iter()
            .any(|entry| !entry.valid)
        {
            continue;
        }
        let servers = root
            .object_value()
            .and_then(|config| config.object_value("projects"))
            .and_then(|projects| projects.object_value(&key))
            .and_then(|project| project.object_value("mcpServers"))
            .context("Claude local MCP servers must be an object")?;
        merge_servers(
            &servers,
            json!({ "type": "stdio", "command": "sensei", "args": ["mcp"] }),
            false,
        )?;
    }
    Ok(with_newline(root.to_string()))
}

/// The agents `mcp init` can configure, in the order they are offered.
const TARGETS: &[Target] = &[
    Target {
        name: "codex",
        aliases: &[],
        display: "Codex",
        programs: &["codex"],
        home_markers: &[".codex"],
        path: ".codex/config.toml",
        global_path: ".codex/config.toml",
        format: Format::Codex,
    },
    Target {
        name: "factory",
        aliases: &["droid"],
        display: "Factory Droid",
        programs: &["droid"],
        home_markers: &[".factory"],
        path: ".factory/mcp.json",
        global_path: ".factory/mcp.json",
        format: Format::McpServers { include_type: true },
    },
    Target {
        name: "claude",
        aliases: &[],
        display: "Claude Code",
        programs: &["claude"],
        home_markers: &[".claude"],
        path: ".mcp.json",
        global_path: ".claude.json",
        format: Format::McpServers { include_type: true },
    },
    Target {
        name: "kiro",
        aliases: &[],
        display: "Kiro",
        programs: &["kiro", "kiro-cli"],
        home_markers: &[".kiro"],
        path: ".kiro/settings/mcp.json",
        global_path: ".kiro/settings/mcp.json",
        format: Format::McpServers {
            include_type: false,
        },
    },
    Target {
        name: "antigravity",
        aliases: &["antrigravity"],
        display: "Antigravity",
        programs: &["agy", "antigravity"],
        home_markers: &[".gemini/antigravity", ".gemini/config"],
        path: ".agents/mcp_config.json",
        global_path: ".gemini/config/mcp_config.json",
        format: Format::McpServers {
            include_type: false,
        },
    },
    Target {
        name: "opencode",
        aliases: &[],
        display: "OpenCode",
        programs: &["opencode"],
        home_markers: &[".config/opencode"],
        path: "opencode.json",
        global_path: ".config/opencode/opencode.json",
        format: Format::OpenCode,
    },
];

struct Target {
    name: &'static str,
    aliases: &'static [&'static str],
    display: &'static str,
    /// Programs that mean the agent is installed.
    programs: &'static [&'static str],
    /// Paths under the home folder that mean the agent is installed.
    home_markers: &'static [&'static str],
    /// Project-level configuration file.
    path: &'static str,
    /// Global configuration file, relative to the home folder.
    global_path: &'static str,
    format: Format,
}

impl Target {
    fn lookup(name: &str) -> Option<&'static Target> {
        let name = name.trim();
        TARGETS.iter().find(|target| {
            target.name.eq_ignore_ascii_case(name)
                || target
                    .aliases
                    .iter()
                    .any(|alias| alias.eq_ignore_ascii_case(name))
        })
    }

    fn is_installed(&self, search: &Search, home: Option<&Path>) -> bool {
        self.programs
            .iter()
            .any(|program| search.program(OsStr::new(program)).is_some())
            || home.is_some_and(|home| {
                self.home_markers
                    .iter()
                    .any(|marker| home.join(marker).exists())
            })
    }
}

/// How an agent stores MCP servers.
enum Format {
    /// A JSON file with an `mcpServers` object.
    McpServers { include_type: bool },
    /// OpenCode's `opencode.json`, with an `mcp` object.
    OpenCode,
    /// Codex's `config.toml`, with `[mcp_servers.NAME]` tables.
    Codex,
}

struct Existing {
    name: String,
    valid: bool,
}

fn sensei_command(command: &serde_json::Value) -> bool {
    match command {
        serde_json::Value::String(command) => command.to_lowercase().contains("sensei"),
        serde_json::Value::Array(command) => command.iter().any(sensei_command),
        _ => false,
    }
}

fn json_entries(servers: &serde_json::Value, opencode: bool) -> Vec<Existing> {
    let Some(servers) = servers.as_object() else {
        return vec![];
    };
    servers
        .iter()
        .filter_map(|(name, entry)| {
            if !sensei_command(&entry["command"]) {
                return None;
            }
            let command_valid = if opencode {
                entry["command"].as_array().is_some_and(|command| {
                    command.len() == 2
                        && command[0]
                            .as_str()
                            .is_some_and(|s| s.to_lowercase().contains("sensei"))
                        && command[1] == "mcp"
                }) && entry["type"] == "local"
            } else {
                entry["command"].is_string()
                    && entry["args"] == serde_json::json!(["mcp"])
                    && (entry.get("type").is_none() || entry["type"] == "stdio")
                    && entry.get("url").is_none()
            };
            Some(Existing {
                name: name.clone(),
                valid: command_valid && entry["enabled"] != false && entry["disabled"] != true,
            })
        })
        .collect()
}

impl Format {
    fn existing(&self, path: &Path) -> Result<Vec<Existing>> {
        let text = read(path)?;
        if text.trim().is_empty() {
            return Ok(vec![]);
        }
        if matches!(self, Self::Codex) {
            let document = text
                .parse::<DocumentMut>()
                .with_context(|| format!("Cannot parse {}", path.display()))?;
            return Ok(codex_entries(&document));
        }
        let config = read_json(path)?;
        Ok(match self {
            Self::OpenCode => {
                let mut entries = json_entries(&config["mcp"], true);
                entries.extend(json_entries(&config["mcp"]["servers"], true));
                entries
            }
            _ => json_entries(&config["mcpServers"], false),
        })
    }

    fn render(&self, path: &Path) -> Result<String> {
        match self {
            Self::McpServers { include_type } => {
                let entry = if *include_type {
                    json!({ "type": "stdio", "command": "sensei", "args": ["mcp"] })
                } else {
                    json!({ "command": "sensei", "args": ["mcp"] })
                };
                update_json(path, |object, _| {
                    let servers =
                        object
                            .object_value_or_create("mcpServers")
                            .with_context(|| {
                                format!("`mcpServers` in {} is not an object", path.display())
                            })?;
                    merge_servers(&servers, entry, false)?;
                    Ok(())
                })
            }
            Self::OpenCode => update_json(path, |object, is_new| {
                if is_new {
                    object.append("$schema", json!("https://opencode.ai/config.json"));
                }
                let mcp = object
                    .object_value_or_create("mcp")
                    .with_context(|| format!("`mcp` in {} is not an object", path.display()))?;
                // Some OpenCode configs group servers under `mcp.servers`;
                // follow the file's existing layout.
                let servers = match mcp.object_value("servers") {
                    Some(servers) => {
                        // Move an entry written at the top level by an older
                        // version of this command.
                        let entries = json_entries(&mcp.to_serde_value().unwrap_or_default(), true);
                        for entry in entries {
                            if let Some(misplaced) = mcp.get(&entry.name) {
                                if servers.get(&entry.name).is_none() {
                                    servers.append(
                                        &entry.name,
                                        input_value(
                                            misplaced.value().unwrap().to_serde_value().unwrap(),
                                        ),
                                    );
                                }
                                misplaced.remove();
                            }
                        }
                        servers
                    }
                    None => {
                        ensure!(
                            mcp.get("servers").is_none(),
                            "`mcp.servers` in {} is not an object",
                            path.display()
                        );
                        mcp
                    }
                };
                merge_servers(
                    &servers,
                    json!({ "type": "local", "command": ["sensei", "mcp"], "enabled": true }),
                    true,
                )?;
                Ok(())
            }),
            Self::Codex => render_codex(path),
        }
    }
}

fn merge_servers(servers: &CstObject, default: CstInputValue, opencode: bool) -> Result<()> {
    let entries = json_entries(&servers.to_serde_value().unwrap_or_default(), opencode);
    if entries.is_empty() {
        ensure!(
            servers.get(SERVER).is_none(),
            "`{SERVER}` is already used by another MCP server"
        );
        set(servers, SERVER, default);
        return Ok(());
    }
    for entry in entries.into_iter().filter(|entry| !entry.valid) {
        let object = servers
            .object_value(&entry.name)
            .expect("server entry is an object");
        if opencode {
            let command = object
                .get("command")
                .and_then(|p| p.value())
                .and_then(|v| v.to_serde_value())
                .unwrap_or_default();
            let executable = command
                .as_array()
                .and_then(|a| a.first())
                .and_then(|v| v.as_str())
                .filter(|s| s.to_lowercase().contains("sensei"))
                .unwrap_or("sensei");
            set(&object, "command", json!([executable, "mcp"]));
            set(&object, "type", json!("local"));
            set(&object, "enabled", json!(true));
        } else {
            let command = object
                .get("command")
                .and_then(|p| p.value())
                .and_then(|v| v.to_serde_value())
                .unwrap_or_default();
            if !command.is_string() {
                let executable = command
                    .as_array()
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_str())
                    .filter(|s| s.to_lowercase().contains("sensei"))
                    .unwrap_or("sensei");
                set(&object, "command", json!(executable));
            }
            set(&object, "args", json!(["mcp"]));
            if object.get("type").is_some() {
                set(&object, "type", json!("stdio"));
            }
            if let Some(url) = object.get("url") {
                url.remove();
            }
        }
        if object.get("enabled").is_some() {
            set(&object, "enabled", json!(true));
        }
        if object.get("disabled").is_some() {
            set(&object, "disabled", json!(false));
        }
    }
    Ok(())
}

fn input_value(value: serde_json::Value) -> CstInputValue {
    match value {
        serde_json::Value::Null => CstInputValue::Null,
        serde_json::Value::Bool(value) => CstInputValue::Bool(value),
        serde_json::Value::Number(value) => CstInputValue::Number(value.to_string()),
        serde_json::Value::String(value) => CstInputValue::String(value),
        serde_json::Value::Array(values) => {
            CstInputValue::Array(values.into_iter().map(input_value).collect())
        }
        serde_json::Value::Object(values) => CstInputValue::Object(
            values
                .into_iter()
                .map(|(key, value)| (key, input_value(value)))
                .collect(),
        ),
    }
}

fn resolve(names: &[String]) -> Result<Vec<&'static Target>> {
    let mut targets: Vec<&'static Target> = vec![];
    for name in names {
        let target = Target::lookup(name).with_context(|| {
            let supported: Vec<&str> = TARGETS.iter().map(|target| target.name).collect();
            format!(
                "Unknown agent {name:?}. Supported agents: {}",
                supported.join(", ")
            )
        })?;
        if !targets.iter().any(|existing| existing.name == target.name) {
            targets.push(target);
        }
    }
    Ok(targets)
}

/// Offer the installed agents, or explain how to choose without a terminal.
fn choose_installed() -> Result<Vec<&'static Target>> {
    let search = Search::system();
    let home = home_dir();
    let installed: Vec<&'static Target> = TARGETS
        .iter()
        .filter(|target| target.is_installed(&search, home.as_deref()))
        .collect();
    ensure!(
        !installed.is_empty(),
        "No supported agent is installed. Install Claude Code, Codex, Factory Droid, Kiro, Antigravity or OpenCode, or choose one with --agent."
    );
    let names: Vec<&str> = installed.iter().map(|target| target.name).collect();
    ensure!(
        io::stdin().is_terminal() && io::stderr().is_terminal(),
        "Select agents with --agent NAME (installed: {})",
        names.join(", ")
    );
    let labels: Vec<String> = installed
        .iter()
        .map(|target| format!("{:<16} {}", target.display, target.path))
        .collect();
    let selected = crate::tui::prompt::choose_many("Install Sensei MCP for", &labels)?;
    Ok(selected.into_iter().map(|index| installed[index]).collect())
}

fn set(object: &CstObject, name: &str, value: CstInputValue) {
    match object.get(name) {
        Some(property) => property.set_value(value),
        None => {
            object.append(name, value);
        }
    }
}

/// Merge into a JSON or JSONC file, keeping its comments and formatting.
fn update_json(path: &Path, update: impl FnOnce(&CstObject, bool) -> Result<()>) -> Result<String> {
    let text = read(path)?;
    let is_new = text.trim().is_empty();
    let root = CstRootNode::parse(if is_new { "{}" } else { &text }, &ParseOptions::default())
        .with_context(|| format!("Cannot parse {}", path.display()))?;
    let object = root
        .object_value_or_create()
        .with_context(|| format!("{} must contain a JSON object", path.display()))?;
    update(&object, is_new)?;
    Ok(with_newline(root.to_string()))
}

fn render_codex(path: &Path) -> Result<String> {
    let text = read(path)?;
    let mut document = if text.trim().is_empty() {
        DocumentMut::new()
    } else {
        text.parse::<DocumentMut>()
            .with_context(|| format!("Cannot parse {}", path.display()))?
    };
    let entries = codex_entries(&document);
    let servers = document
        .entry("mcp_servers")
        .or_insert_with(|| {
            // Only the child tables need headers.
            let mut table = Table::new();
            table.set_implicit(true);
            Item::Table(table)
        })
        .as_table_like_mut()
        .with_context(|| format!("`mcp_servers` in {} is not a table", path.display()))?;
    if entries.is_empty() {
        ensure!(
            !servers.contains_key(SERVER),
            "`{SERVER}` is already used by another MCP server"
        );
        let mut server = Table::new();
        server.insert("command", value("sensei"));
        server.insert("args", value(["mcp"].into_iter().collect::<Array>()));
        servers.insert(SERVER, Item::Table(server));
    } else {
        for entry in entries.into_iter().filter(|entry| !entry.valid) {
            let server = servers
                .get_mut(&entry.name)
                .and_then(Item::as_table_like_mut)
                .context("MCP server must be a table")?;
            server.insert("args", value(["mcp"].into_iter().collect::<Array>()));
            if server.contains_key("enabled") {
                server.insert("enabled", value(true));
            }
            server.remove("url");
            if server.contains_key("type") {
                server.insert("type", value("stdio"));
            }
        }
    }
    Ok(with_newline(document.to_string()))
}

fn codex_entries(document: &DocumentMut) -> Vec<Existing> {
    let Some(servers) = document.get("mcp_servers").and_then(Item::as_table_like) else {
        return vec![];
    };
    servers
        .iter()
        .filter_map(|(name, entry)| {
            let command = entry.get("command").and_then(Item::as_str)?;
            if !command.to_lowercase().contains("sensei") {
                return None;
            }
            let args_valid = entry
                .get("args")
                .and_then(Item::as_array)
                .is_some_and(|args| {
                    args.len() == 1 && args.get(0).and_then(toml_edit::Value::as_str) == Some("mcp")
                });
            Some(Existing {
                name: name.into(),
                valid: args_valid
                    && entry.get("enabled").and_then(Item::as_bool) != Some(false)
                    && entry.get("url").is_none()
                    && entry
                        .get("type")
                        .is_none_or(|item| item.as_str() == Some("stdio")),
            })
        })
        .collect()
}

fn read(path: &Path) -> Result<String> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(text),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(error) => Err(error).with_context(|| format!("Cannot read {}", path.display())),
    }
}

fn write(path: &Path, contents: &str) -> Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)
            .with_context(|| format!("Cannot create {}", folder.display()))?;
    }
    fs::write(path, contents).with_context(|| format!("Cannot write {}", path.display()))
}

fn with_newline(mut text: String) -> String {
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirected_profiles_take_precedence_and_empty_profiles_fall_back() {
        let home = PathBuf::from("redirected-profile");
        assert_eq!(
            home_dir_with_profile(Some(home.clone().into_os_string())),
            Some(home)
        );
        assert_eq!(home_dir_with_profile(None), dirs::home_dir());
        assert_eq!(
            home_dir_with_profile(Some(std::ffi::OsString::new())),
            dirs::home_dir()
        );
    }

    #[test]
    fn windows_project_normalization_handles_verbatim_disk_and_unc_paths() {
        for (configured, expected) in [
            (r"C:\Users\Alice\Project", "c:/users/alice/project"),
            (r"\\?\C:\Users\Alice\Project", "c:/users/alice/project"),
            ("C:/Users/Alice/Project", "c:/users/alice/project"),
            (r"\\server\share\Project", "//server/share/project"),
            (r"\\?\UNC\server\share\Project", "//server/share/project"),
            (r"\\?\C:\项目\Project", "c:/项目/project"),
        ] {
            assert_eq!(normalize_windows_project(configured), expected);
        }
        assert_ne!(
            normalize_windows_project(r"C:\Project"),
            normalize_windows_project(r"C:\Project-other")
        );
    }

    #[cfg(windows)]
    #[test]
    fn windows_project_lookup_matches_all_equivalent_keys_only() {
        let project = Path::new(r"C:\Users\Alice\Project");
        let config = serde_json::json!({"projects": {
            r"C:\Users\Alice\Project": {},
            r"\\?\C:\Users\Alice\Project": {},
            "c:/users/alice/project": {},
            r"C:\Users\Alice\Project-other": {}
        }});
        assert_eq!(claude_project_keys(&config, project).len(), 3);
        assert_eq!(
            claude_project_keys(&config, Path::new(r"\\?\C:\Users\Alice\Project")).len(),
            3
        );
        assert!(claude_project_keys(&config, Path::new(r"C:\Users\Bob\Project")).is_empty());
    }

    #[cfg(not(windows))]
    #[test]
    fn unix_project_lookup_preserves_case_and_literal_backslashes() {
        assert!(!project_matches(
            "/projects/Example",
            Path::new("/projects/example")
        ));
        assert!(!project_matches(
            r"/projects/a\b",
            Path::new("/projects/a/b")
        ));
        assert!(project_matches(
            "/projects/example",
            Path::new("/projects/example")
        ));
    }

    #[test]
    fn finds_agents_by_name_and_alias() {
        assert_eq!(Target::lookup(" Claude ").unwrap().name, "claude");
        assert_eq!(Target::lookup("DROID").unwrap().name, "factory");
        assert_eq!(Target::lookup("antrigravity").unwrap().name, "antigravity");
        assert!(Target::lookup("unknown").is_none());
    }

    #[test]
    fn new_configs_name_the_server_and_end_with_a_newline() {
        let dir = tempfile::tempdir().unwrap();
        for target in TARGETS {
            let text = target.format.render(&dir.path().join(target.path)).unwrap();
            assert!(text.contains(SERVER), "{}", target.name);
            assert!(text.ends_with('\n'), "{}", target.name);
        }
        let claude: serde_json::Value = serde_json::from_str(
            &Format::McpServers { include_type: true }
                .render(&dir.path().join("claude.json"))
                .unwrap(),
        )
        .unwrap();
        assert_eq!(claude["mcpServers"][SERVER]["type"], "stdio");
        assert_eq!(claude["mcpServers"][SERVER]["command"], "sensei");
        assert_eq!(
            claude["mcpServers"][SERVER]["args"],
            serde_json::json!(["mcp"])
        );
        let kiro: serde_json::Value = serde_json::from_str(
            &Format::McpServers {
                include_type: false,
            }
            .render(&dir.path().join("kiro.json"))
            .unwrap(),
        )
        .unwrap();
        assert!(kiro["mcpServers"][SERVER].get("type").is_none());
        let opencode: serde_json::Value = serde_json::from_str(
            &Format::OpenCode
                .render(&dir.path().join("oc.json"))
                .unwrap(),
        )
        .unwrap();
        assert_eq!(opencode["$schema"], "https://opencode.ai/config.json");
        assert_eq!(opencode["mcp"][SERVER]["type"], "local");
        assert_eq!(
            opencode["mcp"][SERVER]["command"],
            serde_json::json!(["sensei", "mcp"])
        );
        assert_eq!(opencode["mcp"][SERVER]["enabled"], true);
        let codex = Format::Codex
            .render(&dir.path().join("codex.toml"))
            .unwrap();
        assert!(codex.contains("[mcp_servers.sensei-memory]"), "{codex}");
        assert!(codex.contains("command = \"sensei\""), "{codex}");
        assert!(codex.contains("args = [\"mcp\"]"), "{codex}");
    }

    #[test]
    fn existing_json_keeps_comments_and_other_servers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("opencode.json");
        fs::write(
            &path,
            "{\n  // keep this\n  \"theme\": \"dark\",\n  \"mcp\": {\n    \"other\": { \"type\": \"local\", \"command\": [\"other\"] }\n  }\n}\n",
        )
        .unwrap();
        let text = Format::OpenCode.render(&path).unwrap();
        assert!(text.contains("// keep this"), "{text}");
        assert!(text.contains("\"theme\": \"dark\""), "{text}");
        assert!(text.contains("\"other\""), "{text}");
        assert!(text.contains("\"sensei-memory\""), "{text}");
        assert!(!text.contains("$schema"), "{text}");
        // Running again replaces the entry instead of duplicating it.
        fs::write(&path, &text).unwrap();
        let again = Format::OpenCode.render(&path).unwrap();
        assert_eq!(again.matches("\"sensei-memory\"").count(), 1, "{again}");
    }

    #[test]
    fn opencode_servers_follow_an_existing_servers_object() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("opencode.json");
        fs::write(
            &path,
            "{\n  \"mcp\": {\n    \"servers\": {\n      \"other\": { \"type\": \"local\", \"command\": [\"other\"] }\n    },\n    \"sensei-memory\": { \"type\": \"local\", \"command\": [\"sensei\", \"old\"] }\n  }\n}\n",
        )
        .unwrap();
        let text = Format::OpenCode.render(&path).unwrap();
        let config: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            config["mcp"]["servers"][SERVER]["command"],
            serde_json::json!(["sensei", "mcp"])
        );
        assert!(config["mcp"]["servers"].get("other").is_some(), "{text}");
        assert!(config["mcp"].get(SERVER).is_none(), "{text}");

        let invalid = dir.path().join("invalid.json");
        fs::write(&invalid, "{\"mcp\": {\"servers\": true}}").unwrap();
        assert!(Format::OpenCode.render(&invalid).is_err());
    }

    #[test]
    fn existing_codex_config_keeps_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(
            &path,
            "model = \"o3\"\n\n[mcp_servers.other]\ncommand = \"other\"\n",
        )
        .unwrap();
        let text = Format::Codex.render(&path).unwrap();
        assert!(text.contains("model = \"o3\""), "{text}");
        assert!(text.contains("[mcp_servers.other]"), "{text}");
        assert!(text.contains("[mcp_servers.sensei-memory]"), "{text}");
    }

    #[test]
    fn invalid_existing_files_are_not_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let json = dir.path().join("opencode.json");
        fs::write(&json, "not json").unwrap();
        assert!(Format::OpenCode.render(&json).is_err());
        assert_eq!(fs::read_to_string(&json).unwrap(), "not json");
        let toml = dir.path().join("config.toml");
        fs::write(&toml, "not toml =").unwrap();
        assert!(Format::Codex.render(&toml).is_err());
        assert_eq!(fs::read_to_string(&toml).unwrap(), "not toml =");
    }

    #[test]
    fn scope_paths_for_each_agent_are_correct() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        let home = dir.path().join("home");
        let globals = [
            ".codex/config.toml",
            ".factory/mcp.json",
            ".claude.json",
            ".kiro/settings/mcp.json",
            ".gemini/config/mcp_config.json",
            ".config/opencode/opencode.json",
        ];
        for (target, global) in TARGETS.iter().zip(globals) {
            let project = prepare(target, &root, &home, McpScope::Project).unwrap();
            assert_eq!(project[0].0, root.join(target.path));
            let updates = prepare(target, &root, &home, McpScope::Global).unwrap();
            assert_eq!(updates.len(), 1);
            assert_eq!(updates[0].0, home.join(global));
        }
    }

    #[test]
    fn valid_entries_in_either_scope_prevent_all_writes() {
        for target in TARGETS {
            for existing_scope in [McpScope::Project, McpScope::Global] {
                let dir = tempfile::tempdir().unwrap();
                let root = dir.path().join("project");
                let home = dir.path().join("home");
                let (path, contents) = prepare(target, &root, &home, existing_scope)
                    .unwrap()
                    .remove(0);
                let contents = contents
                    .replace(SERVER, "custom-name")
                    .replace("\"sensei\"", "\"/opt/bin/sensei\"");
                write(&path, &contents).unwrap();
                for scope in [McpScope::Project, McpScope::Global] {
                    assert!(
                        prepare(target, &root, &home, scope).unwrap().is_empty(),
                        "{} at {existing_scope:?}",
                        target.name
                    );
                }
                assert_eq!(read(&path).unwrap(), contents);
            }
        }
    }

    #[test]
    fn invalid_entries_are_repaired_in_their_existing_scope_under_their_names() {
        for target in TARGETS {
            for existing_scope in [McpScope::Project, McpScope::Global] {
                let dir = tempfile::tempdir().unwrap();
                let root = dir.path().join("project");
                let home = dir.path().join("home");
                let (path, contents) = prepare(target, &root, &home, existing_scope)
                    .unwrap()
                    .remove(0);
                let contents = contents
                    .replace(SERVER, "custom-name")
                    .replace("\"sensei\"", "\"/opt/bin/sensei\"")
                    .replace("\"mcp\"", "\"wrong\"")
                    .replace("\"wrong\":", "\"mcp\":");
                write(&path, &contents).unwrap();
                let updates = prepare(target, &root, &home, McpScope::Project).unwrap();
                assert_eq!(updates.len(), 1, "{}", target.name);
                assert_eq!(updates[0].0, path);
                assert!(updates[0].1.contains("custom-name"));
                assert!(updates[0].1.contains("/opt/bin/sensei"));
                assert!(!updates[0].1.contains(SERVER));
                write(&path, &updates[0].1).unwrap();
                assert!(
                    prepare(target, &root, &home, McpScope::Global)
                        .unwrap()
                        .is_empty(),
                    "{}",
                    target.name
                );
            }
        }
    }

    #[test]
    fn repairs_only_invalid_entries_and_keeps_extra_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        write(&path, r#"{
          // keep
          "mcpServers": {
            "correct": {"command": "/opt/sensei", "args": ["mcp"], "env": {"MODE": "custom"}},
            "broken": {"command": "/opt/sensei", "args": [], "type": "http", "disabled": true, "env": {"MODE": "custom"}},
            "unrelated": {"command": "other", "args": ["sensei"]}
          }
        }"#).unwrap();
        let contents = Format::McpServers { include_type: true }
            .render(&path)
            .unwrap();
        assert!(contents.contains("// keep"));
        assert!(contents.contains(
            r#""correct": {"command": "/opt/sensei", "args": ["mcp"], "env": {"MODE": "custom"}}"#
        ));
        write(&path, &contents).unwrap();
        let entries = Format::McpServers { include_type: true }
            .existing(&path)
            .unwrap();
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().all(|entry| entry.valid));
        assert!(!contents.contains(SERVER));
        assert_eq!(contents.matches("custom").count(), 2);
    }

    #[test]
    fn existing_jsonc_opencode_config_is_detected_and_used() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("project");
        let home = dir.path().join("home");
        let target = Target::lookup("opencode").unwrap();
        let path = home.join(".config/opencode/opencode.jsonc");
        write(
            &path,
            "{ // keep\n \"theme\": \"dark\", \"mcp\": {\"servers\": {}}}",
        )
        .unwrap();
        let updates = prepare(target, &root, &home, McpScope::Global).unwrap();
        assert_eq!(updates[0].0, path);
        write(&path, &updates[0].1).unwrap();
        assert!(
            prepare(target, &root, &home, McpScope::Project)
                .unwrap()
                .is_empty()
        );
    }
}
