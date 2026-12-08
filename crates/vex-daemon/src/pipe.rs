//! Windows transport: a named pipe stands in for the unix socket. Only
//! compiled on Windows; macOS and Linux keep the unix socket untouched.
//!
//! The pipe is local-only (remote clients are refused) and created with
//! `first_pipe_instance`, so the daemon fails to start rather than share a
//! name someone else already holds. The pipe's default access control lets
//! other accounts open it read-only at most, so they can never send the
//! `hello` the daemon waits for.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tokio::net::windows::named_pipe::{
    ClientOptions, NamedPipeClient, NamedPipeServer, ServerOptions,
};

/// The pipe namespace, as a directory `read_dir` can list.
const NAMESPACE: &str = r"\\.\pipe\";

/// `ERROR_PIPE_BUSY`: every instance is taken; another is moments away.
const PIPE_BUSY: i32 = 231;

/// The daemon pipe for a VEX_HOME: one name per home, the same for every
/// vex version, short enough for any limit.
pub fn default_pipe(home: &Path) -> PathBuf {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(home.as_os_str().as_encoded_bytes());
    let hex: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    PathBuf::from(format!("{NAMESPACE}vex-{hex}"))
}

/// Whether a pipe of that name exists, without connecting to it (a probe
/// that connected would use up an instance the daemon is waiting on).
pub fn exists(pipe: &Path) -> bool {
    let Some(name) = pipe
        .to_str()
        .and_then(|p| p.strip_prefix(NAMESPACE))
        .map(OsString::from)
    else {
        return false;
    };
    let Ok(entries) = std::fs::read_dir(NAMESPACE) else {
        return false;
    };
    entries
        .filter_map(Result::ok)
        .any(|e| e.file_name().eq_ignore_ascii_case(&name))
}

/// The server side: one waiting instance at a time, replaced as each
/// client connects.
pub struct Listener {
    name: PathBuf,
    next: NamedPipeServer,
}

impl Listener {
    pub fn bind(name: &Path) -> io::Result<Listener> {
        let next = ServerOptions::new()
            .first_pipe_instance(true)
            .reject_remote_clients(true)
            .create(name)?;
        Ok(Listener {
            name: name.to_path_buf(),
            next,
        })
    }

    /// Wait for a client. Cancel-safe: dropping the future leaves the
    /// waiting instance in place.
    pub async fn accept(&mut self) -> io::Result<NamedPipeServer> {
        self.next.connect().await?;
        let fresh = ServerOptions::new()
            .reject_remote_clients(true)
            .create(&self.name)?;
        Ok(std::mem::replace(&mut self.next, fresh))
    }
}

/// How long a client waits for a free instance before giving up.
const BUSY_WAIT: Duration = Duration::from_secs(2);

/// Open the pipe, waiting out brief `ERROR_PIPE_BUSY` spells.
pub fn open(name: &Path) -> io::Result<NamedPipeClient> {
    let deadline = Instant::now() + BUSY_WAIT;
    loop {
        match ClientOptions::new().open(name) {
            Err(e) if e.raw_os_error() == Some(PIPE_BUSY) && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            other => return other,
        }
    }
}
