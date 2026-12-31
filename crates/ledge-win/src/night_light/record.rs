//! The bytes in which Windows keeps the state of the night light. Their layout is not documented:
//! anything that is not exactly known is refused.
//!
//! They are two "Compact Binary" structures of the Bond format, one inside the other. Numbers are
//! written 7 bits at a time, the lowest first.

const START: [u8; 10] = [0x43, 0x42, 0x01, 0x00, 0x0A, 0x02, 0x01, 0x00, 0x2A, 0x06];
/// Between the time of the record and the length of its body.
const BODY: [u8; 3] = [0x2A, 0x2B, 0x0E];
const BODY_START: [u8; 4] = [0x43, 0x42, 0x01, 0x00];
const END: [u8; 3] = [0; 3];
/// The whole record, on a PC where the night light was never used.
const NEVER_USED: [u8; 13] = [
    0x43, 0x42, 0x01, 0x00, 0x0A, 0x02, 0x01, 0x00, 0x2A, 0x2A, 0x00, 0x00, 0x00,
];

/// The fields of the body, in their order. Each one can be absent.
const IS_ON: [u8; 2] = [0x10, 0x00];
const BY_HAND: [u8; 3] = [0xD0, 0x0A, 0x02];
const CHANGED_AT: [u8; 2] = [0xC6, 0x14];

/// Windows takes a record only when it is newer than the last one, and steps by two itself.
const NEWER: u64 = 2;
/// The time from 1601 to 1970, in units of 100 ns.
const UNIX_EPOCH_TICKS: u64 = 116_444_736_000_000_000;
const TICKS_PER_SECOND: u64 = 10_000_000;

/// What a record is about. It decides how its body ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    Everywhere,
    OneDevice,
}

impl Scope {
    const fn body_end(self) -> &'static [u8] {
        match self {
            Self::Everywhere => &[0x00],
            Self::OneDevice => &[0x01, 0x00],
        }
    }
}

/// Seconds since 1970.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Seconds(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    pub is_on: bool,
    /// Zero when the night light was never used.
    pub written: Seconds,
}

/// `None` when the layout is not the known one.
pub fn parse(bytes: &[u8], scope: Scope) -> Option<State> {
    if bytes == NEVER_USED {
        return Some(State {
            is_on: false,
            written: Seconds(0),
        });
    }
    let (written, after_time) = number(bytes.strip_prefix(&START)?)?;
    let (length, after_length) = number(after_time.strip_prefix(&BODY)?)?;
    let body = after_length.strip_suffix(&END)?;
    if usize::try_from(length) != Ok(body.len()) {
        return None;
    }
    Some(State {
        is_on: parse_body(body, scope)?,
        written: Seconds(written),
    })
}

/// Whether the night light is on.
fn parse_body(body: &[u8], scope: Scope) -> Option<bool> {
    let fields = body.strip_prefix(&BODY_START)?;
    let after_state = fields.strip_prefix(&IS_ON);
    let rest = after_state.unwrap_or(fields);
    let rest = rest.strip_prefix(&BY_HAND).unwrap_or(rest);
    let rest = match rest.strip_prefix(&CHANGED_AT) {
        Some(time) => number(time)?.1,
        None => rest,
    };
    (rest == scope.body_end()).then_some(after_state.is_some())
}

/// The record of a night light switched by hand, to replace one that was written at `last`.
pub fn switched(is_on: bool, scope: Scope, now: Seconds, last: Seconds) -> Vec<u8> {
    let mut body = BODY_START.to_vec();
    if is_on {
        body.extend(IS_ON);
    }
    body.extend(BY_HAND);
    body.extend(CHANGED_AT);
    push_number(&mut body, now.0 * TICKS_PER_SECOND + UNIX_EPOCH_TICKS);
    body.extend(scope.body_end());

    let mut bytes = START.to_vec();
    push_number(&mut bytes, now.0.max(last.0.saturating_add(NEWER)));
    bytes.extend(BODY);
    push_number(&mut bytes, body.len() as u64);
    bytes.extend(body);
    bytes.extend(END);
    bytes
}

/// The number at the start of `bytes`, with what follows it.
fn number(bytes: &[u8]) -> Option<(u64, &[u8])> {
    let length = bytes.iter().position(|byte| byte & 0x80 == 0)? + 1;
    let (digits, rest) = bytes.split_at(length);
    let value = digits.iter().rev().try_fold(0_u64, |value, digit| {
        let shifted = value.checked_mul(0x80)?;
        Some(shifted | u64::from(digit & 0x7F))
    })?;
    Some((value, rest))
}

