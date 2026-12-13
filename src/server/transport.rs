use super::Server;
#[cfg(unix)]
mod unix {
    use super::*;
    use std::{
        fs, io,
        os::unix::fs::{DirBuilderExt, MetadataExt},
        path::PathBuf,
    };
    use tokio::net::{UnixListener, UnixStream};

    fn endpoint(server: &Server) -> io::Result<PathBuf> {
        use sha2::{Digest, Sha256};
        let path = server
            .pid
            .parent()
            .unwrap()
            .canonicalize()?
            .join(server.pid.file_name().unwrap());
        let hash = format!("{:x}", Sha256::digest(path.as_os_str().as_encoded_bytes()));
        // Keep the socket below the platform's sockaddr_un path limit.
        let uid = unsafe { libc::geteuid() };
        let dir = PathBuf::from(format!("/tmp/sensei-{uid}"));
        if let Err(e) = fs::DirBuilder::new().mode(0o700).create(&dir)
            && e.kind() != io::ErrorKind::AlreadyExists
        {
            return Err(e);
        }
        let meta = dir.symlink_metadata()?;
        if !meta.is_dir() || meta.uid() != uid || meta.mode() & 0o077 != 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "Unsafe Sensei socket directory",
            ));
        }
        Ok(dir.join(format!("{}.sock", &hash[..32])))
    }

    pub(crate) struct Listener(UnixListener, PathBuf);
    impl Listener {
        pub(crate) fn bind(server: &Server) -> io::Result<Self> {
            let path = endpoint(server)?;
            if path.try_exists()? {
                fs::remove_file(&path)?;
            }
            Ok(Self(UnixListener::bind(&path)?, path))
        }
        pub(crate) async fn accept(&mut self) -> io::Result<UnixStream> {
            Ok(self.0.accept().await?.0)
        }
    }
    impl Drop for Listener {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.1);
        }
    }
    pub(crate) async fn connect(server: &Server) -> io::Result<UnixStream> {
        UnixStream::connect(endpoint(server)?).await
    }
}
#[cfg(unix)]
pub(super) use unix::*;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(super) use windows::*;
