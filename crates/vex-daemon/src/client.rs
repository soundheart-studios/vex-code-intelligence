//! The blocking client the CLI and MCP adapters use: connect, say hello,
//! send requests. No async runtime needed on the client side.

use crate::protocol::{Request, Response, SCHEMA};
#[cfg(unix)]
use crate::protocol::{read_frame, write_frame};
use std::io;
#[cfg(unix)]
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

/// A connection that has completed the handshake.
#[cfg(unix)]
#[derive(Debug)]
pub struct Conn {
    stream: UnixStream,
    pub daemon_version: String,
    pub pid: u32,
}

/// A connection that has completed the handshake. On Windows the pipe is
/// driven by a private single-threaded runtime, which also gives reads the
/// timeouts a unix socket has natively.
#[cfg(windows)]
#[derive(Debug)]
pub struct Conn {
    runtime: tokio::runtime::Runtime,
    pipe: tokio::net::windows::named_pipe::NamedPipeClient,
    timeout: std::cell::Cell<Option<Duration>>,
    pub daemon_version: String,
    pub pid: u32,
}

#[derive(Debug)]
pub enum Connect {
    Ready(Conn),
    /// No socket, or a stale one nobody listens on.
    NotRunning,
    /// The daemon is another version; it is draining and will exit.
    Mismatch {
        daemon_version: String,
    },
    Failed(String),
}

/// How long a handshake may take before the daemon counts as unresponsive.
const HANDSHAKE: Duration = Duration::from_secs(5);

#[cfg(unix)]
pub fn connect(socket: &Path, version: &str) -> Connect {
    let mut stream = match UnixStream::connect(socket) {
        Ok(s) => s,
        Err(e)
            if matches!(
                e.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) =>
        {
            return Connect::NotRunning;
        }
        Err(e) => return Connect::Failed(e.to_string()),
    };
    let _ = stream.set_read_timeout(Some(HANDSHAKE));
    let hello = Request::Hello {
        version: version.to_string(),
        schema: SCHEMA,
    };
    let answer = write_frame(&mut stream, &hello).and_then(|_| read_frame(&mut stream));
    let _ = stream.set_read_timeout(None);
    match answer {
        Ok(Response::Welcome { version, pid, .. }) => Connect::Ready(Conn {
            stream,
            daemon_version: version,
            pid,
        }),
        Ok(Response::Mismatch { daemon_version, .. }) => Connect::Mismatch { daemon_version },
        Ok(other) => Connect::Failed(format!("unexpected handshake answer: {other:?}")),
        Err(e) => Connect::Failed(e.to_string()),
    }
}

#[cfg(unix)]
impl Conn {
    pub fn request(&mut self, req: &Request) -> io::Result<Response> {
        write_frame(&mut self.stream, req)?;
        read_frame(&mut self.stream)
    }

    /// Bound how long a request may wait for its answer.
    pub fn set_timeout(&self, limit: Option<Duration>) -> io::Result<()> {
        self.stream.set_read_timeout(limit)
    }
}

#[cfg(windows)]
fn is_not_running(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
    )
}

#[cfg(windows)]
pub fn connect(socket: &Path, version: &str) -> Connect {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => return Connect::Failed(e.to_string()),
    };
    // Opening registers the pipe with the runtime's reactor.
    let mut pipe = match runtime.block_on(async { crate::pipe::open(socket) }) {
        Ok(p) => p,
        Err(e) if is_not_running(&e) => return Connect::NotRunning,
        Err(e) => return Connect::Failed(e.to_string()),
    };
    let hello = Request::Hello {
        version: version.to_string(),
        schema: SCHEMA,
    };
    let answer = runtime.block_on(within(Some(HANDSHAKE), async {
        crate::protocol::write_frame_async(&mut pipe, &hello).await?;
        crate::protocol::read_frame_async(&mut pipe).await
    }));
    match answer {
        Ok(Response::Welcome { version, pid, .. }) => Connect::Ready(Conn {
            runtime,
            pipe,
            timeout: std::cell::Cell::new(None),
            daemon_version: version,
            pid,
        }),
        Ok(Response::Mismatch { daemon_version, .. }) => Connect::Mismatch { daemon_version },
        Ok(other) => Connect::Failed(format!("unexpected handshake answer: {other:?}")),
        Err(e) => Connect::Failed(e.to_string()),
    }
}

/// Run `work`, failing with `TimedOut` after `limit` (as a unix socket read
/// timeout would).
#[cfg(windows)]
async fn within<T>(
    limit: Option<Duration>,
    work: impl std::future::Future<Output = io::Result<T>>,
) -> io::Result<T> {
    match limit {
        None => work.await,
        Some(limit) => tokio::time::timeout(limit, work)
            .await
            .unwrap_or_else(|_| Err(io::Error::from(io::ErrorKind::TimedOut))),
    }
}

#[cfg(windows)]
impl Conn {
    pub fn request(&mut self, req: &Request) -> io::Result<Response> {
        let pipe = &mut self.pipe;
        self.runtime.block_on(within(self.timeout.get(), async {
            crate::protocol::write_frame_async(pipe, req).await?;
            crate::protocol::read_frame_async(pipe).await
        }))
    }

    /// Bound how long a request may wait for its answer.
    pub fn set_timeout(&self, limit: Option<Duration>) -> io::Result<()> {
        self.timeout.set(limit);
        Ok(())
    }
}