fn push_number(bytes: &mut Vec<u8>, value: u64) {
    let mut left = value;
    while left >= 0x80 {
        bytes.push(left.to_le_bytes()[0] | 0x80);
        left >>= 7;
    }
    bytes.push(left.to_le_bytes()[0]);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Written by Windows 11, build 26300, after a switch by hand.
    const OFF: [u8; 41] = [
        0x43, 0x42, 0x01, 0x00, 0x0A, 0x02, 0x01, 0x00, 0x2A, 0x06, 0xBB, 0x89, 0xDC, 0xD7, 0x06,
        0x2A, 0x2B, 0x0E, 0x13, 0x43, 0x42, 0x01, 0x00, 0xD0, 0x0A, 0x02, 0xC6, 0x14, 0xD4, 0xEA,
        0xA5, 0xE8, 0xBD, 0xED, 0xDC, 0xEE, 0x01, 0x00, 0x00, 0x00, 0x00,
    ];
    /// Written by the schedule: no field says who switched it.
    const OFF_BY_SCHEDULE: [u8; 38] = [
        0x43, 0x42, 0x01, 0x00, 0x0A, 0x02, 0x01, 0x00, 0x2A, 0x06, 0xAE, 0x81, 0xD2, 0xA9, 0x06,
        0x2A, 0x2B, 0x0E, 0x10, 0x43, 0x42, 0x01, 0x00, 0xC6, 0x14, 0xE6, 0xFD, 0x92, 0xD6, 0xA9,
        0x91, 0x81, 0xED, 0x01, 0x00, 0x00, 0x00, 0x00,
    ];
    const ON: [u8; 43] = [
        0x43, 0x42, 0x01, 0x00, 0x0A, 0x02, 0x01, 0x00, 0x2A, 0x06, 0xAE, 0x81, 0xD2, 0xA9, 0x06,
        0x2A, 0x2B, 0x0E, 0x15, 0x43, 0x42, 0x01, 0x00, 0x10, 0x00, 0xD0, 0x0A, 0x02, 0xC6, 0x14,
        0xE6, 0xFD, 0x92, 0xD6, 0xA9, 0x91, 0x81, 0xED, 0x01, 0x00, 0x00, 0x00, 0x00,
    ];
    /// The record of one device, that was never switched.
    const DEVICE_OFF: [u8; 28] = [
        0x43, 0x42, 0x01, 0x00, 0x0A, 0x02, 0x01, 0x00, 0x2A, 0x06, 0xD1, 0xC7, 0xF5, 0xC9, 0x06,
        0x2A, 0x2B, 0x0E, 0x06, 0x43, 0x42, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00,
    ];

    fn is_on(bytes: &[u8], scope: Scope) -> Option<bool> {
        parse(bytes, scope).map(|state| state.is_on)
    }

    #[test]
    fn known_records_are_read() {
        assert_eq!(is_on(&NEVER_USED, Scope::Everywhere), Some(false));
        assert_eq!(is_on(&OFF, Scope::Everywhere), Some(false));
        assert_eq!(is_on(&OFF_BY_SCHEDULE, Scope::Everywhere), Some(false));
        assert_eq!(is_on(&ON, Scope::Everywhere), Some(true));
        assert_eq!(is_on(&DEVICE_OFF, Scope::OneDevice), Some(false));
        let written = parse(&DEVICE_OFF, Scope::OneDevice).map(|state| state.written);
        assert_eq!(written, Some(Seconds(1_765_630_929)));
    }

    #[test]
    fn anything_else_is_refused() {
        assert_eq!(parse(&[], Scope::Everywhere), None);
        assert_eq!(parse(&OFF, Scope::OneDevice), None);
        assert_eq!(parse(&DEVICE_OFF, Scope::Everywhere), None);
        for length in 0..ON.len() {
            assert_eq!(parse(&ON[..length], Scope::Everywhere), None, "{length}");
        }
        // The version, the length, an unknown field, and the end.
        for place in [2, 18, 23, 42] {
            let mut changed = ON;
            changed[place] ^= 0x40;
            assert_eq!(parse(&changed, Scope::Everywhere), None, "{place}");
        }
    }

    #[test]
    fn a_time_without_end_is_refused() {
        let mut endless = START.to_vec();
        endless.extend([0xFF; 12]);
        endless.push(0x01);
        assert_eq!(parse(&endless, Scope::Everywhere), None);
    }

    #[test]
    fn a_switched_record_has_the_layout_of_windows() {
        let now = Seconds(1_800_000_000);
        let on = switched(true, Scope::Everywhere, now, Seconds(1_799_999_000));
        assert_eq!((on.len(), &on[18..28]), (ON.len(), &ON[18..28]));
        let off = switched(false, Scope::Everywhere, now, Seconds(0));
        assert_eq!((off.len(), &off[18..28]), (OFF.len(), &OFF[18..28]));
        for scope in [Scope::Everywhere, Scope::OneDevice] {
            for is_on in [true, false] {
                let bytes = switched(is_on, scope, now, Seconds(0));
                let expected = State {
                    is_on,
                    written: now,
                };
                assert_eq!(parse(&bytes, scope), Some(expected));
            }
        }
    }

    #[test]
    fn a_record_is_always_newer_than_the_last_one() {
        let now = Seconds(1_800_000_000);
        let bytes = switched(true, Scope::Everywhere, now, now);
        let written = parse(&bytes, Scope::Everywhere).map(|state| state.written);
        assert_eq!(written, Some(Seconds(1_800_000_002)));
    }
}
