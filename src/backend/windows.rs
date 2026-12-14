use super::{Device, Failure, clock, fail};
use crate::{
    audio::{Packet, Track},
    cli::Source,
};
use anyhow::{Context, Result};
use cpal::{
    SampleFormat, Stream,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use std::sync::mpsc::SyncSender;

pub fn devices() -> Result<Vec<Device>> {
    let host = cpal::default_host();
    let default = host.default_input_device().and_then(|d| d.id().ok());
    host.input_devices()?
        .map(|d| {
            let id = d.id()?;
            Ok(Device {
                is_default: default.as_ref() == Some(&id),
                id: id.to_string(),
                name: d.description()?.name().into(),
            })
        })
        .collect()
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
        let host = cpal::default_host();
        let mut capture = Self {
            streams: vec![],
            name: None,
        };
        if source.mic() {
            let mic = match input {
                Some(id) => host
                    .input_devices()?
                    .find(|d| d.id().is_ok_and(|v| v.to_string() == id))
                    .context("Selected microphone unavailable. Run `sensei devices`")?,
                None => host
                    .default_input_device()
                    .context("No default microphone available")?,
            };
            capture.name = Some(mic.description()?.name().into());
            capture
                .streams
                .push(stream(mic, Track::Mic, tx.clone(), failure.clone())?);
        }
        if source.system() {
            // Opening a render endpoint as an input enables WASAPI loopback.
            let output = host
                .default_output_device()
                .context("No default playback device")?;
            capture
                .streams
                .push(stream(output, Track::System, tx, failure)?);
        }
        for stream in &capture.streams {
            stream.play()?;
        }
        Ok(capture)
    }

    pub fn input_name(&self) -> Option<&str> {
        self.name.as_deref()
    }
    pub fn check_device(&self) -> Result<()> {
        // WASAPI reports endpoint invalidation through the stream error callback.
        Ok(())
    }
    pub fn stop(&mut self) -> Result<()> {
        self.streams.clear();
        Ok(())
    }
}

fn stream(
    device: cpal::Device,
    track: Track,
    tx: SyncSender<Packet>,
    failure: Failure,
) -> Result<Stream> {
    let config = match track {
        Track::Mic => device.default_input_config()?,
        Track::System => device.default_output_config()?,
    };
    let rate = config.sample_rate();
    let channels = usize::from(config.channels());
    let errors = failure.clone();
    let stream = device.build_input_stream_raw(
        config.config(),
        config.sample_format(),
        move |data, info| {
            let time = info.timestamp();
            let timestamp = clock() - time.callback.duration_since(time.capture).as_secs_f64();
            let mut samples = Vec::with_capacity(data.len() / channels * 2);
            macro_rules! convert {
                ($ty:ty) => {
                    for frame in data.as_slice::<$ty>().unwrap().chunks_exact(channels) {
                        use cpal::Sample;
                        samples.push(frame[0].to_sample::<f32>());
                        samples.push(frame[1.min(channels - 1)].to_sample::<f32>());
                    }
                };
            }
            match data.sample_format() {
                SampleFormat::F32 => convert!(f32),
                SampleFormat::I16 => convert!(i16),
                SampleFormat::I32 => convert!(i32),
                SampleFormat::I24 => convert!(cpal::I24),
                _ => return fail(&failure, "Unsupported WASAPI audio format"),
            }
            if tx
                .try_send(Packet {
                    track,
                    timestamp,
                    rate,
                    samples,
                })
                .is_err()
            {
                fail(&failure, "WASAPI audio queue overflow");
            }
        },
        move |err| match err.kind() {
            cpal::ErrorKind::RealtimeDenied | cpal::ErrorKind::Xrun => (),
            _ => fail(&errors, format!("WASAPI capture stopped: {err}")),
        },
        None,
    )?;
    Ok(stream)
}
