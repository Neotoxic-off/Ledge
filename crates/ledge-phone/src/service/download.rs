//! Fetches the files and the icons that phones offer, from the address of their link only.

use std::io::{self, Read};
use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::Arc;

use serde::Deserialize;

use super::Shared;
use super::progress::Watched;
use super::state::Link;
use crate::event::EventKind;
use crate::feature::notification::IconHash;
use crate::feature::{self, MAX_LINE_CHARS};
use crate::files::name::SafeName;
use crate::files::{TransferFailure, save};
use crate::packet::{Packet, Payload};
use crate::text::clean_line;
use crate::tls::Side;
use crate::tls::channel::{Channel, ChannelReader};
use crate::tls::timed::Wait;

const MAX_ICON_BYTES: u64 = 512 * 1024;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// The request of the phone to open the file is not even read. Shared texts and links have no file name.
#[derive(Deserialize)]
struct SharedFile {
    filename: String,
}

impl Shared {
    pub(super) fn on_shared_file(self: &Arc<Self>, link: &Arc<Link>, packet: Packet) {
        let payload = packet.payload();
        let Some(SharedFile { filename }) = packet.into_body() else {
            return;
        };
        let shared = Arc::clone(self);
        let owned_link = Arc::clone(link);
        let shown_name = clean_line(&filename, MAX_LINE_CHARS);
        let name = shown_name.clone();
        let receive = move || {
            let progress = |received, size| {
                let name = name.clone();
                let event = EventKind::FileProgress {
                    name,
                    received,
                    size,
                };
                shared.emit(&owned_link.id, event);
            };
            let received = shared.receive_file(&owned_link, &filename, payload, progress);
            let event = match received {
                Ok(path) => EventKind::FileReceived(path),
                Err(failure) => EventKind::FileReceiveFailed { name, failure },
            };
            shared.emit(&owned_link.id, event);
        };
        if let Err(failure) = self.spawn_download(receive) {
            self.emit(
                &link.id,
                EventKind::FileReceiveFailed {
                    name: shown_name,
                    failure,
                },
            );
        }
    }

    pub(super) fn on_notification(self: &Arc<Self>, link: &Arc<Link>, packet: Packet) {
        let payload = packet.payload();
        let Some(event) = feature::read(packet) else {
            return;
        };
        if let (EventKind::Notification(notification), Payload::Available { size, port }) =
            (&event, payload)
            && let Some(hash) = notification.icon.clone().filter(|_| size <= MAX_ICON_BYTES)
        {
            self.fetch_icon(link, hash, size, port);
        }
        self.emit(&link.id, event);
    }

    /// A notification without its icon is still useful, so a failure is not reported.
    fn fetch_icon(self: &Arc<Self>, link: &Arc<Link>, hash: IconHash, size: u64, port: u16) {
        let shared = Arc::clone(self);
        let owned_link = Arc::clone(link);
        let receive = move || {
            if let Ok(png) = shared.receive_icon(&owned_link, size, port) {
                shared.emit(&owned_link.id, EventKind::NotificationIcon { hash, png });
            }
        };
        self.spawn_download(receive).ok();
    }

    fn spawn_download(&self, task: impl FnOnce() + Send + 'static) -> Result<(), TransferFailure> {
        let slot = self
            .downloads
            .take()
            .ok_or(TransferFailure::TooManyTransfers)?;
        let run = move || {
            task();
            drop(slot);
        };
        Ok(self.runtime.spawn("download", run)?)
    }

    fn receive_file(
        &self,
        link: &Link,
        raw_name: &str,
        payload: Payload,
        progress: impl Fn(u64, u64),
    ) -> Result<PathBuf, TransferFailure> {
        let name = SafeName::parse(raw_name).ok_or(TransferFailure::ForbiddenName)?;
        let folder = &self.config.download_folder;
        match payload {
            Payload::Empty => save(folder, &name, 0, io::empty()),
            Payload::Unsized => Err(TransferFailure::UnknownSize),
            Payload::Unreachable => Err(TransferFailure::Unreachable),
            Payload::Available { size, port } => {
                if size > self.config.free_space.available_bytes()? {
                    return Err(TransferFailure::NoSpace);
                }
                let channel = self.open_payload(link, port)?;
                let reader = self.payload_reader(&channel);
                let watched = Watched::new(reader, size, |received| progress(received, size));
                save(folder, &name, size, watched)
            }
        }
    }

    fn receive_icon(&self, link: &Link, size: u64, port: u16) -> io::Result<Vec<u8>> {
        let channel = self.open_payload(link, port)?;
        let mut png = Vec::new();
        self.payload_reader(&channel)
            .take(size)
            .read_to_end(&mut png)?;
        if png.starts_with(PNG_SIGNATURE) {
            Ok(png)
        } else {
            Err(io::ErrorKind::InvalidData.into())
        }
    }

    fn payload_reader<'a>(&self, channel: &'a Channel) -> ChannelReader<'a> {
        ChannelReader {
            channel,
            wait: Wait::Idle(self.config.timing.payload),
        }
    }

    fn open_payload(&self, link: &Link, port: u16) -> io::Result<Channel> {
        let limit = self.config.timing.handshake;
        let tcp = self.runtime.track(TcpStream::connect_timeout(
            &(link.address, port).into(),
            limit,
        )?)?;
        Channel::open(tcp, Side::Client, &self.own, link.as_expected_peer(), limit)
    }
}
