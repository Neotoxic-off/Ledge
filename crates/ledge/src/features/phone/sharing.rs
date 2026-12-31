//! The clipboard, shared with the phones on a click or at each copy.

use ledge_core::{settings::ClipboardSync, switch::Switch};
use ledge_phone::{DeviceId, PhoneRequest, Trust};
use ledge_win::clipboard::{self, Version};

use super::{
    Phone,
    device::{Device, Link},
};

impl Phone {
    /// Sends what was copied on this computer since the last call. Call it every few seconds.
    pub fn share_clipboard(&self) {
        if !self.is_sharing() {
            return;
        }
        let version = Version::current();
        if self.shared_clipboard.get() == Some(version) {
            return;
        }
        let phones = self.reachable();
        if !phones.is_empty() {
            match clipboard::text_to_share() {
                Ok(Some(text)) => {
                    for phone in phones {
                        self.ask(&phone, PhoneRequest::SetClipboard(text.clone()));
                    }
                }
                Ok(None) => {}
                // Another program holds it: the next call tries again.
                Err(_) => return,
            }
        }
        // What was copied while no phone was there is not sent when one arrives.
        self.shared_clipboard.set(Some(version));
    }

    fn is_sharing(&self) -> bool {
        self.switch.get() == Switch::On && self.clipboard_sync.get() == ClipboardSync::Automatic
    }

    /// What was copied before the user turned the sharing on stays here.
    pub(super) fn follow_sharing(&self, sync: ClipboardSync) {
        if self.clipboard_sync.replace(sync) != sync {
            self.skip_clipboard();
        }
    }

    fn skip_clipboard(&self) {
        self.shared_clipboard.set(Some(Version::current()));
    }

    /// Only the phones that the user accepted.
    fn reachable(&self) -> Vec<DeviceId> {
        let state = self.state.borrow();
        let phones = state.devices.iter().filter(|device| may_receive(device));
        phones.map(|device| device.id.clone()).collect()
    }

    pub(super) fn sync_clipboard(&self, device: &DeviceId) {
        if self.is_sharing() {
            self.copy_clipboard(device);
        }
    }

    /// Puts what was copied on the phone in the clipboard of this computer.
    pub(super) fn copy_clipboard(&self, device: &DeviceId) {
        let copied = self
            .change(device, |known| known.clipboard.take())
            .flatten();
        let Some(text) = copied else {
            return;
        };
        if let Err(error) = clipboard::set_text(&text) {
            eprintln!("ledge: cannot copy the text of the phone: {error}");
        }
        // It must not go back to the phone it comes from.
        self.skip_clipboard();
    }

    pub(super) fn send_clipboard(&self, device: &DeviceId) {
        match clipboard::text() {
            Ok(Some(text)) => self.ask(device, PhoneRequest::SetClipboard(text)),
            Ok(None) => self.tell(device, "There is no text in the clipboard."),
            Err(error) => eprintln!("ledge: cannot read the clipboard: {error}"),
        }
    }
}

fn may_receive(device: &Device) -> bool {
    device.link == Link::Connected && device.trust == Trust::Paired
}

#[cfg(test)]
mod tests {
    use ledge_phone::InvalidDeviceId;

    use super::*;

    #[test]
    fn only_a_connected_phone_that_was_accepted_receives_the_clipboard()
    -> Result<(), InvalidDeviceId> {
        let id = DeviceId::try_from("0".repeat(32))?;
        let phone = |link, trust| Device {
            link,
            trust,
            ..Device::away(id.clone(), String::new())
        };
        assert!(may_receive(&phone(Link::Connected, Trust::Paired)));
        assert!(!may_receive(&phone(Link::Away, Trust::Paired)));
        assert!(!may_receive(&phone(Link::Connected, Trust::Unpaired)));
        Ok(())
    }
}
