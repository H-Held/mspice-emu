// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! One endpoint session over one connection, with the timeouts of DRAFT.md
//! section 3.3. Every read has a deadline while a message is due; nothing
//! hangs.

use std::io::{self, Read};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use crate::protocol::{
    Encoding, Endpoint, Failure, FrameBuffer, Message, Outcome, ProtocolError, Role, State, decode,
    encode,
};
use crate::transport::{Connection, Listener};
use crate::{Error, Stopper};

/// `T_HELLO` in ms.
pub const T_HELLO: u64 = 5000;
/// `T_FRAME` in ms.
pub const T_FRAME: u64 = 1000;
/// `T_BYE` in ms.
pub const T_BYE: u64 = 1000;

/// How a session ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionEnd {
    /// Engine sent `bye` `done`.
    Done,
    /// Engine sent `bye` `error`.
    PeerError { code: String, text: String },
    /// This endpoint found a protocol error and sent `bye`.
    Sent(ProtocolError),
    /// Connection lost without `bye` (`EMU027`).
    Lost,
    /// Emulator error; closed without `bye`.
    Adapter(Error),
}

enum Chunk {
    Data(Vec<u8>),
    End,
}

/// The end of the connection while the endpoint runs the emulator: the
/// reader thread stops the emulator, so a long `advance` does not go on for
/// a client that is gone (emu#006 C2).
struct Watch {
    /// An `advance`, or the `value` that continues one, is being handled.
    busy: AtomicBool,
    /// The connection ended.
    gone: AtomicBool,
    stopper: Option<Stopper>,
}

impl Watch {
    /// Reader side. With `SeqCst` at least one side sees the other's flag.
    fn end(&self) {
        self.gone.store(true, Ordering::SeqCst);
        if self.busy.load(Ordering::SeqCst)
            && let Some(stop) = &self.stopper
        {
            stop();
        }
    }

    /// Session side, before a message that runs the emulator. `false`: the
    /// client is already gone.
    fn start_run(&self) -> bool {
        self.busy.store(true, Ordering::SeqCst);
        !self.gone.load(Ordering::SeqCst)
    }

    fn end_run(&self) {
        self.busy.store(false, Ordering::SeqCst);
    }
}

fn spawn_reader(mut reader: Box<dyn Read + Send>, watch: Arc<Watch>) -> Receiver<Chunk> {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let mut buffer = vec![0u8; 65_536];
        loop {
            match reader.read(&mut buffer) {
                Ok(0) | Err(_) => {
                    watch.end();
                    let _ = sender.send(Chunk::End);
                    return;
                }
                Ok(count) => {
                    if sender.send(Chunk::Data(buffer[..count].to_vec())).is_err() {
                        return;
                    }
                }
            }
        }
    });
    receiver
}

enum Received {
    Message(Message),
    Error(ProtocolError),
    End,
}

struct Wire {
    encoding: Encoding,
    frames: FrameBuffer,
    chunks: Receiver<Chunk>,
    /// When the first byte of the current partial frame arrived.
    frame_start: Option<Instant>,
}

impl Wire {
    /// Next message from the engine. `due`: deadline and `<what>` of
    /// `P0006` while a message is due.
    fn receive(&mut self, due: Option<(Instant, &str, u64)>) -> Received {
        loop {
            match self.frames.next_frame() {
                Err(error) => return Received::Error(error),
                Ok(Some(payload)) => {
                    self.frame_start = self.frames.partial().then(Instant::now);
                    return match decode(&payload, self.encoding, Role::Engine) {
                        Ok(message) => Received::Message(message),
                        Err(error) => Received::Error(error),
                    };
                }
                Ok(None) => {}
            }
            // DRAFT.md 3.3: `T_REPLY` ends only when the due message is
            // received (frame complete), so it also runs while a frame is
            // partial; the earlier of `T_FRAME` and `T_REPLY` applies (emu#017).
            let frame = self.frame_start.map(|start| {
                (
                    start + Duration::from_millis(T_FRAME),
                    "complete frame".to_string(),
                    T_FRAME,
                )
            });
            let reply = due.map(|(at, what, ms)| (at, what.to_string(), ms));
            let deadline = match (frame, reply) {
                (Some(frame), Some(reply)) => Some(if reply.0 < frame.0 { reply } else { frame }),
                (frame, reply) => frame.or(reply),
            };
            let chunk = match &deadline {
                None => self
                    .chunks
                    .recv()
                    .map_err(|_| RecvTimeoutError::Disconnected),
                Some((at, _, _)) => self
                    .chunks
                    .recv_timeout(at.saturating_duration_since(Instant::now())),
            };
            match chunk {
                Ok(Chunk::Data(bytes)) => {
                    if !self.frames.partial() && !bytes.is_empty() {
                        self.frame_start = Some(Instant::now());
                    }
                    self.frames.push(&bytes);
                }
                Ok(Chunk::End) | Err(RecvTimeoutError::Disconnected) => return Received::End,
                Err(RecvTimeoutError::Timeout) => {
                    if let Some((_, what, ms)) = deadline {
                        return Received::Error(ProtocolError::timeout(&what, ms));
                    }
                }
            }
        }
    }

