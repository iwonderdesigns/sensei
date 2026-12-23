//! Bounded commands shared by the CLI and companion.
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{self, Read, Write},
    os::unix::{
        fs::{DirBuilderExt, MetadataExt, PermissionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

const IO_TIMEOUT: Duration = Duration::from_secs(2);
const MAX_FRAME: usize = 96;
pub(crate) const ACK_TIMEOUT: Duration = Duration::from_secs(5);

// Provider IDs can be file paths. Keep them out of the panel and process arguments.
pub(crate) fn fingerprint(id: &str) -> u128 {
    u128::from_be_bytes(Sha256::digest(id.as_bytes())[..16].try_into().unwrap())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Recording(i64),
    Note { destination: u128, id: u128 },
}

impl std::fmt::Display for Selection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Recording(id) => write!(f, "recording:{id}"),
            Self::Note { destination, id } => write!(f, "note:{destination:032x}:{id:032x}"),
        }
    }
}

impl std::str::FromStr for Selection {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let invalid = "Invalid companion selection";
        if let Some(id) = s.strip_prefix("recording:") {
            return id
                .parse::<i64>()
                .ok()
                .filter(|id| *id > 0)
                .map(Self::Recording)
                .ok_or(invalid);
        }
        let (destination, id) = s
            .strip_prefix("note:")
            .and_then(|s| s.split_once(':'))
            .ok_or(invalid)?;
        let parse = |part: &str| {
            if part.len() != 32 || !part.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(invalid);
            }
            u128::from_str_radix(part, 16).map_err(|_| invalid)
        };
        Ok(Self::Note {
            destination: parse(destination)?,
            id: parse(id)?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Ping,
    Show,
    Select(Selection),
    Toggle,
    Note,
    Memory,
    Record,
}

impl Action {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Ping => "ping",
            Self::Show => "show",
            Self::Select(_) => "select",
            Self::Toggle => "toggle",
            Self::Note => "note",
            Self::Memory => "memory",
            Self::Record => "record",
        }
    }
    fn parse(line: &str) -> Option<Self> {
        if let Some(target) = line.strip_prefix("v1 select ") {
            return target.parse().ok().map(Self::Select);
        }
        [
            Self::Ping,
            Self::Show,
            Self::Toggle,
            Self::Note,
            Self::Memory,
            Self::Record,
        ]
        .into_iter()
        .find(|a| line == format!("v1 {}", a.name()))
    }
}

pub(crate) struct Paths {
    pub(crate) catalog: PathBuf,
}

impl Paths {
    pub(crate) fn discover() -> io::Result<Self> {
        let path = std::env::var_os("SENSEI_CATALOG")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| dirs::home_dir().map(|h| h.join(".config/sensei/sensei.db")))
            .ok_or_else(|| io::Error::other("Missing home directory"))?;
        Self::new(&path)
    }
    pub(crate) fn new(path: &Path) -> io::Result<Self> {
        let path = std::path::absolute(path)?;
        fs::create_dir_all(
            path.parent()
                .ok_or_else(|| io::Error::other("Invalid catalog path"))?,
        )?;
        let catalog = match path.canonicalize() {
            Ok(path) => path,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                path.parent().unwrap().canonicalize()?.join(
                    path.file_name()
                        .ok_or_else(|| io::Error::other("Invalid catalog path"))?,
                )
            }
            Err(e) => return Err(e),
        };
        Ok(Self { catalog })
    }
    pub(crate) fn sidecar(&self, suffix: &str) -> PathBuf {
        let mut name = self.catalog.as_os_str().to_owned();
        name.push(suffix);
        PathBuf::from(name)
    }
    pub(crate) fn endpoint(&self) -> io::Result<PathBuf> {
        // A separate namespace keeps these commands away from the server socket.
        let uid = unsafe { libc::geteuid() };
        let dir = PathBuf::from(format!("/tmp/sensei-companion-{uid}"));
        private_directory(&dir, uid)?;
        let hash = format!(
            "{:x}",
            Sha256::digest(self.catalog.as_os_str().as_encoded_bytes())
        );
        Ok(dir.join(format!("{}.sock", &hash[..32])))
    }
}

fn private_directory(dir: &Path, uid: u32) -> io::Result<()> {
    if let Err(e) = fs::DirBuilder::new().mode(0o700).create(dir)
        && e.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(e);
    }
    let meta = dir.symlink_metadata()?;
    if !meta.is_dir() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "Unsafe companion socket directory",
        ));
    }
    Ok(())
}

// Darwin can reject timeout socket options after peer closure while bytes remain readable.
fn retry_until(
    deadline: Instant,
    mut operation: impl FnMut() -> io::Result<usize>,
) -> io::Result<usize> {
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        match operation() {
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(remaining.min(Duration::from_millis(1)));
            }
            result => return result,
        }
    }
}

