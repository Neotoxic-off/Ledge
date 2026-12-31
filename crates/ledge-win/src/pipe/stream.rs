//! A pipe to another program, whose reads can be interrupted.

use std::{
    fs::{File, OpenOptions},
    io::{self, ErrorKind, Read, Write},
    os::windows::{
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::Path,
    sync::Arc,
    time::Duration,
};

use windows::Win32::{
    Foundation::{
        ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_OPERATION_ABORTED, ERROR_PIPE_BUSY,
        ERROR_PIPE_CONNECTED, HANDLE, WAIT_OBJECT_0,
    },
    Storage::FileSystem::{FILE_FLAG_OVERLAPPED, ReadFile, SECURITY_IDENTIFICATION, WriteFile},
    System::{
        IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
        Pipes::ConnectNamedPipe,
        Threading::{CreateEventW, SetEvent, WaitForMultipleObjects},
    },
};

use crate::Result;

/// For a read that only the end of the pipe, or an interruption, may end.
pub const FOREVER: Duration = Duration::MAX;
/// A program that reads nothing for this long is considered gone.
const WRITE_TIMEOUT: Duration = Duration::from_secs(5);

/// Reads give up with `TimedOut` after a while, or as soon as they are interrupted.
pub struct PipeStream {
    pipe: File,
    is_done: OwnedHandle,
    interruption: Interrupter,
    read_timeout: Duration,
}

/// Ends the read in progress, or the next one, from another thread.
#[derive(Clone)]
pub struct Interrupter(Arc<OwnedHandle>);

impl Interrupter {
    pub fn interrupt(&self) {
        // SAFETY: the event is live. Setting it can only fail for a wrong handle.
        let _set = unsafe { SetEvent(raw(&*self.0)) };
    }
}

impl PipeStream {
    /// `None` when no program listens on this pipe, or when it is busy.
    ///
    /// # Errors
    /// Fails when Windows refuses the access.
    pub fn open(path: &Path, read_timeout: Duration) -> Result<Option<Self>> {
        let opened = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(FILE_FLAG_OVERLAPPED.0)
            // The other program learns who the user is, and cannot act in their name.
            .security_qos_flags(SECURITY_IDENTIFICATION.0)
            .open(path);
        let pipe = match opened {
            Ok(pipe) => pipe,
            Err(error) if is_absent(&error) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        Ok(Some(Self::new(pipe, read_timeout)?))
    }

    /// Waits for a client on the server's end of a pipe, which was created for overlapped calls.
    pub(super) fn accept(pipe: File) -> Result<Self> {
        let stream = Self::new(pipe, FOREVER)?;
        let mut operation = stream.operation();
        let operation = &raw mut operation;
        // SAFETY: the pipe is live and the operation stays in place until `finish` returns.
        match unsafe { ConnectNamedPipe(raw(&stream.pipe), Some(operation)) } {
            // The client was faster than this call.
            Err(error) if error.code() == ERROR_PIPE_CONNECTED.to_hresult() => {}
            started => {
                stream.finish(started, operation, &[raw(&stream.is_done)], FOREVER)?;
            }
        }
        Ok(stream)
    }

    /// The same end of the pipe again, so that one thread can write while another one reads.
    ///
    /// # Errors
    /// Fails when Windows has no handle to give.
    pub fn try_clone(&self) -> Result<Self> {
        Self::new(self.pipe.try_clone()?, self.read_timeout)
    }

    fn new(pipe: File, read_timeout: Duration) -> Result<Self> {
        Ok(Self {
            pipe,
            is_done: event(EventReset::Manual)?,
            interruption: Interrupter(Arc::new(event(EventReset::Automatic)?)),
            read_timeout,
        })
    }

    #[must_use]
    pub fn interrupter(&self) -> Interrupter {
        self.interruption.clone()
    }

    fn operation(&self) -> OVERLAPPED {
        OVERLAPPED {
            hEvent: raw(&self.is_done),
            ..Default::default()
        }
    }

    /// Waits for a started operation and returns how many bytes it moved. The operation is always
    /// over when this returns, so its buffer can be used again.
    fn finish(
        &self,
        started: windows::core::Result<()>,
        operation: *const OVERLAPPED,
        ends: &[HANDLE],
        timeout: Duration,
    ) -> io::Result<usize> {
        match started {
            Err(error) if error.code() == ERROR_IO_PENDING.to_hresult() => {
                self.wait_or_cancel(operation, ends, timeout);
            }
            Err(error) if error.code() == ERROR_BROKEN_PIPE.to_hresult() => return Ok(0),
            other => other?,
        }
        let mut moved = 0;
        // SAFETY: the operation was started on this pipe; the call waits for its end.
        match unsafe { GetOverlappedResult(raw(&self.pipe), operation, &raw mut moved, true) } {
            Ok(()) => Ok(usize::try_from(moved).unwrap_or(0)),
            Err(error) if error.code() == ERROR_OPERATION_ABORTED.to_hresult() => {
                Err(ErrorKind::TimedOut.into())
            }
            Err(error) if error.code() == ERROR_BROKEN_PIPE.to_hresult() => Ok(0),
            Err(error) => Err(error.into()),
        }
    }

    /// The first of `ends` is the end of the operation itself.
    fn wait_or_cancel(&self, operation: *const OVERLAPPED, ends: &[HANDLE], timeout: Duration) {
        let limit = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
        // SAFETY: every handle is live during the call.
        if unsafe { WaitForMultipleObjects(ends, false, limit) } != WAIT_OBJECT_0 {
            // The operation may have ended meanwhile: its result tells.
            // SAFETY: the operation belongs to this pipe and is still in memory.
            let _cancelled = unsafe { CancelIoEx(raw(&self.pipe), Some(operation)) };
        }
    }
}

impl Read for PipeStream {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut operation = self.operation();
        let operation = &raw mut operation;
        // SAFETY: the buffer and the operation stay in place until `finish` returns.
        let started = unsafe { ReadFile(raw(&self.pipe), Some(buffer), None, Some(operation)) };
        let ends = [raw(&self.is_done), raw(&*self.interruption.0)];
        self.finish(started, operation, &ends, self.read_timeout)
    }
}

impl Write for PipeStream {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        let mut operation = self.operation();
        let operation = &raw mut operation;
        // SAFETY: the buffer and the operation stay in place until `finish` returns.
        let started = unsafe { WriteFile(raw(&self.pipe), Some(buffer), None, Some(operation)) };
        self.finish(started, operation, &[raw(&self.is_done)], WRITE_TIMEOUT)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Who puts an event back to rest.
#[derive(Clone, Copy, PartialEq, Eq)]
enum EventReset {
    /// The next operation.
    Manual,
    /// The wait that it ended.
    Automatic,
}

fn event(reset: EventReset) -> Result<OwnedHandle> {
    let is_manual = reset == EventReset::Manual;
    // SAFETY: no name and no attributes are passed.
    let event = unsafe { CreateEventW(None, is_manual, false, None) }?;
    // SAFETY: the event was just created and nothing else owns it.
    Ok(unsafe { OwnedHandle::from_raw_handle(event.0) })
}

fn raw(owner: &impl AsRawHandle) -> HANDLE {
    HANDLE(owner.as_raw_handle())
}

fn is_absent(error: &io::Error) -> bool {
    let code = error
        .raw_os_error()
        .and_then(|code| u32::try_from(code).ok());
    code == Some(ERROR_PIPE_BUSY.0) || error.kind() == ErrorKind::NotFound
}
