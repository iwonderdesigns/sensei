//! Narrow read-only data for ambient desktop surfaces such as the Omarchy
//! bar widget. Nothing here starts the server or exposes memory text, note
//! bodies, credentials, or recording paths.
use super::{Server, http, runtime};
use crate::{
    catalog::{Catalog, MemoryOverview},
    companion_ipc::{Selection, fingerprint},
    notes,
    server::recordings::Recording,
};
use anyhow::Result;
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    time::Duration,
};

const RECENT_LIMIT: usize = 5;
const TEXT_LIMIT: usize = 160;

#[derive(Clone, Copy, Debug, PartialEq, Eq, clap::Subcommand)]
pub enum PanelCommand {
    /// Stream recording state as JSON lines, without starting the server
    Status,
    /// Recent recordings and safe aggregate memory metadata
    Recent,
    /// Recent titles from the default notes destination
    Notes,
}

pub(super) fn run(server: &Server, command: PanelCommand) -> Result<()> {
    match command {
        PanelCommand::Status => stream(server),
        PanelCommand::Recent => print(&recent_local_default()?),
        PanelCommand::Notes => print(&recent_notes()),
    }
}

fn print(value: &Value) -> Result<()> {
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    match write_json_line(&mut out, value) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => Ok(result?),
    }
}

fn write_json_line(out: &mut impl Write, value: &Value) -> io::Result<()> {
    serde_json::to_writer(&mut *out, value).map_err(io::Error::other)?;
    out.write_all(b"\n")?;
    out.flush()
}

/// Replace control characters and bound text before it crosses into a shell
/// process. QML still renders it as plain text.
fn bounded(value: &str, limit: usize) -> String {
    let mut chars = value
        .chars()
        .map(|ch| if ch.is_control() { ' ' } else { ch });
    let mut result: String = chars.by_ref().take(limit).collect();
    if chars.next().is_some() {
        result.push('…');
    }
    result.trim().to_owned()
}

fn recent_local_default() -> Result<Value> {
    if !Catalog::default_path()?.try_exists()? {
        return Ok(empty_local());
    }
    recent_local(&Catalog::open_default()?)
}

fn empty_local() -> Value {
    json!({"recordings": [], "memories": {"count": 0, "updated_at": null}})
}

fn recent_local(catalog: &Catalog) -> Result<Value> {
    let mut recordings = Vec::new();
    for recording in catalog.recent(RECENT_LIMIT)? {
        recordings.push(json!({
            "id": recording.id,
            "target": Selection::Recording(recording.id).to_string(),
            "name": bounded(&super::desktop::name(&recording), TEXT_LIMIT),
            "date": bounded(&recording.recorded_at, 64),
            "duration": if recording.duration.is_finite() { recording.duration } else { 0.0 },
            "status": bounded(&recording.status, 32),
            "missing": !recording.path.exists(),
            "transcript": catalog.has_transcript(recording.id)?,
            "summary": catalog.has_summary(recording.id)?,
        }));
    }
    let MemoryOverview { count, updated_at } = catalog.memory_overview()?;
    Ok(json!({
        "recordings": recordings,
        "memories": {
            "count": count,
            "updated_at": updated_at.as_deref().map(|date| bounded(date, 64)),
        }
    }))
}

fn recent_notes() -> Value {
    match load_notes() {
        Ok(value) => value,
        // An error after discovering a connection is not the same as notes
        // being unconfigured. Show "unavailable" rather than a setup prompt.
        Err(_) => json!({
            "configured": true,
            "notes": [],
            "error": "Recent notes are unavailable",
        }),
    }
}

fn load_notes() -> Result<Value> {
    if !Catalog::default_path()?.try_exists()? {
        return Ok(json!({"configured": false, "notes": []}));
    }
    let config = notes::config::Config::open()?;
    if config.connections.is_empty() {
        return Ok(json!({"configured": false, "notes": []}));
    }
    let (destination, connection) = config.select(None)?;
    let connection = notes::adopt_keychain_token(destination, connection.clone())?;
    let provider = notes::open(&connection, crate::process::Control::default())?;
    Ok(notes_value(destination, provider.list()?))
}

fn notes_value(destination: &str, mut notes: Vec<notes::provider::Summary>) -> Value {
    notes.sort_by(|a, b| {
        let a = a.updated.as_ref().or(a.created.as_ref());
        let b = b.updated.as_ref().or(b.created.as_ref());
        b.cmp(&a)
    });
    let notes: Vec<Value> = notes
        .iter()
        .take(RECENT_LIMIT)
        .map(|note| {
            json!({
                "target": Selection::Note {
                    destination: fingerprint(destination),
                    id: fingerprint(&note.id),
                }.to_string(),
                "title": bounded(&note.title, TEXT_LIMIT),
                "date": note.updated.as_ref().or(note.created.as_ref()).map(|date| date.to_rfc3339()),
            })
        })
        .collect();
    json!({
        "configured": true,
        "destination": bounded(destination, 80),
        "notes": notes,
    })
}

