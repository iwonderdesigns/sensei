//! Local Whisper inference for saved WAVs. Only an explicit choice starts a download.
use super::{Job, Segment};
use anyhow::{Context, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext};

type Status = Mutex<Option<String>>;

#[derive(Clone, Copy)]
pub struct Model {
    pub name: &'static str,
    pub bytes: u64,
    sha256: &'static str,
}

pub const MODELS: [Model; 3] = [
    Model {
        name: "Base",
        bytes: 147951465,
        sha256: "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe",
    },
    Model {
        name: "Small",
        bytes: 487601967,
        sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b",
    },
    Model {
        name: "Medium",
        bytes: 1533763059,
        sha256: "6c14d5adee5f86394037b4e4e8b59f1673b6cee10e3cf0b11bbdbee79c156208",
    },
];

fn directory() -> Result<PathBuf> {
    Ok(dirs::data_local_dir()
        .context("Cannot locate local data directory")?
        .join("sensei/models"))
}

fn selected(dir: &Path) -> Result<Option<PathBuf>> {
    let name = match fs::read_to_string(dir.join("selected")) {
        Ok(name) => name,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    Ok(MODELS.iter().find(|m| m.name == name).and_then(|m| {
        let path = dir.join(m.filename());
        path.metadata()
            .ok()
            .filter(|meta| meta.is_file() && meta.len() == m.bytes)
            .map(|_| path)
    }))
}

pub fn model_path() -> Result<Option<PathBuf>> {
    if let Some(path) = std::env::var_os("SENSEI_WHISPER_MODEL")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        return Ok(Some(path));
    }
    Ok(selected(&directory()?)?.or_else(|| {
        dirs::home_dir()
            .map(|p| p.join("models/ggml-base.bin"))
            .filter(|p| p.is_file())
    }))
}

impl Model {
    fn filename(self) -> String {
        format!("ggml-{}.bin", self.name.to_lowercase())
    }

    pub fn download_and_transcribe(self, wav: PathBuf) -> Result<Job> {
        Job::worker(move |update| {
            *update.lock().unwrap() = Some(format!(
                "Connecting to Hugging Face for Whisper {}…",
                self.name
            ));
            // Same TLS provider as the release downloader.
            #[allow(deprecated)]
            let provider = rustls::crypto::ring::default_provider();
            let agent = ureq::Agent::config_builder()
                .https_only(true)
                .timeout_connect(Some(Duration::from_secs(30)))
                .timeout_per_read(Some(Duration::from_secs(60)))
                .tls_config(
                    ureq::tls::TlsConfig::builder()
                        .unversioned_rustls_crypto_provider(Arc::new(provider))
                        .build(),
                )
                .build()
                .new_agent();
            let url = format!(
                "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/{}",
                self.filename()
            );
            let mut response = agent
                .get(url)
                .call()
                .context("Cannot download Whisper from Hugging Face. Press t to retry")?;
            let model = self.install(&directory()?, response.body_mut().as_reader(), update)?;
            transcribe(wav, model, update)
        })
    }

    fn install(self, dir: &Path, mut reader: impl Read, update: &Status) -> Result<PathBuf> {
        fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        let mut hash = Sha256::new();
        let mut buf = [0; 65536];
        let mut count = 0;
        let mut last_percent = None;
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            count += n as u64;
            ensure!(count <= self.bytes, "Unexpected Whisper model size");
            file.write_all(&buf[..n])?;
            hash.update(&buf[..n]);
            let percent = count * 100 / self.bytes;
            if last_percent != Some(percent) {
                *update.lock().unwrap() =
                    Some(format!("Downloading Whisper {} · {percent}%", self.name));
                last_percent = Some(percent);
            }
        }
        ensure!(
            count == self.bytes && format!("{:x}", hash.finalize()) == self.sha256,
            "Whisper model verification failed. Press t to retry"
        );
        let path = dir.join(self.filename());
        file.persist(&path)?;
        let mut choice = tempfile::NamedTempFile::new_in(dir)?;
        choice.write_all(self.name.as_bytes())?;
        choice.persist(dir.join("selected"))?;
        Ok(path)
    }
}

