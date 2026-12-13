use super::Server;
use std::{io, os::windows::io::AsRawHandle, time::Duration};
use tokio::net::windows::named_pipe::{
    ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::{
        Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW, SECURITY_ATTRIBUTES,
    },
    System::Pipes::GetNamedPipeServerProcessId,
};

pub(crate) struct Listener(NamedPipeServer, String);

fn create(name: &str, first: bool) -> io::Result<NamedPipeServer> {
    // Protected DACL with full access for the pipe owner only.
    let sddl: Vec<u16> = "D:P(A;;GA;;;OW)\0".encode_utf16().collect();
    let mut descriptor = std::ptr::null_mut();
    // SAFETY: sddl is NUL terminated. The allocated descriptor stays live
    // through CreateNamedPipeW and is released on either result.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            1,
            &mut descriptor,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        let mut attrs = SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor,
            bInheritHandle: 0,
        };
        let result = ServerOptions::new()
            .reject_remote_clients(true)
            .first_pipe_instance(first)
            .create_with_security_attributes_raw(name, (&raw mut attrs).cast());
        LocalFree(descriptor);
        result
    }
}

fn name(pid: u32) -> String {
    format!(r"\\.\pipe\sensei-{pid}")
}

impl Listener {
    pub(crate) fn bind(_: &Server) -> io::Result<Self> {
        let name = name(std::process::id());
        Ok(Self(create(&name, true)?, name))
    }
    pub(crate) async fn accept(&mut self) -> io::Result<NamedPipeServer> {
        self.0.connect().await?;
        Ok(std::mem::replace(&mut self.0, create(&self.1, false)?))
    }
}

pub(crate) async fn connect(server: &Server) -> io::Result<NamedPipeClient> {
    let pid = server.pid().ok_or(io::ErrorKind::NotConnected)?;
    for _ in 0..100 {
        match ClientOptions::new().open(name(pid)) {
            Ok(pipe) => {
                let mut actual = 0;
                // SAFETY: pipe owns a live handle and actual is writable.
                if unsafe { GetNamedPipeServerProcessId(pipe.as_raw_handle(), &mut actual) } == 0
                    || actual != pid
                {
                    return Err(io::ErrorKind::PermissionDenied.into());
                }
                return Ok(pipe);
            }
            Err(e) if e.raw_os_error() == Some(231) => {
                tokio::time::sleep(Duration::from_millis(20)).await
            }
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::TimedOut.into())
}
