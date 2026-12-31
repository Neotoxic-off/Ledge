//! The phones that are connected and those that are paired.

use std::collections::HashMap;
use std::io;
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use serde::Serialize;

use crate::event::{CommandFailure, Trust};
use crate::identity::device_id::DeviceId;
use crate::identity::store::PairedDevice;
use crate::packet::{PacketKind, encode};
use crate::pairing::{PairAnswer, PairMessage, Pairing};
use crate::tls::ExpectedPeer;
use crate::tls::channel::Channel;

/// Most links with phones that are not paired, as in KDE Connect.
const MAX_UNPAIRED_LINKS: usize = 42;

/// A connection to a phone that proved its identity.
pub(super) struct Link {
    pub(super) id: DeviceId,
    pub(super) name: String,
    pub(super) address: IpAddr,
    pub(super) certificate: Vec<u8>,
    pub(super) channel: Channel,
    /// Set once the phone was told that it is not paired.
    pub(super) was_told_unpaired: AtomicBool,
}

impl Link {
    pub(super) fn send(&self, kind: PacketKind, body: &impl Serialize) -> io::Result<()> {
        self.channel.write(&encode(kind, body)?)
    }

    /// The same phone on another connection, for a payload.
    pub(super) fn as_expected_peer(&self) -> ExpectedPeer {
        ExpectedPeer {
            id: self.id.clone(),
            pinned: Some(self.certificate.clone()),
        }
    }

    pub(super) fn send_pairing(&self, message: PairMessage) -> io::Result<()> {
        self.send(PacketKind::Pair, &PairAnswer::from(message))
    }
}

struct LinkEntry {
    link: Arc<Link>,
    pairing: Pairing,
}

/// Why a link was not added.
#[derive(Debug, Eq, PartialEq)]
pub(super) enum LinkRefusal {
    /// The id is paired or connected with another certificate.
    OtherCertificate,
    TooManyLinks,
}

#[derive(Default)]
pub(super) struct State {
    links: HashMap<DeviceId, LinkEntry>,
    paired: HashMap<DeviceId, PairedDevice>,
    /// When to look again for a paired phone that went away.
    pub(super) announce_at: Option<Instant>,
}

impl State {
    pub(super) fn new(paired: Vec<PairedDevice>) -> Self {
        let paired = paired
            .into_iter()
            .map(|device| (device.id.clone(), device))
            .collect();
        Self {
            paired,
            ..Self::default()
        }
    }

    pub(super) fn pinned_certificate(&self, id: &DeviceId) -> Option<Vec<u8>> {
        self.paired.get(id).map(|device| device.certificate.clone())
    }

    /// A link is trusted only for the certificate that was paired.
    pub(super) fn trust(&self, link: &Link) -> Trust {
        let is_paired = self
            .paired
            .get(&link.id)
            .is_some_and(|device| device.certificate == link.certificate);
        if is_paired {
            Trust::Paired
        } else {
            Trust::Unpaired
        }
    }

    /// Adds a link, or puts it in place of the older one of the same phone, which is closed.
    pub(super) fn add_link(&mut self, link: Arc<Link>) -> Result<Trust, LinkRefusal> {
        let is_other = |certificate: &[u8]| certificate != link.certificate;
        let old = self.links.get(&link.id);
        if self
            .paired
            .get(&link.id)
            .is_some_and(|device| is_other(&device.certificate))
            || old.is_some_and(|entry| is_other(&entry.link.certificate))
        {
            return Err(LinkRefusal::OtherCertificate);
        }
        let trust = self.trust(&link);
        if trust == Trust::Unpaired && old.is_none() && self.unpaired_links() >= MAX_UNPAIRED_LINKS
        {
            return Err(LinkRefusal::TooManyLinks);
        }
        let pairing = old.map_or(Pairing::Idle, |entry| entry.pairing);
        if let Some(replaced) = self
            .links
            .insert(link.id.clone(), LinkEntry { link, pairing })
        {
            replaced.link.channel.close();
        }
        Ok(trust)
    }

    fn unpaired_links(&self) -> usize {
        self.links
            .values()
            .filter(|entry| self.trust(&entry.link) == Trust::Unpaired)
            .count()
    }

    /// Returns whether the link was still in use, and not replaced by a newer one.
    pub(super) fn remove_link(&mut self, link: &Arc<Link>) -> bool {
        let is_current = self.pairing(link).is_some();
        if is_current {
            self.links.remove(&link.id);
        }
        is_current
    }

    pub(super) fn link(&self, id: &DeviceId) -> Result<Arc<Link>, CommandFailure> {
        self.links
            .get(id)
            .map(|entry| Arc::clone(&entry.link))
            .ok_or(CommandFailure::NotConnected)
    }

    pub(super) fn paired_link(&self, id: &DeviceId) -> Result<Arc<Link>, CommandFailure> {
        let link = self.link(id)?;
        match self.trust(&link) {
            Trust::Paired => Ok(link),
            Trust::Unpaired => Err(CommandFailure::NotPaired),
        }
    }

    /// Returns `None` when a newer link replaced this one.
    pub(super) fn pairing(&self, link: &Arc<Link>) -> Option<Pairing> {
        let entry = self.links.get(&link.id)?;
        Arc::ptr_eq(&entry.link, link).then_some(entry.pairing)
    }

    pub(super) fn set_pairing(&mut self, id: &DeviceId, pairing: Pairing) {
        if let Some(entry) = self.links.get_mut(id) {
            entry.pairing = pairing;
        }
    }

    pub(super) fn next_deadline(&self) -> Option<Instant> {
        let pairings = self
            .links
            .values()
            .filter_map(|entry| entry.pairing.deadline());
        pairings.chain(self.announce_at).min()
    }

    /// Ends the pairings that nobody answered in time.
    pub(super) fn take_expired(&mut self, now: Instant) -> Vec<Arc<Link>> {
        let is_expired =
            |entry: &&mut LinkEntry| entry.pairing.deadline().is_some_and(|until| until <= now);
        let expired = self.links.values_mut().filter(is_expired);
        expired
            .map(|entry| {
                entry.pairing = Pairing::Idle;
                Arc::clone(&entry.link)
            })
            .collect()
    }

    pub(super) fn add_paired(&mut self, link: &Link) {
        let device = PairedDevice {
            id: link.id.clone(),
            name: link.name.clone(),
            certificate: link.certificate.clone(),
        };
        self.paired.insert(device.id.clone(), device);
    }

    /// Returns whether the phone was paired.
    pub(super) fn remove_paired(&mut self, id: &DeviceId) -> bool {
        self.paired.remove(id).is_some()
    }

    pub(super) fn paired_devices(&self) -> Vec<PairedDevice> {
        self.paired.values().cloned().collect()
    }
}