fn write_frame(stream: &mut UnixStream, mut bytes: &[u8], timeout: Duration) -> io::Result<()> {
    stream.set_nonblocking(true)?;
    let deadline = Instant::now() + timeout;
    while !bytes.is_empty() {
        let written = retry_until(deadline, || stream.write(bytes))?;
        if written == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        bytes = &bytes[written..];
    }
    Ok(())
}

fn line(stream: &mut UnixStream, timeout: Duration) -> io::Result<String> {
    stream.set_nonblocking(true)?;
    let deadline = Instant::now() + timeout;
    let mut bytes = Vec::new();
    loop {
        let mut byte = [0];
        if retry_until(deadline, || stream.read(&mut byte))? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        if byte[0] == b'\n' {
            break;
        }
        if bytes.len() == MAX_FRAME {
            return Err(io::ErrorKind::InvalidData.into());
        }
        bytes.push(byte[0]);
    }
    String::from_utf8(bytes).map_err(|_| io::ErrorKind::InvalidData.into())
}

/// Once this starts writing, an error is ambiguous. Callers must not retry it.
pub(crate) fn request(mut stream: UnixStream, action: Action) -> io::Result<String> {
    let frame = match action {
        Action::Select(target) => format!("v1 select {target}\n"),
        _ => format!("v1 {}\n", action.name()),
    };
    write_frame(&mut stream, frame.as_bytes(), IO_TIMEOUT)?;
    line(&mut stream, ACK_TIMEOUT)
}