/// Emit only material changes. Elapsed seconds are deliberately omitted from
/// the comparison; the widget advances its own clock while recording.
fn stream(server: &Server) -> Result<()> {
    let runtime = runtime()?;
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    let mut previous: Option<Value> = None;
    loop {
        let status = status(server, &runtime);
        let material = material_status(&status);
        if previous.as_ref() != Some(&material) {
            if let Err(error) = write_json_line(&mut out, &status) {
                if error.kind() == io::ErrorKind::BrokenPipe {
                    return Ok(());
                }
                return Err(error.into());
            }
            previous = Some(material);
        }
        let delay = match status["state"].as_str() {
            Some("starting" | "finalizing") => Duration::from_millis(500),
            Some("recording") => Duration::from_secs(1),
            _ => Duration::from_secs(2),
        };
        std::thread::sleep(delay);
    }
}

fn material_status(status: &Value) -> Value {
    let mut material = status.clone();
    if let Some(object) = material.as_object_mut() {
        object.remove("seconds");
    }
    material
}

fn status(server: &Server, runtime: &tokio::runtime::Runtime) -> Value {
    match server.idle() {
        Ok(true) => {
            let mut status = Recording::default().status();
            status["connected"] = json!(false);
            return status;
        }
        Ok(false) => {}
        Err(_) => return unknown_status(),
    }
    let response = runtime.block_on(async {
        tokio::time::timeout(
            Duration::from_secs(2),
            http::call(server, "/v1/recordings/status", Value::Null),
        )
        .await
    });
    match response {
        Ok(Ok(mut status)) => {
            status["connected"] = json!(true);
            status
        }
        _ => unknown_status(),
    }
}

fn unknown_status() -> Value {
    json!({
        "state": "unknown",
        "available": false,
        "connected": false,
        "error": "Recording status is unavailable",
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, Utc};

    #[test]
    fn local_payload_excludes_paths_and_memory_text() {
        let dir = tempfile::tempdir().unwrap();
        let mut catalog = Catalog::open_with_test_key(&dir.path().join("sensei.db")).unwrap();
        let audio = dir.path().join("private-recording.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        hound::WavWriter::create(&audio, spec)
            .unwrap()
            .finalize()
            .unwrap();
        catalog.import(&audio).unwrap();
        catalog
            .add_memory("never expose this memory", None, "fixture", &[1.0])
            .unwrap();

        let value = recent_local(&catalog).unwrap();
        let encoded = value.to_string();
        assert_eq!(value["recordings"][0]["name"], "private-recording.wav");
        assert_eq!(value["memories"]["count"], 1);
        assert!(!encoded.contains("never expose this memory"));
        assert!(!encoded.contains(dir.path().to_str().unwrap()));
    }

    #[test]
    fn recent_recordings_are_limited() {
        let dir = tempfile::tempdir().unwrap();
        let mut catalog = Catalog::open_with_test_key(&dir.path().join("sensei.db")).unwrap();
        let source = dir.path().join("source.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        hound::WavWriter::create(&source, spec)
            .unwrap()
            .finalize()
            .unwrap();
        for index in 0..8 {
            let audio = dir.path().join(format!("take-{index}.wav"));
            std::fs::copy(&source, &audio).unwrap();
            catalog.import(&audio).unwrap();
        }
        assert_eq!(catalog.recent(5).unwrap().len(), 5);
        assert_eq!(
            recent_local(&catalog).unwrap()["recordings"]
                .as_array()
                .unwrap()
                .len(),
            RECENT_LIMIT
        );
    }

    #[test]
    fn notes_are_bounded_sorted_and_limited() {
        let date = |day| {
            DateTime::parse_from_rfc3339(&format!("2026-01-{day:02}T12:00:00Z"))
                .unwrap()
                .with_timezone(&Utc)
        };
        let notes = (1..=8)
            .map(|day| notes::provider::Summary {
                id: format!("private-id-{day}"),
                title: if day == 8 {
                    format!("<img src=x> {}", "x".repeat(300))
                } else {
                    format!("Note {day}")
                },
                created: Some(date(day)),
                updated: None,
            })
            .collect();
        let value = notes_value("work", notes);
        let items = value["notes"].as_array().unwrap();
        assert_eq!(items.len(), RECENT_LIMIT);
        assert_eq!(
            items[0]["target"],
            Selection::Note {
                destination: fingerprint("work"),
                id: fingerprint("private-id-8"),
            }
            .to_string()
        );
        assert!(
            items[0]["title"]
                .as_str()
                .unwrap()
                .starts_with("<img src=x>")
        );
        assert!(items[0]["title"].as_str().unwrap().chars().count() <= TEXT_LIMIT + 1);
        assert!(!value.to_string().contains("private-id"));
    }

    #[test]
    fn status_changes_ignore_only_elapsed_seconds() {
        let idle = json!({"state":"idle","connected":true,"seconds":1});
        let later = json!({"state":"idle","connected":true,"seconds":2});
        assert_eq!(material_status(&idle), material_status(&later));
        let recording = json!({"state":"recording","connected":true,"seconds":2});
        assert_ne!(material_status(&later), material_status(&recording));
    }

    #[test]
    fn json_lines_stay_on_one_line() {
        let mut bytes = Vec::new();
        write_json_line(&mut bytes, &json!({"text":"one\ntwo <img src=x>"})).unwrap();
        assert_eq!(bytes.iter().filter(|byte| **byte == b'\n').count(), 1);
        assert!(String::from_utf8(bytes).unwrap().contains("one\\ntwo"));
    }
}