pub(super) fn run(path: Option<PathBuf>, update: &Status) -> Result<Vec<Segment>> {
    let Some(wav) = path else { return Ok(vec![]) };
    let model = model_path()?
        .context("Select this recording in the Sensei terminal and press t to set up Whisper")?;
    transcribe(wav, model, update)
}

fn transcribe(wav: PathBuf, model: PathBuf, update: &Status) -> Result<Vec<Segment>> {
    *update.lock().unwrap() = Some("Loading Whisper…".into());
    whisper_rs::install_logging_hooks();
    let ctx = WhisperContext::new_with_params(model, Default::default())
        .context("Cannot load Whisper model")?;
    let mut state = ctx.create_state()?;
    let mut reader = hound::WavReader::open(wav)?;
    let spec = reader.spec();
    ensure!(
        (8000..=384000).contains(&spec.sample_rate) && spec.channels > 0,
        "Unsupported WAV format"
    );
    let duration = reader.duration() as usize;
    let channels = spec.channels as usize;
    let mut samples: Box<dyn Iterator<Item = hound::Result<f32>>> = match spec.sample_format {
        hound::SampleFormat::Float => Box::new(reader.samples::<f32>()),
        hound::SampleFormat::Int => {
            let scale = 2f32.powi(spec.bits_per_sample as i32 - 1);
            Box::new(
                reader
                    .samples::<i32>()
                    .map(move |s| s.map(|x| x as f32 / scale)),
            )
        }
    };
    let mut segments = Vec::new();
    // Bound memory for multi-hour recordings. Whisper takes 16 kHz mono audio.
    let rate = spec.sample_rate as usize;
    for start in (0..duration).step_by(rate * 300) {
        *update.lock().unwrap() = Some(format!(
            "Transcribing locally · part {} of {}",
            start / (rate * 300) + 1,
            duration.div_ceil(rate * 300)
        ));
        let frames = (duration - start).min(rate * 300);
        let mut mono = Vec::with_capacity(frames);
        for _ in 0..frames {
            let mut sum = 0.;
            for _ in 0..channels {
                sum += samples.next().context("Incomplete WAV frame")??;
            }
            mono.push(sum / channels as f32);
        }
        let audio = if rate == 16000 {
            mono
        } else {
            samplerate::convert(
                spec.sample_rate,
                16000,
                1,
                samplerate::ConverterType::SincFastest,
                &mono,
            )?
        };
        let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        params.set_language(None);
        params.set_print_progress(false);
        params.set_print_realtime(false);
        params.set_print_timestamps(false);
        state.full(params, &audio)?;
        let offset = start as f64 / rate as f64;
        for line in state.as_iter() {
            let text = line.to_str_lossy()?;
            if !text.trim().is_empty() {
                segments.push(Segment {
                    start: offset + line.start_timestamp() as f64 / 100.,
                    end: offset + line.end_timestamp() as f64 / 100.,
                    text: text.trim().to_owned(),
                });
            }
        }
    }
    Ok(segments)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: Model = Model {
        name: "Base",
        bytes: 3,
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
    };

    #[test]
    fn rejects_partial_oversized_and_corrupt_downloads() {
        let dir = tempfile::tempdir().unwrap();
        for data in ["ab", "abcd", "xyz"] {
            assert!(
                FIXTURE
                    .install(dir.path(), data.as_bytes(), &Status::default())
                    .is_err()
            );
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        }
    }

    #[test]
    fn verified_download_is_published_and_remembered() {
        let dir = tempfile::tempdir().unwrap();
        let status = Status::default();
        let path = FIXTURE
            .install(dir.path(), "abc".as_bytes(), &status)
            .unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"abc");
        assert!(status.lock().unwrap().as_ref().unwrap().contains("100%"));
        assert!(selected(dir.path()).unwrap().is_none());
        fs::OpenOptions::new()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(MODELS[0].bytes)
            .unwrap();
        assert_eq!(selected(dir.path()).unwrap(), Some(path.clone()));
        fs::remove_file(path).unwrap();
        assert!(selected(dir.path()).unwrap().is_none());
    }
}
