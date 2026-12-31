//! A pipe that other programs of the user connect to.

use std::{
    fs::File,
    os::windows::io::{FromRawHandle, OwnedHandle},
    path::Path,
};

use windows::{
    Win32::{
        Storage::FileSystem::{
            FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_FLAGS_AND_ATTRIBUTES,
            PIPE_ACCESS_DUPLEX,
        },
        System::Pipes::{CreateNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT},
    },
    core::HSTRING,
};

use super::{PipeStream, user::OnlyUser};
use crate::{Result, interop::last_error};

/// One per browser is enough: this also bounds the threads that read them.
const MAX_CLIENTS: u32 = 8;
const BUFFER_BYTES: u32 = 64 * 1024;

/// Only programs of the current user, on this computer, can connect.
pub struct PipeServer {
    path: HSTRING,
    rights: OnlyUser,
    /// Ready for the next client, so that it always finds a pipe.
    waiting: Option<OwnedHandle>,
}

impl PipeServer {
    /// # Errors
    /// Fails when another program already listens on this name.
    pub fn open(path: &Path) -> Result<Self> {
        let mut server = Self {
            path: HSTRING::from(path),
            rights: OnlyUser::new()?,
            waiting: None,
        };
        server.waiting = Some(server.create(FILE_FLAG_FIRST_PIPE_INSTANCE)?);
        Ok(server)
    }

    /// Waits for the next client and returns the pipe to it. Reading ends when the client leaves.
    ///
    /// # Errors
    /// Fails when there are already 8 clients, or when the client left at once.
    pub fn accept(&mut self) -> Result<PipeStream> {
        let pipe = match self.waiting.take() {
            Some(pipe) => pipe,
            None => self.create(FILE_FLAGS_AND_ATTRIBUTES::default())?,
        };
        let stream = PipeStream::accept(File::from(pipe))?;
        // At the limit there is no pipe left: the next call tries again.
        self.waiting = self.create(FILE_FLAGS_AND_ATTRIBUTES::default()).ok();
        Ok(stream)
    }

    fn create(&self, extra: FILE_FLAGS_AND_ATTRIBUTES) -> Result<OwnedHandle> {
        let attributes = self.rights.attributes();
        // SAFETY: the name is null-terminated; the attributes and their rights outlive the call.
        let pipe = unsafe {
            CreateNamedPipeW(
                &self.path,
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | extra,
                PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                MAX_CLIENTS,
                BUFFER_BYTES,
                BUFFER_BYTES,
                0,
                Some(&raw const attributes),
            )
        };
        if pipe.is_invalid() {
            return Err(last_error());
        }
        // SAFETY: the pipe was just created and nothing else owns it.
        Ok(unsafe { OwnedHandle::from_raw_handle(pipe.0) })
    }
}
