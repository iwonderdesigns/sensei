//! Notice when an update replaces the executable a long-running process
//! started from. The process keeps running its old code until it restarts.
//!
//! The desktop companion compiles this file too, so it uses only std.
use std::{fs, path::PathBuf, time::SystemTime};

/// What changes when an installer writes or renames a new file into place.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Identity {
    len: u64,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    inode: (u64, u64),
}

fn identity(path: &std::path::Path) -> Option<Identity> {
    // Follow links, such as Homebrew's bin/sensei, to the file they name now.
    let metadata = fs::metadata(path).ok()?;
    Some(Identity {
        len: metadata.len(),
        modified: metadata.modified().ok(),
        #[cfg(unix)]
        inode: {
            use std::os::unix::fs::MetadataExt;
            (metadata.dev(), metadata.ino())
        },
    })
}

pub struct Watch {
    /// The path this process started from. Linux reports a replaced running
    /// executable as deleted, so it is recorded once, at startup.
    path: PathBuf,
    running: Identity,
    seen: Option<Identity>,
}

impl Watch {
    pub fn current() -> Option<Self> {
        let path = std::env::current_exe().ok()?;
        Self::new(path)
    }

    fn new(path: PathBuf) -> Option<Self> {
        let running = identity(&path)?;
        Some(Self {
            path,
            running,
            seen: None,
        })
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    /// Whether a different file has been in place for two checks in a row,
    /// so a file still being written is never run. Call it every few seconds.
    pub fn replaced(&mut self) -> bool {
        // A missing file may be mid-replacement, or gone for good.
        let current = identity(&self.path).filter(|current| *current != self.running);
        let stable = current.is_some() && current == self.seen;
        self.seen = current;
        stable
    }

    /// Stop reporting the replacement just acted on.
    pub fn accept(&mut self) {
        if let Some(seen) = self.seen.take() {
            self.running = seen;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Watch;

    #[test]
    fn reports_a_replacement_once_it_is_stable() {
        let dir = std::env::temp_dir().join(format!("sensei-binary-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sensei");
        std::fs::write(&path, "old").unwrap();
        let mut watch = Watch::new(path.clone()).unwrap();
        assert!(!watch.replaced());

        let staged = dir.join("staged");
        std::fs::write(&staged, "newer").unwrap();
        std::fs::rename(&staged, &path).unwrap();
        assert!(
            !watch.replaced(),
            "the first sighting may be a partial write"
        );
        assert!(watch.replaced());
        assert!(watch.replaced(), "keeps reporting until accepted");
        watch.accept();
        assert!(!watch.replaced());
        assert!(!watch.replaced());

        std::fs::remove_file(&path).unwrap();
        assert!(!watch.replaced());
        assert!(!watch.replaced());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
