// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors

//! Windows named pipe server, byte mode, duplex, one instance.
//!
//! The only module with `unsafe`: std has no named pipe server. Each block
//! is one Win32 call with checked arguments.
//!
//! Synchronous I/O on one pipe handle is serialised by Windows: a blocking
//! `ReadFile` would block the `WriteFile` of the other thread. The reader
//! therefore polls with `PeekNamedPipe` and reads only bytes that are there.

#![allow(unsafe_code)]

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::time::Duration;

use windows_sys::Win32::Foundation::{
    ERROR_BROKEN_PIPE, ERROR_PIPE_CONNECTED, GetLastError, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT, PeekNamedPipe,
};

use super::Connection;

const BUFFER: u32 = 65_536;

#[derive(Debug)]
pub struct PipeServer {
    handle: std::sync::Mutex<Option<OwnedHandle>>,
}

impl PipeServer {
    pub fn create(name: &str) -> io::Result<Self> {
        let path: Vec<u16> = format!(r"\\.\pipe\{name}")
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        // SAFETY: `path` is a NUL-terminated UTF-16 string that outlives the
        // call; a null security attribute pointer means default security.
        let raw = unsafe {
            CreateNamedPipeW(
                path.as_ptr(),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                BUFFER,
                BUFFER,
                0,
                std::ptr::null(),
            )
        };
        if raw == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `raw` is a valid handle just returned and owned by nobody
        // else.
        let handle = unsafe { OwnedHandle::from_raw_handle(raw) };
        Ok(Self {
            handle: std::sync::Mutex::new(Some(handle)),
        })
    }

    /// Waits for the client. The pipe has one instance: one client per
    /// server.
    pub fn accept(&self) -> io::Result<Connection> {
        let handle = self
            .handle
            .lock()
            .map_err(|_| io::Error::other("pipe lock poisoned"))?
            .take()
            .ok_or_else(|| io::Error::other("pipe already used"))?;
        // SAFETY: `handle` is a valid pipe handle; null overlapped means a
        // blocking wait.
        let connected = unsafe { ConnectNamedPipe(handle.as_raw_handle(), std::ptr::null_mut()) };
        // SAFETY: no Win32 call between ConnectNamedPipe and here.
        if connected == 0 && unsafe { GetLastError() } != ERROR_PIPE_CONNECTED {
            return Err(io::Error::last_os_error());
        }
        let file = File::from(handle);
        let reader = file.try_clone()?;
        let closer = file.try_clone()?;
        Ok(Connection {
            reader: Box::new(PipeReader { file: reader }),
            writer: Box::new(PipeWriter { file }),
            shutdown: Box::new(move || {
                // SAFETY: `closer` holds a valid handle of the pipe.
                unsafe {
                    DisconnectNamedPipe(closer.as_raw_handle());
                }
            }),
        })
    }
}

struct PipeReader {
    file: File,
}

impl Read for PipeReader {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        loop {
            let mut available: u32 = 0;
            // SAFETY: valid handle; only the out pointer for the available
            // byte count is used, the others are null.
            let ok = unsafe {
                PeekNamedPipe(
                    self.file.as_raw_handle(),
                    std::ptr::null_mut(),
                    0,
                    std::ptr::null_mut(),
                    &raw mut available,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                let error = io::Error::last_os_error();
                // Client closed: end of stream.
                if error.raw_os_error() == i32::try_from(ERROR_BROKEN_PIPE).ok() {
                    return Ok(0);
                }
                return Err(error);
            }
            if available > 0 {
                let count = buf.len().min(available as usize);
                return self.file.read(&mut buf[..count]);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

struct PipeWriter {
    file: File,
}

impl Write for PipeWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.file.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}
