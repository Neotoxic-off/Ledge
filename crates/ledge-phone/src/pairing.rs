//! The rules of pairing, without any input or output.

use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::event::Trust;
use crate::lenient::{Flag, Integer};

/// How far the clock of a phone may be, as in KDE Connect.
const MAX_SKEW_SECONDS: u64 = 1800;

/// Seconds since 1970. Its decimal form is part of the verification key.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub(crate) struct UnixSeconds(pub(crate) i64);

/// A pairing in progress.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum Pairing {
    #[default]
    Idle,
    AskedByUs {
        until: Instant,
    },
    AskedByPhone {
        asked_at: UnixSeconds,
        until: Instant,
    },
}

impl Pairing {
    pub(crate) fn deadline(self) -> Option<Instant> {
        match self {
            Self::Idle => None,
            Self::AskedByUs { until } | Self::AskedByPhone { until, .. } => Some(until),
        }
    }
}

/// The meaning of a `kdeconnect.pair` packet.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PairMessage {
    /// A request when it has a time, else the acceptance of ours.
    Wanted {
        asked_at: Option<UnixSeconds>,
    },
    Refused,
}

#[derive(Deserialize)]
#[serde(from = "PairBody")]
pub(crate) struct ReceivedPairMessage(pub(crate) PairMessage);

#[derive(Deserialize)]
struct PairBody {
    pair: Flag,
    timestamp: Option<Integer>,
}

impl From<PairBody> for ReceivedPairMessage {
    fn from(body: PairBody) -> Self {
        let asked_at = body.timestamp.map(|seconds| UnixSeconds(seconds.0));
        Self(if body.pair.0 {
            PairMessage::Wanted { asked_at }
        } else {
            PairMessage::Refused
        })
    }
}

/// The body sent to a phone.
#[derive(Serialize)]
pub(crate) struct PairAnswer {
    pair: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    timestamp: Option<UnixSeconds>,
}

impl From<PairMessage> for PairAnswer {
    fn from(message: PairMessage) -> Self {
        match message {
            PairMessage::Wanted { asked_at } => Self {
                pair: true,
                timestamp: asked_at,
            },
            PairMessage::Refused => Self {
                pair: false,
                timestamp: None,
            },
        }
    }
}

/// What to do about a message.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Step {
    Ignore,
    Trust,
    AskUser { asked_at: UnixSeconds },
    ReportClockSkew,
    ReportRefusal,
    Forget,
}

pub(crate) fn next_step(
    trust: Trust,
    pairing: Pairing,
    message: PairMessage,
    now: UnixSeconds,
) -> Step {
    match (message, pairing) {
        (PairMessage::Refused, _) if trust == Trust::Paired => Step::Forget,
        (PairMessage::Refused, Pairing::Idle)
        | (PairMessage::Wanted { .. }, Pairing::AskedByPhone { .. }) => Step::Ignore,
        (PairMessage::Refused, _) => Step::ReportRefusal,
        (PairMessage::Wanted { .. }, Pairing::AskedByUs { .. }) => Step::Trust,
        (PairMessage::Wanted { asked_at }, Pairing::Idle) => {
            asked_at.map_or(Step::Ignore, |time| ask(time, now))
        }
    }
}

fn ask(asked_at: UnixSeconds, now: UnixSeconds) -> Step {
    if asked_at.0.abs_diff(now.0) > MAX_SKEW_SECONDS {
        Step::ReportClockSkew
    } else {
        Step::AskUser { asked_at }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: UnixSeconds = UnixSeconds(1_700_000_000);
    const ACCEPTANCE: PairMessage = PairMessage::Wanted { asked_at: None };

    fn request(seconds: i64) -> PairMessage {
        PairMessage::Wanted {
            asked_at: Some(UnixSeconds(seconds)),
        }
    }

    #[test]
    fn request_is_accepted_up_to_thirty_minutes_away() {
        let step = |seconds| next_step(Trust::Unpaired, Pairing::Idle, request(seconds), NOW);
        for seconds in [NOW.0, NOW.0 - 1800, NOW.0 + 1800] {
            assert_eq!(
                step(seconds),
                Step::AskUser {
                    asked_at: UnixSeconds(seconds)
                }
            );
        }
        for seconds in [NOW.0 - 1801, NOW.0 + 1801, 0, i64::MIN, i64::MAX] {
            assert_eq!(step(seconds), Step::ReportClockSkew);
        }
        assert_eq!(
            next_step(Trust::Unpaired, Pairing::Idle, ACCEPTANCE, NOW),
            Step::Ignore
        );
    }

    #[test]
    fn trust_needs_a_request_of_ours() {
        let until = Instant::now();
        let by_phone = Pairing::AskedByPhone {
            asked_at: NOW,
            until,
        };
        let ours = next_step(
            Trust::Unpaired,
            Pairing::AskedByUs { until },
            ACCEPTANCE,
            NOW,
        );
        assert_eq!(ours, Step::Trust);
        assert_eq!(
            next_step(Trust::Unpaired, by_phone, ACCEPTANCE, NOW),
            Step::Ignore
        );
        assert_eq!(
            next_step(Trust::Unpaired, by_phone, request(NOW.0), NOW),
            Step::Ignore
        );
        assert_eq!(
            next_step(Trust::Paired, Pairing::Idle, ACCEPTANCE, NOW),
            Step::Ignore
        );
    }

    #[test]
    fn refusal_depends_on_the_state() {
        let ours = Pairing::AskedByUs {
            until: Instant::now(),
        };
        let step = |trust, pairing| next_step(trust, pairing, PairMessage::Refused, NOW);
        assert_eq!(step(Trust::Unpaired, Pairing::Idle), Step::Ignore);
        assert_eq!(step(Trust::Unpaired, ours), Step::ReportRefusal);
        assert_eq!(step(Trust::Paired, Pairing::Idle), Step::Forget);
    }
}
