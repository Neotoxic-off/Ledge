//! Carries out the pairing rules: who is trusted changes only here.

use std::io;
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use super::Shared;
use super::control::ControlMessage;
use super::state::{Link, State};
use crate::command::PairingCommand;
use crate::event::{CommandFailure, EventKind, PairingFailure, Trust};
use crate::identity::certificate::VerificationKey;
use crate::identity::device_id::DeviceId;
use crate::packet::Packet;
use crate::pairing::{PairMessage, Pairing, ReceivedPairMessage, Step, UnixSeconds, next_step};
use crate::tls::lock;

/// A clock before 1970 or past the year 292 billion is wrong, and then no request is recent.
fn now_in_seconds() -> UnixSeconds {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    UnixSeconds(i64::try_from(elapsed.as_secs()).unwrap_or_default())
}

impl Shared {
    fn verification_key(&self, link: &Link, asked_at: UnixSeconds) -> Option<VerificationKey> {
        VerificationKey::new(&self.own.certificate, &link.certificate, asked_at.0)
    }

    pub(super) fn on_pair_packet(&self, link: &Arc<Link>, packet: Packet) -> io::Result<()> {
        let Some(ReceivedPairMessage(message)) = packet.into_body() else {
            return Ok(());
        };
        let mut state = lock(&self.state);
        let Some(pairing) = state.pairing(link) else {
            return Ok(());
        };
        match next_step(state.trust(link), pairing, message, now_in_seconds()) {
            Step::Ignore => Ok(()),
            Step::Trust => self.trust_phone_that_accepted(state, link),
            Step::AskUser { asked_at } => {
                self.ask_user(&mut state, link, asked_at);
                Ok(())
            }
            Step::ReportClockSkew => {
                self.emit(
                    &link.id,
                    EventKind::PairingFailed(PairingFailure::ClockSkew),
                );
                Ok(())
            }
            Step::ReportRefusal => {
                state.set_pairing(&link.id, Pairing::Idle);
                self.emit(
                    &link.id,
                    EventKind::PairingFailed(PairingFailure::RefusedByPhone),
                );
                Ok(())
            }
            Step::Forget => {
                self.forget(&mut state, &link.id);
                Ok(())
            }
        }
    }

    fn trust_phone_that_accepted(
        &self,
        mut state: std::sync::MutexGuard<'_, State>,
        link: &Arc<Link>,
    ) -> io::Result<()> {
        let saved = self.save_trust(&mut state, link);
        drop(state);
        if saved.is_err() {
            return link.send_pairing(PairMessage::Refused);
        }
        Self::request_notifications(link);
        Ok(())
    }

    /// A phone that asks again lost the pairing, so ours ends too.
    fn ask_user(&self, state: &mut State, link: &Link, asked_at: UnixSeconds) {
        let Some(key) = self.verification_key(link, asked_at) else {
            return;
        };
        if state.trust(link) == Trust::Paired {
            self.forget(state, &link.id);
        }
        let until = Instant::now() + self.config.timing.pairing;
        state.set_pairing(&link.id, Pairing::AskedByPhone { asked_at, until });
        self.tell_control(ControlMessage::Reschedule);
        self.emit(&link.id, EventKind::PairingRequested(key));
    }

    fn save_trust(&self, state: &mut State, link: &Link) -> io::Result<()> {
        state.set_pairing(&link.id, Pairing::Idle);
        state.add_paired(link);
        let saved = self.config.store.save_paired(&state.paired_devices());
        if saved.is_ok() {
            self.emit(&link.id, EventKind::Paired);
        } else {
            state.remove_paired(&link.id);
            self.emit(&link.id, EventKind::PairingFailed(PairingFailure::NotSaved));
        }
        saved
    }

