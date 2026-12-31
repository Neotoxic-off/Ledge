//! Battery status of the phone.

use serde::Deserialize;

use crate::event::EventKind;
use crate::lenient::{Flag, Integer};

const LOW_THRESHOLD_EVENT: Integer = Integer(1);

/// From 0 to 100.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Percent(u8);

impl Percent {
    const MAX: u8 = 100;

    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }

    fn new(value: i64) -> Option<Self> {
        u8::try_from(value)
            .ok()
            .filter(|&percent| percent <= Self::MAX)
            .map(Self)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BatteryLevel {
    Known(Percent),
    /// The phone has no battery or does not say.
    Unknown,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PowerSource {
    Battery,
    Charger,
}

/// The phone decides what low means.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ChargeWarning {
    None,
    Low,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BatteryStatus {
    pub level: BatteryLevel,
    pub source: PowerSource,
    pub warning: ChargeWarning,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct BatteryBody {
    current_charge: Option<Integer>,
    is_charging: Option<Flag>,
    threshold_event: Option<Integer>,
}

pub(super) fn read(body: &BatteryBody) -> EventKind {
    let percent = body
        .current_charge
        .and_then(|charge| Percent::new(charge.0));
    let is_low = body.threshold_event == Some(LOW_THRESHOLD_EVENT);
    EventKind::Battery(BatteryStatus {
        level: percent.map_or(BatteryLevel::Unknown, BatteryLevel::Known),
        source: if Flag::is_set(body.is_charging) {
            PowerSource::Charger
        } else {
            PowerSource::Battery
        },
        warning: if is_low {
            ChargeWarning::Low
        } else {
            ChargeWarning::None
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packet::PacketKind;
    use serde_json::json;

    #[test]
    fn battery_level_out_of_range_is_unknown() {
        let cases = [
            (-1, BatteryLevel::Unknown),
            (0, BatteryLevel::Known(Percent(0))),
            (100, BatteryLevel::Known(Percent(100))),
            (101, BatteryLevel::Unknown),
        ];
        for (charge, level) in cases {
            let body = json!({ "currentCharge": charge, "isCharging": true, "thresholdEvent": 1 });
            let status = BatteryStatus {
                level,
                source: PowerSource::Charger,
                warning: ChargeWarning::Low,
            };
            assert_eq!(
                super::super::read_json(PacketKind::Battery, &body),
                Some(EventKind::Battery(status))
            );
        }
    }
}
