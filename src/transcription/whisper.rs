use super::Segment;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
use std::{
    path::PathBuf,
    process::{Command, Stdio},
    sync::Mutex,
};

#[derive(Deserialize)]
struct Output {
    transcription: Vec<Line>,
}
#[derive(Deserialize)]
struct Line {
    offsets: Offsets,
    text: String,
}
#[derive(Deserialize)]
struct Offsets {
    from: u64,
    to: u64,
}

fn parse(input: impl std::io::Read) -> Result<Vec<Segment>> {
    let output: Output = serde_json::from_reader(input).context("Invalid Whisper transcript")?;
    let mut segments = Vec::new();
    for line in output.transcription {
        let text = line.text.trim();
        if text.is_empty() {
            continue;
        }
        ensure!(
            line.offsets.to >= line.offsets.from,
            "Invalid Whisper timestamps"
        );
        segments.push(Segment {
            start: line.offsets.from as f64 / 1000.,
            end: line.offsets.to as f64 / 1000.,
            text: text.into(),
        });
    }
    Ok(segments)
}

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub(super) fn run(path: Option<PathBuf>, update: &Mutex<Option<String>>) -> Result<Vec<Segment>> {
    let model = std::env::var_os("SENSEI_WHISPER_MODEL")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
        .context("Set SENSEI_WHISPER_MODEL to a local whisper.cpp model file")?;
    let mut command = Command::new("whisper-cli");
    command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let Some(path) = path else {
        ensure!(
            command
                .arg("--help")
                .status()
                .context("Install whisper-cli from whisper.cpp")?
                .success(),
            "Cannot run whisper-cli"
        );
        return Ok(vec![]);
    };
    *update.lock().unwrap() = Some("Transcribing locally with Whisper…".into());
    let temp = tempfile::tempdir()?;
    let prefix = temp.path().join("transcript");
    let status = command
        .arg("-m")
        .arg(model)
        .args(["-l", "auto", "-oj", "-of"])
        .arg(&prefix)
        .arg("-f")
        .arg(path)
        .status()
        .context("Cannot start whisper-cli")?;
    ensure!(
        status.success(),
        "Whisper failed. Check the model and WAV format."
    );
    parse(std::io::BufReader::new(
        std::fs::File::open(prefix.with_extension("json")).context("Missing Whisper transcript")?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn converts_milliseconds_and_skips_blank_lines() {
        let input = r#"{"transcription":[{"offsets":{"from":120,"to":2340},"text":" Hi "},{"offsets":{"from":2340,"to":2350},"text":" "}]}"#;
        assert_eq!(
            parse(input.as_bytes()).unwrap(),
            [Segment {
                start: 0.12,
                end: 2.34,
                text: "Hi".into()
            }]
        );
    }
    #[test]
    fn rejects_reversed_offsets() {
        assert!(
            parse(br#"{"transcription":[{"offsets":{"from":20,"to":10},"text":"Hi"}]}"#.as_slice())
                .is_err()
        );
    }
}
