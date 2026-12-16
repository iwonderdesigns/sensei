//! Narrow stdin bridge for the separately packaged desktop app. Keep content
//! out of argv and reuse this executable's catalog discovery and startup lock.
use super::{Server, http, runtime};
use crate::{notes, process::Control};
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    io::{self, Read},
    time::Duration,
};

pub(super) fn run() -> Result<()> {
    let mut bytes = Vec::new();
    io::stdin().take(70_000).read_to_end(&mut bytes)?;
    let input: Value = serde_json::from_slice(&bytes)?;
    let path = input["path"].as_str().context("Missing operation")?;
    ensure!(
        matches!(
            path,
            "/v1/memory/add"
                | "/v1/notes"
                | "/v1/notes/destinations"
                | "/v1/recordings/start"
                | "/v1/recordings/stop"
                | "/v1/recordings/status"
                | "/v1/status"
        ),
        "Unknown operation"
    );
    let server = Server::open()?;
    if path == "/v1/status" {
        // Report a stopped server without starting one just to read its version.
        if server.idle()? {
            println!("{}", json!({"running":false}));
            return Ok(());
        }
    } else if path.ends_with("/status") {
        if server.idle()? {
            println!("{}", super::recordings::Recording::default().status());
            return Ok(());
        }
    } else {
        server.ensure_started()?;
    }
    let value = runtime()?.block_on(async {
        tokio::time::timeout(
            Duration::from_secs(120),
            http::call(&server, path, input["body"].clone()),
        )
        .await?
    })?;
    println!("{value}");
    Ok(())
}

pub(super) fn destinations(config: &notes::config::Config) -> Value {
    json!({"default":config.default,"ids":config.connections.keys().collect::<Vec<_>>()})
}

pub(super) fn create(body: Value) -> Result<Value> {
    #[derive(serde::Deserialize)]
    struct Note {
        destination: String,
        title: String,
        markdown: String,
    }
    let note: Note = serde_json::from_value(body)?;
    ensure!(
        !note.title.trim().is_empty() && !note.markdown.trim().is_empty(),
        "Missing title or note"
    );
    let config = notes::config::Config::open()?;
    let (id, connection) = config.select(Some(&note.destination))?;
    let connection = notes::adopt_keychain_token(id, connection.clone())?;
    let provider = notes::open(&connection, Control::default())?;
    let saved = provider.create(note.title.trim(), &note.markdown)?;
    Ok(json!({"id":saved.id}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn destination_list_excludes_settings() {
        let mut config = notes::config::Config::default();
        config.connections.insert(
            "work".into(),
            notes::config::Connection {
                provider: "notion".into(),
                settings: [("token".into(), "fixture".into())].into(),
            },
        );
        assert_eq!(destinations(&config), json!({"default":"","ids":["work"]}));
    }
}