    fn forget(&self, state: &mut State, device: &DeviceId) {
        if !state.remove_paired(device) {
            return;
        }
        self.emit(device, EventKind::Unpaired);
        if let Err(error) = self.config.store.save_paired(&state.paired_devices()) {
            self.emit(device, EventKind::UnpairingNotSaved(error.kind()));
        }
    }

    pub(super) fn execute_pairing(
        &self,
        device: &DeviceId,
        command: PairingCommand,
    ) -> Result<(), CommandFailure> {
        match command {
            PairingCommand::Start => self.start_pairing(device),
            PairingCommand::Accept(key) => self.accept_pairing(device, &key),
            PairingCommand::Reject => self.reject_pairing(device),
            PairingCommand::Unpair => {
                self.unpair(device);
                Ok(())
            }
        }
    }

    fn start_pairing(&self, device: &DeviceId) -> Result<(), CommandFailure> {
        let mut state = lock(&self.state);
        let link = state.link(device)?;
        if state.trust(&link) == Trust::Paired || state.pairing(&link) != Some(Pairing::Idle) {
            return Err(CommandFailure::AlreadyPairing);
        }
        let asked_at = now_in_seconds();
        let key = self
            .verification_key(&link, asked_at)
            .ok_or(CommandFailure::NotSent)?;
        let until = Instant::now() + self.config.timing.pairing;
        state.set_pairing(device, Pairing::AskedByUs { until });
        drop(state);
        self.emit(device, EventKind::PairingStarted(key));
        let request = PairMessage::Wanted {
            asked_at: Some(asked_at),
        };
        link.send_pairing(request)
            .map_err(|_| CommandFailure::NotSent)
    }

    /// Trusts the phone before telling it, because it sends its first packets as soon as it knows.
    fn accept_pairing(
        &self,
        device: &DeviceId,
        key: &VerificationKey,
    ) -> Result<(), CommandFailure> {
        let mut state = lock(&self.state);
        let link = state.link(device)?;
        let shown = match state.pairing(&link) {
            Some(Pairing::AskedByPhone { asked_at, .. }) => self.verification_key(&link, asked_at),
            _ => None,
        };
        if shown.as_ref() != Some(key) {
            return Err(CommandFailure::NoSuchRequest);
        }
        let saved = self.save_trust(&mut state, &link);
        drop(state);
        if saved.is_err() {
            return link
                .send_pairing(PairMessage::Refused)
                .map_err(|_| CommandFailure::NotSent);
        }
        if link
            .send_pairing(PairMessage::Wanted { asked_at: None })
            .is_err()
        {
            self.forget(&mut lock(&self.state), device);
            return Err(CommandFailure::NotSent);
        }
        Self::request_notifications(&link);
        Ok(())
    }

    fn reject_pairing(&self, device: &DeviceId) -> Result<(), CommandFailure> {
        let mut state = lock(&self.state);
        let link = state.link(device)?;
        if state.pairing(&link) == Some(Pairing::Idle) {
            return Err(CommandFailure::NoSuchRequest);
        }
        state.set_pairing(device, Pairing::Idle);
        drop(state);
        self.end_pairing(&link, PairingFailure::Cancelled);
        Ok(())
    }

    fn unpair(&self, device: &DeviceId) {
        let mut state = lock(&self.state);
        self.forget(&mut state, device);
        let link = state.link(device);
        drop(state);
        if let Ok(link) = link {
            // A failure closes the link. The phone learns it when it comes back.
            link.send_pairing(PairMessage::Refused).ok();
        }
    }

    pub(super) fn expire_pairings(&self) {
        let expired = lock(&self.state).take_expired(Instant::now());
        for link in expired {
            self.end_pairing(&link, PairingFailure::TimedOut);
        }
    }

    fn end_pairing(&self, link: &Link, failure: PairingFailure) {
        self.emit(&link.id, EventKind::PairingFailed(failure));
        // A failure closes the link, which ends the pairing on the phone too.
        link.send_pairing(PairMessage::Refused).ok();
    }
}
