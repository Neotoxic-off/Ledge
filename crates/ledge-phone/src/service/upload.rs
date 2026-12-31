//! Sends files to phones, one at a time.

use std::fs::File;
use std::io::{self, Read};
use std::net::{IpAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;

use super::state::Link;
use super::{Shared, bind_first_free};
use crate::event::EventKind;
use crate::files::TransferFailure;
use crate::identity::device_id::DeviceId;
use crate::packet::{PacketKind, encode_with_payload};
use crate::tls::channel::Channel;
use crate::tls::{Side, lock};

const CHUNK_BYTES: usize = 64 * 1024;
/// The standard library cannot wait for a connection with a time limit.
const ACCEPT_POLL: Duration = Duration::from_millis(10);

pub(super) enum UploadMessage {
    File { device: DeviceId, path: PathBuf },
    Stop,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OfferedFile<'a> {
    filename: &'a str,
    number_of_files: u32,
    total_payload_size: u64,
}

impl Shared {
    pub(super) fn run_uploads(&self, messages: &Receiver<UploadMessage>) {
        while let Ok(UploadMessage::File { device, path }) = messages.recv() {
            if self.runtime.is_stopping() {
                return;
            }
            let event = match self.send_file(&device, &path) {
                Ok(()) => EventKind::FileSent(path),
                Err(failure) => EventKind::FileSendFailed { path, failure },
            };
            self.emit(&device, event);
        }
    }

    fn send_file(&self, device: &DeviceId, path: &Path) -> Result<(), TransferFailure> {
        let link = lock(&self.state)
            .paired_link(device)
            .map_err(|_| TransferFailure::NotPaired)?;
        let file = File::open(path)?;
        let metadata = file.metadata()?;
        let name = path
            .file_name()
            .filter(|_| metadata.is_file())
            .ok_or(TransferFailure::NotAFile)?;
        let size = metadata.len();
        let offer = OfferedFile {
            filename: &name.to_string_lossy(),
            number_of_files: 1,
            total_payload_size: size,
        };
        if size == 0 {
            // Phones create an empty file when there is no payload.
            return Ok(link.send(PacketKind::Share, &offer)?);
        }
        self.serve_content(&link, &offer, file)
    }

    fn serve_content(
        &self,
        link: &Link,
        offer: &OfferedFile<'_>,
        file: File,
    ) -> Result<(), TransferFailure> {
        let network = &self.config.network;
        let silence = self.config.timing.payload;
        let size = offer.total_payload_size;
        let listener = bind_first_free(network.bind, network.payload_ports.clone())?;
        let port = listener.local_addr()?.port();
        let packet =
            encode_with_payload(PacketKind::Share, offer, size, port).map_err(io::Error::from)?;
        link.channel.write(&packet)?;

        let tcp = self
            .runtime
            .track(self.accept_from(&listener, link.address)?)?;
        let channel = Channel::open(
            tcp,
            Side::Server,
            &self.own,
            link.as_expected_peer(),
            silence,
        )?;
        send_content(&channel, file, size)?;
        Ok(channel.finish(silence)?)
    }

    /// Only the phone the file is for may fetch it.
    fn accept_from(&self, listener: &TcpListener, phone: IpAddr) -> io::Result<TcpStream> {
        listener.set_nonblocking(true)?;
        let deadline = Instant::now() + self.config.timing.payload;
        while Instant::now() < deadline && !self.runtime.is_stopping() {
            match listener.accept() {
                Ok((tcp, sender)) if sender.ip() == phone => {
                    tcp.set_nonblocking(false)?;
                    return Ok(tcp);
                }
                Ok(_) => {}
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    thread::sleep(ACCEPT_POLL);
                }
                Err(error) => return Err(error),
            }
        }
        Err(io::ErrorKind::TimedOut.into())
    }
}

/// Sends exactly the announced size, even when the file changes meanwhile.
fn send_content(channel: &Channel, file: File, size: u64) -> Result<(), TransferFailure> {
    let mut content = file.take(size);
    let mut chunk = vec![0; CHUNK_BYTES];
    loop {
        let count = content.read(&mut chunk)?;
        if count == 0 {
            break;
        }
        channel.write(&chunk[..count])?;
    }
    match content.limit() {
        0 => Ok(()),
        missing => Err(TransferFailure::Incomplete {
            received: size - missing,
            expected: size,
        }),
    }
}
