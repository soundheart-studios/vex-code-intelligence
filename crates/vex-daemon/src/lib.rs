//! The daemon: socket server, version handshake, scheduler, watchers and idle exit.

pub mod client;
#[cfg(windows)]
mod pipe;
pub mod protocol;
pub mod scheduler;
pub mod server;
pub mod watch;