    /// Waits up to `T_BYE` for the other side to close.
    fn linger(&self) {
        let end = Instant::now() + Duration::from_millis(T_BYE);
        loop {
            match self
                .chunks
                .recv_timeout(end.saturating_duration_since(Instant::now()))
            {
                Ok(Chunk::Data(_)) => {}
                Ok(Chunk::End) | Err(_) => return,
            }
        }
    }
}

/// Runs one session on an accepted connection.
pub fn run(connection: Connection, encoding: Encoding, endpoint: &mut Endpoint) -> SessionEnd {
    let Connection {
        reader,
        mut writer,
        mut shutdown,
    } = connection;
    let accepted = Instant::now();
    let watch = Arc::new(Watch {
        busy: AtomicBool::new(false),
        gone: AtomicBool::new(false),
        stopper: endpoint.stopper(),
    });
    let mut wire = Wire {
        encoding,
        frames: FrameBuffer::new(encoding),
        chunks: spawn_reader(reader, Arc::clone(&watch)),
        frame_start: None,
    };
    let mut send = |messages: &[Message]| -> io::Result<()> {
        let mut bytes = Vec::new();
        for message in messages {
            bytes.extend(encode(message, encoding));
        }
        writer.write_all(&bytes)?;
        writer.flush()
    };
    // When the last `sample` went out (T_REPLY for `value`).
    let mut sample_sent: Option<Instant> = None;
    let end = loop {
        // Due on the endpoint side: `hello` (T_HELLO) and `value` (T_REPLY).
        let due = if endpoint.state() == State::Connected {
            Some((accepted + Duration::from_millis(T_HELLO), "hello", T_HELLO))
        } else if endpoint.sample_open() {
            let ms = endpoint.timeout_ms();
            sample_sent.map(|sent| (sent + Duration::from_millis(ms), "value", ms))
        } else {
            None
        };
        let message = match wire.receive(due) {
            Received::Message(message) => message,
            Received::Error(error) => break fail(endpoint, &mut send, &wire, error),
            Received::End => {
                endpoint.close();
                break SessionEnd::Lost;
            }
        };
        let runs = matches!(message, Message::Advance { .. } | Message::Value { .. });
        if runs && !watch.start_run() {
            endpoint.close();
            break SessionEnd::Lost;
        }
        let handled = endpoint.handle(message);
        watch.end_run();
        match handled {
            Ok((replies, outcome)) => {
                if send(&replies).is_err() {
                    endpoint.close();
                    break SessionEnd::Lost;
                }
                if endpoint.sample_open() {
                    sample_sent = Some(Instant::now());
                }
                match outcome {
                    Outcome::Continue => {}
                    Outcome::Done => break SessionEnd::Done,
                    Outcome::PeerError { code, text } => {
                        break SessionEnd::PeerError { code, text };
                    }
                }
            }
            Err(Failure::Protocol(error)) => break fail(endpoint, &mut send, &wire, error),
            // The emulator was stopped because the client is gone.
            Err(Failure::Adapter(_)) if watch.gone.load(Ordering::SeqCst) => {
                endpoint.close();
                break SessionEnd::Lost;
            }
            Err(Failure::Adapter(error)) => {
                endpoint.close();
                break SessionEnd::Adapter(error);
            }
        }
    };
    shutdown();
    end
}

fn fail(
    endpoint: &mut Endpoint,
    send: &mut impl FnMut(&[Message]) -> io::Result<()>,
    wire: &Wire,
    error: ProtocolError,
) -> SessionEnd {
    endpoint.close();
    if send(&[Message::bye_error(&error)]).is_ok() {
        wire.linger();
    }
    SessionEnd::Sent(error)
}

/// Accepts one client, refuses others with `P0013`, runs the session.
pub fn serve(
    listener: &Listener,
    encoding: Encoding,
    endpoint: &mut Endpoint,
) -> io::Result<SessionEnd> {
    let connection = listener.accept()?;
    let refusal = encode(&Message::bye_error(&ProtocolError::one_client()), encoding);
    let _guard = listener.refuse_others(refusal)?;
    Ok(run(connection, encoding, endpoint))
}
