//! The thread that carries out commands and watches deadlines, so that the application never waits.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Instant;

use super::Shared;
use super::upload::UploadMessage;
use crate::command::{Command, PhoneRequest};
use crate::event::{CommandFailure, EventKind};
use crate::feature::request::encode_request;
use crate::identity::device_id::DeviceId;
use crate::tls::lock;

pub(super) enum ControlMessage {
    Command {
        device: DeviceId,
        command: Command,
    },
    Announce,
    /// A deadline was added.
    Reschedule,
    Stop,
}

impl Shared {
    pub(super) fn run_control(self: &Arc<Self>, messages: &Receiver<ControlMessage>) {
        loop {
            match self.next_message(messages) {
                Ok(ControlMessage::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                Ok(ControlMessage::Announce) => self.announce(),
                Ok(ControlMessage::Command { device, command }) => {
                    if let Err(failure) = self.execute(&device, command) {
                        self.emit(&device, EventKind::CommandFailed(failure));
                    }
                }
                Ok(ControlMessage::Reschedule) | Err(RecvTimeoutError::Timeout) => {}
            }
            self.expire_pairings();
            self.announce_if_due();
        }
    }

    fn next_message(
        &self,
        messages: &Receiver<ControlMessage>,
    ) -> Result<ControlMessage, RecvTimeoutError> {
        let deadline = lock(&self.state).next_deadline();
        match deadline {
            Some(deadline) => {
                messages.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            }
            None => messages.recv().map_err(|_| RecvTimeoutError::Disconnected),
        }
    }

    fn execute(&self, device: &DeviceId, command: Command) -> Result<(), CommandFailure> {
        match command {
            Command::Pairing(pairing) => self.execute_pairing(device, pairing),
            Command::Request(request) => self.execute_request(device, &request),
            Command::SendFile(path) => {
                self.tell_uploads(UploadMessage::File {
                    device: device.clone(),
                    path,
                });
                Ok(())
            }
        }
    }

    fn execute_request(
        &self,
        device: &DeviceId,
        request: &PhoneRequest,
    ) -> Result<(), CommandFailure> {
        let link = lock(&self.state).paired_link(device)?;
        let packet = encode_request(request).map_err(|_| CommandFailure::NotSent)?;
        link.channel
            .write(&packet)
            .map_err(|_| CommandFailure::NotSent)
    }

    fn announce_if_due(&self) {
        let is_due = lock(&self.state)
            .announce_at
            .take_if(|at| *at <= Instant::now())
            .is_some();
        if is_due {
            self.announce();
        }
    }
}