pub(crate) struct Listener {
    path: PathBuf,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl Listener {
    /// The caller must hold the catalog's instance lock before replacing a stale socket.
    pub(crate) fn bind(
        path: PathBuf,
        dispatch: impl Fn(Action) -> &'static str + Send + 'static,
    ) -> io::Result<Self> {
        match path.symlink_metadata() {
            Ok(_) => fs::remove_file(&path)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        let listener = UnixListener::bind(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        let worker = thread::Builder::new()
            .name("companion-commands".into())
            .spawn(move || {
                while !stopped.load(Ordering::Acquire) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            let response = match line(&mut stream, IO_TIMEOUT)
                                .ok()
                                .and_then(|s| Action::parse(&s))
                            {
                                Some(action) => dispatch(action),
                                None => "invalid",
                            };
                            let _ = write_frame(
                                &mut stream,
                                format!("{response}\n").as_bytes(),
                                IO_TIMEOUT,
                            );
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(10))
                        }
                        Err(_) => break,
                    }
                }
            })?;
        Ok(Self {
            path,
            stop,
            worker: Some(worker),
        })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalog_aliases_share_an_endpoint_and_other_catalogs_do_not() {
        let dir = tempfile::tempdir().unwrap();
        let catalog = dir.path().join("test.db");
        let paths = Paths::new(&catalog).unwrap();
        let before_creation = paths.endpoint().unwrap();
        fs::write(&catalog, []).unwrap();
        let alias = dir.path().join("alias.db");
        std::os::unix::fs::symlink(&catalog, &alias).unwrap();
        assert_eq!(
            before_creation,
            Paths::new(&alias).unwrap().endpoint().unwrap()
        );
        assert_eq!(
            paths.sidecar(".desktop.lock"),
            Paths::new(&alias).unwrap().sidecar(".desktop.lock")
        );
        assert_ne!(
            before_creation,
            Paths::new(&dir.path().join("other.db"))
                .unwrap()
                .endpoint()
                .unwrap()
        );
        assert!(before_creation.as_os_str().len() < 104);
    }
    #[test]
    fn private_directories_reject_symlinks_and_shared_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let uid = unsafe { libc::geteuid() };
        let private = dir.path().join("private");
        private_directory(&private, uid).unwrap();
        let alias = dir.path().join("alias");
        std::os::unix::fs::symlink(&private, &alias).unwrap();
        assert!(private_directory(&alias, uid).is_err());
        fs::set_permissions(&private, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(private_directory(&private, uid).is_err());
    }
    #[test]
    fn listener_recovers_stale_sockets_and_dispatches_concurrent_requests_once() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("commands.sock");
        drop(UnixListener::bind(&socket).unwrap());
        let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let dispatched = count.clone();
        let listener = Listener::bind(socket.clone(), move |_| {
            dispatched.fetch_add(1, Ordering::Relaxed);
            "ok"
        })
        .unwrap();
        assert_eq!(socket.symlink_metadata().unwrap().mode() & 0o777, 0o600);
        let workers: Vec<_> = (0..12)
            .map(|_| {
                let socket = socket.clone();
                thread::spawn(move || {
                    request(UnixStream::connect(socket).unwrap(), Action::Memory).unwrap()
                })
            })
            .collect();
        for worker in workers {
            assert_eq!(worker.join().unwrap(), "ok");
        }
        assert_eq!(count.load(Ordering::Relaxed), 12);
        drop(listener);
        assert!(!socket.exists());
    }
    #[test]
    fn a_lost_acknowledgement_does_not_replay_the_action() {
        let (mut server, client) = UnixStream::pair().unwrap();
        let worker = thread::spawn(move || {
            assert_eq!(line(&mut server, IO_TIMEOUT).unwrap(), "v1 record");
            // Close after accepting the action, before acknowledging it.
        });
        assert!(request(client, Action::Record).is_err());
        worker.join().unwrap();
    }
    #[test]
    fn buffered_acknowledgements_survive_peer_closure() {
        let (mut server, mut client) = UnixStream::pair().unwrap();
        server.write_all(b"ok\n").unwrap();
        drop(server);
        assert_eq!(line(&mut client, IO_TIMEOUT).unwrap(), "ok");
    }

    #[test]
    fn silent_peers_and_partial_frames_obey_the_total_read_deadline() {
        for partial in [false, true] {
            let (mut server, mut client) = UnixStream::pair().unwrap();
            let stop = Arc::new(AtomicBool::new(false));
            let stopped = stop.clone();
            let worker = thread::spawn(move || {
                while !stopped.load(Ordering::Acquire) {
                    if partial && server.write_all(b"x").is_err() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(5));
                }
            });
            let start = Instant::now();
            let result = line(&mut client, Duration::from_millis(40));
            stop.store(true, Ordering::Release);
            worker.join().unwrap();
            assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
            assert!(start.elapsed() < Duration::from_secs(1));
        }
    }

    #[test]
    fn a_peer_that_does_not_read_bounds_even_a_partially_delivered_write() {
        let (mut server, mut client) = UnixStream::pair().unwrap();
        let start = Instant::now();
        let result = write_frame(
            &mut client,
            &vec![b'x'; 8 * 1024 * 1024],
            Duration::from_millis(40),
        );
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::TimedOut);
        assert!(start.elapsed() < Duration::from_secs(1));
        let mut byte = [0];
        server.set_nonblocking(true).unwrap();
        assert_eq!(server.read(&mut byte).unwrap(), 1);
        assert_eq!(byte, [b'x']);
    }

    #[test]
    fn selections_round_trip_through_the_command_socket() {
        let dir = tempfile::tempdir().unwrap();
        let socket = dir.path().join("commands.sock");
        let (tx, rx) = std::sync::mpsc::channel();
        let _listener = Listener::bind(socket.clone(), move |action| {
            tx.send(action).unwrap();
            "ok"
        })
        .unwrap();
        for target in [
            Selection::Recording(i64::MAX),
            Selection::Note {
                destination: fingerprint("work"),
                id: fingerprint("folder/file.md"),
            },
        ] {
            let action = Action::Select(target);
            assert_eq!(
                request(UnixStream::connect(&socket).unwrap(), action).unwrap(),
                "ok"
            );
            assert_eq!(rx.try_recv().unwrap(), action);
        }
    }

    #[test]
    fn protocol_accepts_only_valid_versioned_actions() {
        for action in [
            Action::Ping,
            Action::Show,
            Action::Toggle,
            Action::Note,
            Action::Memory,
            Action::Record,
        ] {
            assert_eq!(
                Action::parse(&format!("v1 {}", action.name())),
                Some(action)
            );
        }
        for input in [
            "record",
            "v2 record",
            "v1 quit",
            "v1 note extra",
            "v1 select recording:0",
            "v1 select note:work:private-id",
            "v1 note\nv1 record",
        ] {
            assert_eq!(Action::parse(input), None);
        }
    }
    #[test]
    fn bounded_frames_reject_truncation_and_oversize() {
        for bytes in [b"v1 note".as_slice(), &[b'x'; MAX_FRAME + 1]] {
            let (mut reader, mut writer) = UnixStream::pair().unwrap();
            writer.write_all(bytes).unwrap();
            drop(writer);
            assert!(line(&mut reader, IO_TIMEOUT).is_err());
        }
    }
    #[test]
    fn requests_wait_for_dispatch_acknowledgement() {
        let (reader, writer) = UnixStream::pair().unwrap();
        let worker = thread::spawn(move || request(writer, Action::Note).unwrap());
        let mut reader = reader;
        assert_eq!(line(&mut reader, IO_TIMEOUT).unwrap(), "v1 note");
        writeln!(reader, "ok").unwrap();
        assert_eq!(worker.join().unwrap(), "ok");
    }
}
