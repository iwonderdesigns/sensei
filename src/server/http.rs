//! HTTP/1 framing is independent of the local stream implementation.
use super::{Server, binary, desktop, detached, recordings::Recording, transport};
use crate::{
    catalog::{Catalog, knowledge},
    memory,
};
use anyhow::{Context, Result, ensure};
use http_body_util::{BodyExt, Full, Limited};
use hyper::{
    Request, Response,
    body::{Bytes, Incoming},
    service::service_fn,
};
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};
use std::{
    convert::Infallible,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

#[derive(Clone)]
struct Model(Arc<Mutex<memory::Embed>>);

impl Model {
    fn handle(&self) -> memory::Embed {
        let model = self.clone();
        Box::new(move |text| {
            let mut embed = model
                .0
                .lock()
                .map_err(|_| anyhow::anyhow!("Embedding unavailable"))?;
            embed(text)
        })
    }
}

struct Backend {
    recording: Arc<Mutex<Recording>>,
    memory: Mutex<memory::MemoryStore>,
    index: Mutex<Catalog>,
    snapshot: Mutex<Catalog>,
    model: Model,
    pending: std::sync::mpsc::Sender<knowledge::Row>,
    stop: Arc<AtomicBool>,
}

impl Backend {
    fn dispatch(&self, path: &str, body: Value) -> Result<Value> {
        match path {
            "/v1/status" => Ok(
                json!({"pid":std::process::id(),"version":crate::cli::VERSION,"notes":true,"recording":crate::backend::available()}),
            ),
            "/v1/server/stop" => self.recording.lock().unwrap().shutdown(&self.stop),
            "/v1/notes/destinations" => {
                Ok(desktop::destinations(&crate::notes::config::Config::open()?))
            }
            "/v1/notes" => {
                desktop::create(body).map_err(|_| anyhow::anyhow!("Note creation failed"))
            }
            "/v1/recordings/start" => {
                Recording::start(self.recording.clone(), self.stop.clone(), body)
            }
            "/v1/recordings/status" => Ok(self.recording.lock().unwrap().status()),
            "/v1/recordings/stop" => self.recording.lock().unwrap().stop(&body),
            "/v1/index/status" | "/v1/index/queue" | "/v1/index/command" => {
                let command = if path.ends_with("/status") {
                    knowledge::Command::Status
                } else {
                    serde_json::from_value(body)?
                };
                // Status stays responsive during a long manual provider sync.
                let connection = if matches!(command, knowledge::Command::Status) {
                    &self.snapshot
                } else {
                    &self.index
                };
                let db = connection
                    .lock()
                    .map_err(|_| anyhow::anyhow!("Index unavailable"))?;
                Ok(serde_json::to_value(command.execute(
                    &db,
                    &mut self.model.handle(),
                    (path == "/v1/index/queue").then_some(&self.pending),
                )?)?)
            }
            _ => self
                .memory
                .lock()
                .map_err(|_| anyhow::anyhow!("Memory unavailable"))?
                .dispatch(path, body),
        }
    }

    async fn respond(self: Arc<Self>, req: Request<Incoming>) -> Result<Value> {
        let path = req.uri().path().to_owned();
        let read = matches!(
            path.as_str(),
            "/v1/status" | "/v1/index/status" | "/v1/notes/destinations" | "/v1/recordings/status"
        );
        ensure!(
            req.method() == if read { "GET" } else { "POST" },
            "Invalid method"
        );
        let bytes = tokio::time::timeout(
            Duration::from_secs(10),
            Limited::new(req.into_body(), 64 * 1024).collect(),
        )
        .await?
        .map_err(|_| anyhow::anyhow!("Invalid request body"))?
        .to_bytes();
        let body = if read {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).context("Invalid JSON")?
        };
        tokio::task::spawn_blocking(move || self.dispatch(&path, body)).await?
    }
}

