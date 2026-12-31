//! The only message that the hook sends to Ledge, through `WM_COPYDATA`.

use windows::core::{PCSTR, PCWSTR, s, w};

/// The message-only window of Ledge that receives the requests.
pub const HOST_CLASS: PCWSTR = w!("Ledge.MenuHost");
pub const HOOK_PROCEDURE: PCSTR = s!("ledge_folder_hook");
/// The kind of the message and the version of its format. It changes with every new format, so
/// that a DLL left by an older Ledge is ignored.
pub const REQUEST_TAG: usize = 0x4C44_4701;
/// What Ledge answers when it shows the menu itself.
pub const ACCEPTED: isize = 0x4C44;
/// Explorer waits no longer than this, then shows its own menu.
pub const ANSWER_TIMEOUT_MS: u32 = 100;

/// The size of a request, checked on arrival.
pub const REQUEST_SIZE: usize = 24;

/// How the user asked for the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuTrigger {
    /// At this point of the screen, in real pixels.
    Pointer {
        x: i32,
        y: i32,
    },
    Keyboard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuRequest {
    /// The handle of the folder view.
    pub view: u64,
    pub trigger: MenuTrigger,
    /// `GetTickCount` when the request left, to refuse one that Explorer no longer waits for.
    pub sent_at: u32,
}

impl MenuRequest {
    #[must_use]
    pub fn encode(self) -> [u8; REQUEST_SIZE] {
        let (kind, x, y) = match self.trigger {
            MenuTrigger::Pointer { x, y } => (0_u32, x, y),
            MenuTrigger::Keyboard => (1, 0, 0),
        };
        let mut bytes = [0; REQUEST_SIZE];
        let fields = self
            .view
            .to_le_bytes()
            .into_iter()
            .chain(kind.to_le_bytes())
            .chain(x.to_le_bytes())
            .chain(y.to_le_bytes())
            .chain(self.sent_at.to_le_bytes());
        for (byte, value) in bytes.iter_mut().zip(fields) {
            *byte = value;
        }
        bytes
    }

    /// `None` for a request of another size, or with an unknown trigger.
    #[must_use]
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        let bytes: &[u8; REQUEST_SIZE] = bytes.try_into().ok()?;
        let (view, rest) = bytes.split_first_chunk::<8>()?;
        let (words, _) = rest.as_chunks::<4>();
        let [kind, x, y, sent_at] = words else {
            return None;
        };
        let trigger = match u32::from_le_bytes(*kind) {
            0 => MenuTrigger::Pointer {
                x: i32::from_le_bytes(*x),
                y: i32::from_le_bytes(*y),
            },
            1 => MenuTrigger::Keyboard,
            _ => return None,
        };
        Some(Self {
            view: u64::from_le_bytes(*view),
            trigger,
            sent_at: u32::from_le_bytes(*sent_at),
        })
    }

    /// Whether Explorer still waits for the answer. The clock restarts from zero after 49 days.
    #[must_use]
    pub fn is_awaited(self, now: u32) -> bool {
        now.wrapping_sub(self.sent_at) < ANSWER_TIMEOUT_MS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(trigger: MenuTrigger) -> MenuRequest {
        MenuRequest {
            view: 0x0012_0ABC,
            trigger,
            sent_at: u32::MAX,
        }
    }

    #[test]
    fn a_decoded_request_is_the_one_encoded() {
        for trigger in [
            MenuTrigger::Pointer { x: -1080, y: 42 },
            MenuTrigger::Keyboard,
        ] {
            let request = request(trigger);
            assert_eq!(MenuRequest::decode(&request.encode()), Some(request));
        }
    }

    #[test]
    fn a_malformed_request_is_refused() {
        let bytes = request(MenuTrigger::Keyboard).encode();
        assert_eq!(MenuRequest::decode(&[]), None);
        assert_eq!(MenuRequest::decode(&bytes[..REQUEST_SIZE - 1]), None);
        assert_eq!(
            MenuRequest::decode(&[bytes.as_slice(), &[0]].concat()),
            None
        );
        assert_eq!(MenuRequest::decode(&[0xFF; REQUEST_SIZE]), None);
    }

    #[test]
    fn a_request_expires_even_when_the_clock_restarts() {
        let request = request(MenuTrigger::Keyboard);
        assert!(request.is_awaited(ANSWER_TIMEOUT_MS - 2));
        assert!(!request.is_awaited(ANSWER_TIMEOUT_MS - 1));
    }
}
