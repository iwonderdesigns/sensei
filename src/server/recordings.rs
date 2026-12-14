use crate::{
    cli::{RecordArgs, Source},
    recorder::{self, Event},
};
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
pub(super) struct Recording {
    active: Option<Session>,
    outcome: Option<&'static str>,
    error: Option<&'static str>,
}

struct Session {
    id: String,
    stop: Arc<AtomicBool>,
    started: bool,
    seconds: u64,
}

// Only expose fixed diagnostics. Underlying errors can contain paths and
// device identifiers that don't belong in a menu or status response.
fn failure_reason(error: &anyhow::Error) -> &'static str {
    let message = error.to_string();
    if message.starts_with("No default microphone") {
        "No default microphone. Choose system audio only or connect a mic."
    } else if message.starts_with("System capture permission") {
        "Allow Screen & System Audio Recording in macOS Privacy & Security."
    } else if message
        .to_ascii_lowercase()
        .contains("microphone permission")
        || message.starts_with("Microphone access")
    {
        if cfg!(target_os = "macos") {
            "Check Microphone access in macOS Privacy & Security."
        } else {
            "Check microphone access and the selected device."
        }
    } else if message.starts_with("Another Sensei recording") {
        "Another Sensei recording is active."
    } else if message.starts_with("Cannot write") || message.starts_with("Cannot create /") {
        "Check write access to the recordings folder."
    } else if message.starts_with("No display") {
        "System audio needs an active display."
    } else {
        "Recording failed. Check audio devices and capture permissions."
    }
}

impl Recording {
    pub fn status(&self) -> Value {
        match &self.active {
            None => {
                let available = crate::backend::available();
                let error = self.error.or_else(|| {
                    (!available)
                        .then_some("Recording unavailable. On Linux install pactl and parec.")
                });
                json!({"state":"idle","available":available,"outcome":self.outcome,"error":error})
            }
            Some(s) => {
                json!({"state":if s.stop.load(Ordering::Acquire) {"finalizing"} else if s.started {"recording"} else {"starting"},
                "id":s.id,"seconds":s.seconds})
            }
        }
    }

    pub fn shutdown(&self, shutdown: &AtomicBool) -> Result<Value> {
        ensure!(self.active.is_none(), "Stop the active recording first");
        shutdown.store(true, Ordering::Release);
        Ok(Value::Null)
    }

    pub fn stop(&self, body: &Value) -> Result<Value> {
        let Some(s) = &self.active else {
            anyhow::bail!("No active recording")
        };
        ensure!(body["id"] == s.id, "Recording changed");
        s.stop.store(true, Ordering::Release);
        Ok(self.status())
    }

    pub fn start(
        shared: Arc<Mutex<Self>>,
        shutdown: Arc<AtomicBool>,
        body: Value,
    ) -> Result<Value> {
        ensure!(crate::backend::available(), "Capture unavailable");
        let source = match body["source"].as_str() {
            Some("mic") => Source::Mic,
            Some("system") => Source::System,
            Some("both") => Source::Both,
            _ => anyhow::bail!("Select a source"),
        };
        let mut state = shared.lock().unwrap();
        ensure!(
            state.active.is_none() && !shutdown.load(Ordering::Acquire),
            "Recording unavailable"
        );
        let stop = Arc::new(AtomicBool::new(false));
        let id = format!(
            "{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        );
        state.active = Some(Session {
            id,
            stop: stop.clone(),
            started: false,
            seconds: 0,
        });
        let worker = shared.clone();
        let result = std::thread::Builder::new()
            .name("desktop-capture".into())
            .spawn(move || {
                let args = RecordArgs {
                    source,
                    output: None,
                    name: None,
                    input_device: None,
                    duration: None,
                    idle_timeout: None,
                    overwrite: false,
                    live_transcription: false,
                };
                let mut outcome = "cancelled";
                let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    recorder::run(args, stop, |event| {
                        let mut guard = worker.lock().unwrap();
                        let s = guard.active.as_mut().unwrap();
                        match event {
                            Event::Started { .. } => s.started = true,
                            Event::Progress(d) => s.seconds = d.as_secs(),
                            Event::Saved { partial, .. } => {
                                outcome = if partial { "partial" } else { "saved" }
                            }
                            _ => {}
                        }
                    })
                }));
                let mut guard = worker.lock().unwrap();
                guard.active = None;
                guard.error = match &run {
                    Ok(Ok(())) => None,
                    Ok(Err(error)) => Some(failure_reason(error)),
                    Err(_) => Some("Recording worker stopped unexpectedly."),
                };
                guard.outcome = Some(if matches!(run, Ok(Ok(()))) || outcome == "partial" {
                    outcome
                } else {
                    "failed"
                });
            });
        if let Err(e) = result {
            state.active = None;
            return Err(e.into());
        }
        Ok(state.status())
    }

    pub fn interrupt(&self) {
        if let Some(s) = &self.active {
            s.stop.store(true, Ordering::Release);
        }
    }
    pub fn active(&self) -> bool {
        self.active.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recording_diagnostics_are_safe_for_the_menu() {
        let reason = failure_reason(&anyhow::anyhow!(
            "No default microphone is available. Run sensei devices"
        ));
        assert!(reason.contains("system audio only"));
        let r = Recording {
            error: Some(reason),
            outcome: Some("failed"),
            ..Default::default()
        };
        assert_eq!(r.status()["error"], reason);
        assert!(
            !failure_reason(&anyhow::anyhow!("Cannot write to /private/fixture"))
                .contains("fixture")
        );
    }

    #[test]
    fn stale_stop_and_shutdown_leave_session_running() {
        let stop = Arc::new(AtomicBool::new(false));
        let r = Recording {
            active: Some(Session {
                id: "new".into(),
                stop: stop.clone(),
                started: true,
                seconds: 3,
            }),
            outcome: None,
            error: None,
        };
        let shutdown = AtomicBool::new(false);
        assert!(r.shutdown(&shutdown).is_err());
        assert!(!shutdown.load(Ordering::Acquire));
        assert!(r.stop(&json!({"id":"old"})).is_err());
        assert!(!stop.load(Ordering::Acquire));
        assert_eq!(r.stop(&json!({"id":"new"})).unwrap()["state"], "finalizing");
        assert!(stop.load(Ordering::Acquire));
    }
}
