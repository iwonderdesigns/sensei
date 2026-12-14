// PipeWire's pulse server and PulseAudio expose the same source/monitor API.
use super::{Device, Failure, clock, fail};
use crate::{
    audio::{Packet, RATE, Track},
    cli::Source,
};
use anyhow::{Context, Result, ensure};
use std::{
    io::Read,
    process::{Child, Command, Stdio},
    sync::mpsc::SyncSender,
    thread::{self, JoinHandle},
};

fn pactl(args: &[&str]) -> Result<String> {
    let out = Command::new("pactl")
        .env("LC_ALL", "C")
        .args(args)
        .output()
        .context("Install pactl and parec (pulseaudio-utils) to record audio")?;
    ensure!(
        out.status.success(),
        "Cannot connect to PipeWire-Pulse or PulseAudio"
    );
    Ok(String::from_utf8(out.stdout)?)
}

fn sources(list: &str, default: &str) -> Vec<Device> {
    list.lines()
        .filter_map(|line| line.split_whitespace().nth(1))
        .filter(|id| !id.ends_with(".monitor"))
        .map(|id| Device {
            id: id.into(),
            name: id.into(),
            is_default: id == default,
        })
        .collect()
}

pub fn devices() -> Result<Vec<Device>> {
    let info = pactl(&["info"])?;
    let default = info
        .lines()
        .find_map(|s| s.strip_prefix("Default Source: "))
        .unwrap_or_default();
    Ok(sources(&pactl(&["list", "short", "sources"])?, default))
}

struct Stream {
    child: Child,
    reader: Option<JoinHandle<()>>,
}

impl Drop for Stream {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

fn stream(id: &str, track: Track, tx: SyncSender<Packet>, failure: Failure) -> Result<Stream> {
    let child = Command::new("parec")
        .args([
            "--raw",
            "--format=float32le",
            "--channels=2",
            "--rate=48000",
            "--latency-msec=20",
            "--client-name=Sensei",
            "--device",
            id,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("Cannot start parec (pulseaudio-utils)")?;
    let mut stream = Stream {
        child,
        reader: None,
    };
    let mut audio = stream.child.stdout.take().unwrap();
    stream.reader = Some(
        thread::Builder::new()
            .name(format!("sensei-{track:?}"))
            .spawn(move || {
                // Raw PCM has no timestamps. Pace contiguous blocks by frame count and
                // re-anchor after a stall or when the device clock drifts.
                let mut block = [0u8; 480 * 2 * 4];
                let mut next = None::<f64>;
                while audio.read_exact(&mut block).is_ok() {
                    let start = clock() - 0.010;
                    let timestamp = next.filter(|t| (start - t).abs() < 0.050).unwrap_or(start);
                    next = Some(timestamp + 0.010);
                    let samples = block
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .map(|s| f32::from_le_bytes(*s))
                        .collect();
                    if tx
                        .try_send(Packet {
                            track,
                            timestamp,
                            rate: RATE,
                            samples,
                        })
                        .is_err()
                    {
                        fail(&failure, "Audio capture queue overflow");
                        break;
                    }
                }
            })?,
    );
    Ok(stream)
}

pub struct Capture {
    streams: Vec<Stream>,
    name: Option<String>,
}

impl Capture {
    pub fn start(
        source: Source,
        input: Option<&str>,
        tx: SyncSender<Packet>,
        failure: Failure,
    ) -> Result<Self> {
        let mut capture = Self {
            streams: vec![],
            name: None,
        };
        if source.mic() {
            let mic = devices()?
                .into_iter()
                .find(|d| input.map_or(d.is_default, |id| d.id == id))
                .context(if input.is_some() {
                    "Selected microphone unavailable"
                } else {
                    "No default microphone available"
                })?;
            capture
                .streams
                .push(stream(&mic.id, Track::Mic, tx.clone(), failure.clone())?);
            capture.name = Some(mic.name);
        }
        if source.system() {
            let info = pactl(&["info"])?;
            let sink = info
                .lines()
                .find_map(|s| s.strip_prefix("Default Sink: "))
                .context("No default playback device")?;
            let monitor = format!("{sink}.monitor");
            ensure!(
                pactl(&["list", "short", "sources"])?
                    .lines()
                    .any(|s| s.split_whitespace().nth(1) == Some(&monitor)),
                "Default playback monitor unavailable"
            );
            capture
                .streams
                .push(stream(&monitor, Track::System, tx, failure)?);
        }
        Ok(capture)
    }

    pub fn input_name(&self) -> Option<&str> {
        self.name.as_deref()
    }
    pub fn check_device(&self) -> Result<()> {
        ensure!(
            self.streams
                .iter()
                .all(|s| s.reader.as_ref().is_some_and(|r| !r.is_finished())),
            "Audio source disconnected or parec stopped"
        );
        Ok(())
    }
    pub fn stop(&mut self) -> Result<()> {
        self.streams.clear();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn monitors_are_never_microphones() {
        let list = "1\toutput.monitor\tdriver\n2\tmic\tdriver\n";
        let inputs = sources(list, "mic");
        assert_eq!(inputs.len(), 1);
        assert!(inputs[0].is_default);
        assert!(!sources(list, "output.monitor")[0].is_default);
    }

    #[test]
    fn capture_routes_both_tracks_and_stops_readers() {
        use std::{fs, os::unix::fs::PermissionsExt, time::Duration};
        // Isolate PATH in a subprocess so other tests never see fake audio tools.
        if std::env::var_os("SENSEI_TEST_PULSE_CHILD").is_none() {
            let dir = tempfile::tempdir().unwrap();
            let tool = |name: &str, body: &str| {
                let path = dir.path().join(name);
                fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
                fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
            };
            tool(
                "pactl",
                r#"case "$*" in
              info) printf 'Default Source: mic\nDefault Sink: speakers\n' ;;
              'list short sources') printf '1\tmic\n2\tspeakers.monitor\n' ;;
              *) exit 1 ;;
            esac"#,
            );
            tool(
                "parec",
                r#"for arg do last="$arg"; done
            case "$last" in
              mic|speakers.monitor) dd if=/dev/zero bs=3840 count=1; exec sleep 10 ;;
              *) exit 1 ;;
            esac"#,
            );
            let result = Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "backend::linux::tests::capture_routes_both_tracks_and_stops_readers",
                ])
                .env("SENSEI_TEST_PULSE_CHILD", "1")
                .env("PATH", format!("{}:/bin:/usr/bin", dir.path().display()))
                .status()
                .unwrap();
            assert!(result.success());
            return;
        }
        let (tx, rx) = std::sync::mpsc::sync_channel(4);
        let mut capture =
            Capture::start(Source::Both, Some("mic"), tx, Failure::default()).unwrap();
        assert_eq!(capture.input_name(), Some("mic"));
        let mut tracks = Vec::new();
        for _ in 0..2 {
            let packet = rx.recv_timeout(Duration::from_secs(3)).unwrap();
            assert_eq!(packet.samples, vec![0.; 960]);
            tracks.push(packet.track);
        }
        assert!(tracks.contains(&Track::Mic) && tracks.contains(&Track::System));
        capture.check_device().unwrap();
        capture.stop().unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(100)).is_err());
    }
}
