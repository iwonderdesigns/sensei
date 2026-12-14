#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
use crate::{audio::Packet, cli::Source};
#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
use anyhow::Result;
#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Mutex};

#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "macos")]
pub use macos::{Capture, clock, devices, move_to_trash};

pub type Failure = Arc<Mutex<Option<String>>>;

#[derive(Debug)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

pub fn fail(failure: &Failure, message: impl Into<String>) {
    let mut slot = failure.lock().unwrap_or_else(|poison| poison.into_inner());
    if slot.is_none() {
        *slot = Some(message.into());
    }
}

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{Capture, devices};
#[cfg(any(target_os = "linux", all(test, unix)))]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{Capture, devices};

#[cfg(not(target_os = "macos"))]
pub fn clock() -> f64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
pub fn devices() -> Result<Vec<Device>> {
    anyhow::bail!("Audio capture is unavailable on this platform")
}

#[cfg(not(target_os = "macos"))]
pub fn move_to_trash(_: &std::path::Path) -> anyhow::Result<()> {
    anyhow::bail!("Moving recordings to the Trash is only supported on macOS")
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
pub struct Capture;

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
impl Capture {
    pub fn input_name(&self) -> Option<&str> {
        None
    }
    pub fn start(_: Source, _: Option<&str>, _: SyncSender<Packet>, _: Failure) -> Result<Self> {
        anyhow::bail!("Audio capture is unavailable on this platform")
    }
    pub fn stop(&mut self) -> Result<()> {
        Ok(())
    }
    pub fn check_device(&self) -> Result<()> {
        Ok(())
    }
}

#[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

pub fn available() -> bool {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        let path = std::env::var_os("PATH").unwrap_or_default();
        ["parec", "pactl"].iter().all(|tool| {
            std::env::split_paths(&path).any(|dir| {
                dir.join(tool)
                    .metadata()
                    .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            })
        })
    }
    #[cfg(not(target_os = "linux"))]
    cfg!(any(windows, target_os = "macos"))
}
