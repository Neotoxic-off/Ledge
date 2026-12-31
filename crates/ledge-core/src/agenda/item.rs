//! What the agenda holds and reports.

use jiff::civil::DateTime;
use serde::{Deserialize, Serialize};

use super::money::Money;
use crate::schedule::{Interval, Repeat, Schedule};
use crate::switch::Switch;

const DAYS_IN_YEAR: u32 = 365;
const WEEKS_IN_YEAR: u32 = 52;
const MONTHS_IN_YEAR: u32 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ItemId(u64);

impl ItemId {
    pub(super) const FIRST: Self = Self(1);

    pub(super) const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    Event,
    Reminder,
    Alarm,
    Bill(Money),
    Subscription(Money),
}

impl Kind {
    /// Alarms and bills are moments: they have no end.
    #[must_use]
    pub const fn takes_time(&self) -> bool {
        matches!(self, Self::Event | Self::Reminder)
    }

    #[must_use]
    pub const fn price(&self) -> Option<&Money> {
        match self {
            Self::Bill(price) | Self::Subscription(price) => Some(price),
            Self::Event | Self::Reminder | Self::Alarm => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    pub title: String,
    /// For a bill or a subscription, the recurrence is the billing period.
    pub schedule: Schedule,
    pub kind: Kind,
    /// Off keeps the item without announcing it.
    pub switch: Switch,
}

impl Item {
    /// Average cost per month, or `None` for what is free or paid once.
    pub(super) fn monthly_price(&self) -> Option<Money> {
        let price = self.kind.price()?;
        let (times_a_year, every) = match self.schedule.repeat {
            Repeat::Never => return None,
            Repeat::Daily { every } => (DAYS_IN_YEAR, every),
            Repeat::Weekly { every, days } => (WEEKS_IN_YEAR * days.len(), every),
            Repeat::Monthly { every, .. } => (MONTHS_IN_YEAR, every),
            Repeat::Yearly { every } => (1, every),
        };
        Some(price.scaled(times_a_year, months_in(every)))
    }
}

/// Divides a yearly amount that is paid only every so often into months.
fn months_in(every: Interval) -> u32 {
    MONTHS_IN_YEAR * u32::from(every.get())
}

/// An item at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Occurrence {
    pub at: DateTime,
    pub id: ItemId,
}

/// What to announce since the previous poll.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Poll {
    pub due: Vec<Occurrence>,
    /// Happened while the PC slept or Ledge was closed: the latest occurrence of each item.
    pub missed: Vec<Occurrence>,
}
