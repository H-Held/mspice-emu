// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Transports of DRAFT.md section 2: TCP on loopback, Unix socket (not
//! Windows), Windows named pipe (Windows only).

use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

#[cfg(windows)]
mod pipe;

/// Parsed `--listen` value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListenSpec {
    Tcp(SocketAddr),
    Unix(std::path::PathBuf),
    Pipe(String),
}

impl ListenSpec {
    /// Parses `tcp:<ip>:<port>`, `unix:<path>`, `pipe:<name>`. The error is
    /// the reason text for `EMU006`.
    pub fn parse(text: &str) -> Result<Self, String> {
        if let Some(addr) = text.strip_prefix("tcp:") {
            let parsed: SocketAddr = addr.parse().map_err(|_| {
                format!("invalid listen address '{text}'; expected tcp:<ip>:<port>, unix:<path> or pipe:<name>")
            })?;
            if !parsed.ip().is_loopback() {
                return Err(format!("listen address '{addr}' is not a loopback address"));
            }
            return Ok(Self::Tcp(parsed));
        }
        if let Some(path) = text.strip_prefix("unix:")
            && !path.is_empty()
        {
            if cfg!(windows) {
                return Err("unix sockets are not supported on Windows".to_string());
            }
            return Ok(Self::Unix(path.into()));
        }
        if let Some(name) = text.strip_prefix("pipe:") {
            let valid = !name.is_empty()
                && name.len() <= 200
                && !name.contains(['\\', '/'])
                && !name.chars().any(char::is_control);
            if !valid {
                return Err(format!("invalid pipe name '{name}'"));
            }
            if !cfg!(windows) {
                return Err("named pipes are supported on Windows only".to_string());
            }
            return Ok(Self::Pipe(name.to_string()));
        }
        Err(format!(
            "invalid listen address '{text}'; expected tcp:<ip>:<port>, unix:<path> or pipe:<name>"
        ))
    }
}

/// One accepted connection: a reader for the reader thread, a writer, and a
/// way to unblock the reader at the end.
pub struct Connection {
    pub reader: Box<dyn Read + Send>,
    pub writer: Box<dyn Write + Send>,
    pub shutdown: Box<dyn FnMut() + Send>,
}

impl std::fmt::Debug for Connection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Connection")
    }
}

#[derive(Debug)]
enum Inner {
    Tcp(TcpListener),
    #[cfg(unix)]
    Unix(std::os::unix::net::UnixListener, std::path::PathBuf),
    #[cfg(windows)]
    Pipe(pipe::PipeServer),
}

/// A listening endpoint.
#[derive(Debug)]
pub struct Listener {
    inner: Inner,
    spec: String,
}

impl Listener {
    /// Binds the address. Errors are OS errors.
    pub fn bind(spec: &ListenSpec) -> io::Result<Self> {
        match spec {
            ListenSpec::Tcp(addr) => {
                let listener = TcpListener::bind(addr)?;
                let local = listener.local_addr()?;
                Ok(Self {
                    inner: Inner::Tcp(listener),
                    spec: format!("tcp:{local}"),
                })
            }
            #[cfg(unix)]
            ListenSpec::Unix(path) => {
                let listener = std::os::unix::net::UnixListener::bind(path)?;
                Ok(Self {
                    inner: Inner::Unix(listener, path.clone()),
                    spec: format!("unix:{}", path.display()),
                })
            }
            #[cfg(windows)]
            ListenSpec::Pipe(name) => Ok(Self {
                inner: Inner::Pipe(pipe::PipeServer::create(name)?),
                spec: format!("pipe:{name}"),
            }),
            #[allow(unreachable_patterns)]
            _ => Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "transport not supported on this system",
            )),
        }
    }

    /// Address actually bound, in `--listen` form (TCP port 0 resolved).
    pub fn spec(&self) -> &str {
        &self.spec
    }

    /// Waits for the first client.
    pub fn accept(&self) -> io::Result<Connection> {
        match &self.inner {
            Inner::Tcp(listener) => {
                let (stream, _) = listener.accept()?;
                tcp_connection(stream)
            }
            #[cfg(unix)]
            Inner::Unix(listener, _) => {
                let (stream, _) = listener.accept()?;
                let reader = stream.try_clone()?;
                let closer = stream.try_clone()?;
                Ok(Connection {
                    reader: Box::new(reader),
                    writer: Box::new(stream),
                    shutdown: Box::new(move || {
                        let _ = closer.shutdown(std::net::Shutdown::Both);
                    }),
                })
            }
            #[cfg(windows)]
            Inner::Pipe(server) => server.accept(),
        }
    }

    /// Answers every further client with `refusal` (an encoded `bye`
    /// `P0013`) and closes it, until the returned guard is dropped. Named
    /// pipes have one instance: Windows refuses further clients itself.
    pub fn refuse_others(&self, refusal: Vec<u8>) -> io::Result<RefuseGuard> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let handle = match &self.inner {
            Inner::Tcp(listener) => {
                let listener = listener.try_clone()?;
                listener.set_nonblocking(true)?;
                Some(thread::spawn(move || {
                    refuse_loop(
                        &flag,
                        || match listener.accept() {
                            Ok((stream, _)) => Some(stream.set_nonblocking(false).map(|()| stream)),
                            Err(error) if error.kind() == io::ErrorKind::WouldBlock => None,
                            Err(error) => Some(Err(error)),
                        },
                        &refusal,
                    );
                }))
            }
            #[cfg(unix)]
            Inner::Unix(listener, _) => {
                let listener = listener.try_clone()?;
                listener.set_nonblocking(true)?;
                Some(thread::spawn(move || {
                    refuse_loop(
                        &flag,
                        || match listener.accept() {
                            Ok((stream, _)) => Some(stream.set_nonblocking(false).map(|()| stream)),
                            Err(error) if error.kind() == io::ErrorKind::WouldBlock => None,
                            Err(error) => Some(Err(error)),
                        },
                        &refusal,
                    );
                }))
            }
            #[cfg(windows)]
            Inner::Pipe(_) => None,
        };
        Ok(RefuseGuard { stop, handle })
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Inner::Unix(_, path) = &self.inner {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn tcp_connection(stream: TcpStream) -> io::Result<Connection> {
    stream.set_nodelay(true)?;
    let reader = stream.try_clone()?;
    let closer = stream.try_clone()?;
    Ok(Connection {
        reader: Box::new(reader),
        writer: Box::new(stream),
        shutdown: Box::new(move || {
            let _ = closer.shutdown(std::net::Shutdown::Both);
        }),
    })
}

fn refuse_loop<S: Write>(
    stop: &AtomicBool,
    mut accept: impl FnMut() -> Option<io::Result<S>>,
    refusal: &[u8],
) {
    while !stop.load(Ordering::Relaxed) {
        match accept() {
            Some(Ok(mut stream)) => {
                let _ = stream.write_all(refusal);
                let _ = stream.flush();
                // T_BYE is the other side's time to close; dropping closes
                // now, the bytes are already sent.
            }
            Some(Err(_)) | None => thread::sleep(Duration::from_millis(10)),
        }
    }
}

/// Stops refusing further clients when dropped.
#[derive(Debug)]
pub struct RefuseGuard {
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Drop for RefuseGuard {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}