pub(super) async fn serve(server: &Server, stop: Arc<AtomicBool>) -> Result<()> {
    let model = Model(Arc::new(Mutex::new(memory::local_embedder())));
    let (pending, requests) = std::sync::mpsc::channel();
    let backend = Arc::new(Backend {
        recording: Default::default(),
        pending,
        memory: Mutex::new(memory::MemoryStore::new(
            Catalog::open_default()?,
            model.handle(),
        )),
        index: Mutex::new(Catalog::open_default()?),
        snapshot: Mutex::new(Catalog::open_default()?),
        model: model.clone(),
        stop: stop.clone(),
    });
    let db = Catalog::open_default()?;
    let mut listener = transport::Listener::bind(server)?;
    let pid = std::process::id();
    std::fs::write(&server.pid, pid.to_string())?;
    println!("Sensei server running (PID {pid})");
    let shutdown = stop.clone();
    let scheduler = tokio::task::spawn_blocking(move || {
        let mut embed = model.handle();
        let stopping = || shutdown.load(Ordering::Acquire);
        let mut next = std::time::Instant::now();
        while !stopping() {
            if next <= std::time::Instant::now() {
                let _ = knowledge::sync_due(&db, &mut embed, stopping);
                next = std::time::Instant::now() + Duration::from_secs(3);
            }
            if let Ok(row) = requests.recv_timeout(Duration::from_millis(200)) {
                let _ = knowledge::work(&db, &row, &mut embed);
            }
        }
    });
    let mut tasks = tokio::task::JoinSet::new();
    let mut executable = binary::Watch::current();
    let mut checked = std::time::Instant::now();
    let result = loop {
        if stop.load(Ordering::Acquire) {
            break Ok(());
        }
        if checked.elapsed() >= REPLACEMENT_CHECK {
            checked = std::time::Instant::now();
            replace_when_updated(executable.as_mut(), &backend, pid);
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(100)) => (),
            _ = tasks.join_next(), if !tasks.is_empty() => (),
            stream = listener.accept(), if tasks.len()<64 => {
                let stream = match stream { Ok(s)=>s,Err(e)=>break Err(e.into()) };
                let state = backend.clone();
                tasks.spawn(handle(stream, state));
            }
        }
    };
    stop.store(true, Ordering::Release);
    drop(listener);
    backend.recording.lock().unwrap().interrupt();
    while backend.recording.lock().unwrap().active() {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    scheduler.await?;
    let _ = tokio::time::timeout(Duration::from_secs(10), async {
        while tasks.join_next().await.is_some() {}
    })
    .await;
    result
}

/// How often the server checks whether an update replaced its executable.
const REPLACEMENT_CHECK: Duration = Duration::from_secs(5);

/// Once an update replaces the executable, have the new one restart this
/// server, but never during a recording. `server replace` stops this server
/// through its API, so the usual shutdown still runs.
fn replace_when_updated(executable: Option<&mut binary::Watch>, backend: &Backend, pid: u32) {
    let Some(executable) = executable else {
        return;
    };
    if !executable.replaced() || backend.recording.lock().unwrap().active() {
        return;
    }
    if let Ok(mut child) = detached(executable.path(), &["server", "replace", &pid.to_string()]) {
        std::thread::spawn(move || {
            let _ = child.wait();
        });
    }
    // Try once per replacement. A failed restart leaves this server running.
    executable.accept();
}

async fn handle(
    stream: impl tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    state: Arc<Backend>,
) {
    let service = service_fn(move |req| {
        let state = state.clone();
        async move {
            let (code, value) = match state.respond(req).await {
                Ok(v) => (200, v),
                Err(e) => (400, json!({"error":e.to_string()})),
            };
            Ok::<_, Infallible>(
                Response::builder()
                    .status(code)
                    .header("Content-Type", "application/json")
                    .header("Cache-Control", "no-store")
                    .body(Full::new(Bytes::from(value.to_string())))
                    .unwrap(),
            )
        }
    });
    let _ = hyper::server::conn::http1::Builder::new()
        .keep_alive(false)
        .timer(hyper_util::rt::TokioTimer::new())
        .header_read_timeout(Duration::from_secs(10))
        .serve_connection(TokioIo::new(stream), service)
        .await;
}

pub(super) async fn call(server: &Server, path: &str, body: Value) -> Result<Value> {
    let stream = transport::connect(server).await?;
    let (mut sender, connection) =
        hyper::client::conn::http1::handshake(TokioIo::new(stream)).await?;
    tokio::spawn(async move {
        let _ = connection.await;
    });
    let read = path.ends_with("/status") || path == "/v1/notes/destinations";
    let req = Request::builder()
        .uri(path)
        .method(if read { "GET" } else { "POST" })
        .header("Host", "localhost")
        .header("Content-Type", "application/json")
        .body(Full::new(if read {
            Bytes::new()
        } else {
            Bytes::from(serde_json::to_vec(&body)?)
        }))?;
    let response = sender.send_request(req).await?;
    let ok = response.status().is_success();
    let bytes = Limited::new(response.into_body(), 16 * 1024 * 1024)
        .collect()
        .await
        .map_err(|_| anyhow::anyhow!("Invalid server response"))?
        .to_bytes();
    let value: Value = serde_json::from_slice(&bytes)?;
    ensure!(
        ok,
        "{}",
        value["error"].as_str().unwrap_or("Server request failed")
    );
    Ok(value)
}
