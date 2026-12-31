//! Narrow stdin bridge for the separately packaged desktop app. Keep content
//! out of argv and reuse this executable's catalog discovery and startup lock.
use super::{Server, http, runtime, secrets};
use crate::{catalog::Catalog, notes, process::Control};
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
    // Browsing reads the catalog directly, like the TUI, so it never starts the server.
    match path {
        "/v1/recordings/list" => return print(list(&Catalog::open_default()?)?),
        "/v1/recordings/detail" => {
            let id = input["body"]["id"].as_i64().context("Missing recording")?;
            return print(detail(&Catalog::open_default()?, id)?);
        }
        "/v1/memory/list" => return print(memories(&Catalog::open_default()?)?),
        // These run for as long as the work takes, in this process, like the TUI.
        "/v1/recordings/transcribe" | "/v1/recordings/summarize" => {
            let id = input["body"]["id"].as_i64().context("Missing recording")?;
            let result = Catalog::open_default().and_then(|mut catalog| {
                if path == "/v1/recordings/transcribe" {
                    transcribe(&mut catalog, id)
                } else {
                    summarize(&mut catalog, id)
                }
            });
            // The app shows the reason next to the recording.
            return print(result.unwrap_or_else(|error| json!({"error": format!("{error:#}")})));
        }
        // Renaming and deleting report the reason beside the item, like generating.
        "/v1/recordings/rename"
        | "/v1/recordings/delete"
        | "/v1/memory/delete"
        | "/v1/notes/rename"
        | "/v1/notes/delete" => {
            let result = manage(path, &input["body"]);
            return print(result.unwrap_or_else(|error| json!({"error": format!("{error:#}")})));
        }
        // These can wait for the user to approve access to the vault.
        "/v1/secrets/list" | "/v1/secrets/fields" | "/v1/secrets/copy" | "/v1/secrets/open" => {
            return print(secrets::run(path, &input["body"]));
        }
        "/v1/notes/destinations" => {
            return print(destinations(&notes::config::Config::open()?));
        }
        // Note text lives in the note-taking app, so these read the provider directly.
        "/v1/notes/list" | "/v1/notes/read" => {
            let body = &input["body"];
            let destination = body["destination"]
                .as_str()
                .context("Missing destination")?;
            let provider = provider(destination)?;
            return print(if path == "/v1/notes/list" {
                let notes: Vec<Value> = provider.list()?.iter().map(summary).collect();
                json!({"destination": destination, "notes": notes})
            } else {
                let note = provider.read(body["id"].as_str().context("Missing note")?)?;
                let mut value = summary(&note.summary);
                value["destination"] = json!(destination);
                value["markdown"] = json!(note.markdown);
                value
            });
        }
        _ => {}
    }
    ensure!(
        matches!(
            path,
            "/v1/memory/add"
                | "/v1/notes"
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

fn print(value: Value) -> Result<()> {
    println!("{value}");
    Ok(())
}

/// A catalog or provider timestamp in local time, for display.
pub(super) fn local(date: chrono::DateTime<chrono::FixedOffset>) -> String {
    date.with_timezone(&chrono::Local)
        .format("%b %-d, %Y · %H:%M")
        .to_string()
}

fn local_text(date: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(date)
        .map(local)
        .unwrap_or_else(|_| date.to_owned())
}

fn memories(catalog: &Catalog) -> Result<Value> {
    let items: Vec<Value> = catalog
        .list_memories()?
        .into_iter()
        .map(|m| {
            json!({
                "id": m.id,
                "revision": m.revision,
                "text": m.text,
                "scope": m.scope,
                "date": local_text(&m.updated_at),
            })
        })
        .collect();
    Ok(json!({"memories": items}))
}

/// Rename or delete a recording, note or memory. Returns the item's id.
fn manage(path: &str, body: &Value) -> Result<Value> {
    let number = || body["id"].as_i64().context("Missing id");
    let text = |key: &str| body[key].as_str().with_context(|| format!("Missing {key}"));
    match path {
        "/v1/recordings/rename" => Catalog::open_default()?.set_name(number()?, text("name")?)?,
        "/v1/recordings/delete" => delete_recording(
            &Catalog::open_default()?,
            number()?,
            crate::backend::move_to_trash,
        )?,
        "/v1/memory/delete" => {
            let revision = body["revision"].as_i64().context("Missing revision")?;
            Catalog::open_default()?.delete_memory(number()?, revision)?
        }
        "/v1/notes/rename" => {
            let provider = provider(text("destination")?)?;
            let id = text("id")?;
            // Keep the text as it is; only the title changes.
            let note = provider.read(id)?;
            provider.update(id, note.summary.updated, text("title")?, &note.markdown)?
        }
        "/v1/notes/delete" => provider(text("destination")?)?.delete(text("id")?)?,
        _ => anyhow::bail!("Unknown operation"),
    }
    Ok(json!({"id": body["id"]}))
}

/// Move the recording's audio to the Trash, then remove it from the catalog,
/// as the TUI does. A missing file is already gone.
fn delete_recording(
    catalog: &Catalog,
    id: i64,
    trash: fn(&std::path::Path) -> Result<()>,
) -> Result<()> {
    let path = find(catalog, id)?.path;
    match std::fs::symlink_metadata(&path) {
        Ok(_) => trash(&path)?,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    catalog.remove(id)
}

fn provider(destination: &str) -> Result<Box<dyn notes::provider::Provider>> {
    let config = notes::config::Config::open()?;
    let (id, connection) = config.select(Some(destination))?;
    let connection = notes::adopt_keychain_token(id, connection.clone())?;
    notes::open(&connection, Control::default())
}

fn summary(note: &notes::provider::Summary) -> Value {
    let date = note
        .updated
        .or(note.created)
        .map(|date| local(date.fixed_offset()));
    json!({"id": note.id, "title": note.title, "date": date})
}

/// The recording's name, or its file name.
pub(super) fn name(recording: &crate::catalog::Recording) -> String {
    recording.name.clone().unwrap_or_else(|| {
        recording
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default()
    })
}

fn find(catalog: &Catalog, id: i64) -> Result<crate::catalog::Recording> {
    catalog
        .list()?
        .into_iter()
        .find(|recording| recording.id == id)
        .context("Recording not found")
}

fn transcribe(catalog: &mut Catalog, id: i64) -> Result<Value> {
    let path = find(catalog, id)?.path;
    ensure!(path.is_file(), "The recording’s WAV file is missing");
    let segments = crate::transcription::file(path)?
        .result
        .recv()
        .context("Transcription stopped")??;
    catalog.save_transcript(id, &segments)?;
    Ok(json!({"id": id, "segments": segments.len()}))
}

/// Summarize with the agent chosen for summaries, in place of any earlier
/// summary, then add it to the default notes destination, as the TUI does.
fn summarize(catalog: &mut Catalog, id: i64) -> Result<Value> {
    let recording = find(catalog, id)?;
    let transcript = catalog
        .transcript_note(id)?
        .filter(|text| !text.trim().is_empty())
        .context("Transcribe this recording first")?;
    let agent = crate::agent::Preferences::load(&crate::paths::config_path()?)?
        .for_summary()?
        .context("Choose an agent in the Sensei TUI: Settings → Agents → Summarize transcripts")?;
    let control = Control::default();
    let body = agent
        .ask(&crate::agent::summary_prompt(&transcript), &control)?
        .trim()
        .to_owned();
    ensure!(!body.is_empty(), "The agent returned an empty summary");
    catalog.replace_summary(id, &transcript, &body)?;
    let title = format!("Summary — {}", name(&recording));
    let notes = match crate::tui::notes::create_summary(&title, &body, control) {
        Ok(true) => "saved",
        Ok(false) => "not set up",
        Err(_) => "failed",
    };
    Ok(json!({"id": id, "notes": notes}))
}

fn list(catalog: &Catalog) -> Result<Value> {
    let mut items = Vec::new();
    for recording in catalog.list()? {
        items.push(json!({
            "id": recording.id,
            "name": name(&recording),
            "date": local_text(&recording.recorded_at),
            "duration": recording.duration,
            "source": recording.source,
            "status": recording.status,
            "missing": !recording.path.exists(),
            "transcript": catalog.has_transcript(recording.id)?,
            "summary": catalog.has_summary(recording.id)?,
        }));
    }
    Ok(json!({"recordings": items}))
}

fn detail(catalog: &Catalog, id: i64) -> Result<Value> {
    let recording = find(catalog, id)?;
    let segments: Vec<Value> = catalog
        .transcript(id)?
        .into_iter()
        .map(|s| json!({"start":s.start,"end":s.end,"text":s.text}))
        .collect();
    Ok(json!({
        "id": id,
        "path": recording.path,
        "size": recording.size,
        "metadata": catalog.metadata(id)?,
        "transcript": segments,
        "summary": catalog.summary_note(id)?,
    }))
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

    #[test]
    fn browsing_reports_transcripts_and_summaries() {
        let dir = tempfile::tempdir().unwrap();
        let mut catalog = Catalog::open_with_test_key(&dir.path().join("sensei.db")).unwrap();
        let audio = dir.path().join("standup.wav");
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: 16_000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::create(&audio, spec).unwrap();
        for _ in 0..16_000 {
            writer.write_sample(0i16).unwrap();
        }
        writer.finalize().unwrap();
        let id = catalog.import(&audio).unwrap();
        let listed = list(&catalog).unwrap();
        let item = &listed["recordings"][0];
        assert_eq!(item["name"], "standup.wav");
        assert_eq!(
            (item["transcript"].clone(), item["summary"].clone()),
            (json!(false), json!(false))
        );

        let segment = crate::transcription::Segment {
            start: 0.0,
            end: 1.0,
            text: "Hello".into(),
        };
        catalog.save_transcript(id, &[segment]).unwrap();
        let transcript = catalog.transcript_note(id).unwrap().unwrap();
        catalog.save_summary(id, &transcript, "# Summary").unwrap();
        assert_eq!(list(&catalog).unwrap()["recordings"][0]["summary"], true);
        let value = detail(&catalog, id).unwrap();
        assert_eq!(value["transcript"][0]["text"], "Hello");
        assert_eq!(value["summary"], "# Summary");
        assert!(detail(&catalog, id + 1).is_err());
    }

    #[test]
    fn generating_explains_what_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        let mut catalog = Catalog::open_with_test_key(&dir.path().join("sensei.db")).unwrap();
        let audio = dir.path().join("call.wav");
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
        let id = catalog.import(&audio).unwrap();
        let error = summarize(&mut catalog, id).unwrap_err().to_string();
        assert_eq!(error, "Transcribe this recording first");
        std::fs::remove_file(&audio).unwrap();
        let error = transcribe(&mut catalog, id).unwrap_err().to_string();
        assert_eq!(error, "The recording’s WAV file is missing");
        assert!(transcribe(&mut catalog, id + 1).is_err());
    }

    #[test]
    fn deleting_a_recording_trashes_its_audio() {
        let dir = tempfile::tempdir().unwrap();
        let mut catalog = Catalog::open_with_test_key(&dir.path().join("sensei.db")).unwrap();
        let audio = dir.path().join("call.wav");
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
        let id = catalog.import(&audio).unwrap();
        catalog.set_name(id, "Standup").unwrap();
        assert_eq!(list(&catalog).unwrap()["recordings"][0]["name"], "Standup");

        let refuse: fn(&std::path::Path) -> Result<()> = |_| anyhow::bail!("Trash unavailable");
        assert!(delete_recording(&catalog, id, refuse).is_err());
        assert!(audio.exists());
        assert_eq!(catalog.list().unwrap().len(), 1);

        let trash: fn(&std::path::Path) -> Result<()> = |path| {
            std::fs::rename(path, path.with_extension("trashed"))?;
            Ok(())
        };
        delete_recording(&catalog, id, trash).unwrap();
        assert!(!audio.exists());
        assert!(catalog.list().unwrap().is_empty());
        assert!(delete_recording(&catalog, id, trash).is_err());

        // A recording whose file is already gone is only removed from the catalog.
        let id = catalog.import(&audio.with_extension("trashed")).unwrap();
        std::fs::remove_file(audio.with_extension("trashed")).unwrap();
        delete_recording(&catalog, id, |_| panic!("missing files are not trashed")).unwrap();
        assert!(catalog.list().unwrap().is_empty());
    }

    #[test]
    fn memories_are_deleted_at_their_listed_revision() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = Catalog::open_with_test_key(&dir.path().join("sensei.db")).unwrap();
        catalog.add_memory("Note", None, "model", &[1.0]).unwrap();
        let listed = memories(&catalog).unwrap();
        let id = listed["memories"][0]["id"].as_i64().unwrap();
        let revision = listed["memories"][0]["revision"].as_i64().unwrap();
        assert!(catalog.delete_memory(id, revision + 1).is_err());
        catalog.delete_memory(id, revision).unwrap();
        assert_eq!(memories(&catalog).unwrap(), json!({"memories": []}));
    }

    #[test]
    fn memory_list_is_newest_first() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = Catalog::open_with_test_key(&dir.path().join("sensei.db")).unwrap();
        assert_eq!(memories(&catalog).unwrap(), json!({"memories": []}));
        catalog.add_memory("Older", None, "model", &[1.0]).unwrap();
        catalog
            .add_memory("Newer", Some("sensei"), "model", &[1.0])
            .unwrap();
        let listed = memories(&catalog).unwrap();
        assert_eq!(listed["memories"][0]["text"], "Newer");
        assert_eq!(listed["memories"][0]["scope"], "sensei");
        assert!(listed["memories"][1]["scope"].is_null());
    }
}
