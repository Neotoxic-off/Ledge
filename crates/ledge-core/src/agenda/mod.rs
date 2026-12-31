//! Events, reminders, alarms, bills and subscriptions.

mod free;
mod item;
mod money;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use jiff::ToSpan;
use jiff::civil::{Date, DateTime};
use serde::{Deserialize, Serialize};

pub use free::{Busy, DAY_END, DAY_START, FreeTime, free_times};
pub use item::{Item, ItemId, Kind, Occurrence, Poll};
pub use money::{Currency, Money, MoneyError};

use crate::schedule::Schedule;
use crate::switch::Switch;

/// Older than this, an occurrence is reported as missed instead of due.
const LATE_AFTER_MINUTES: i64 = 2;
/// The clock goes back by one or two hours at the end of summer time, by more when the user corrects it.
const SUMMER_TIME_HOURS: i64 = 2;
/// Bounds the work for one item after a very long absence.
const MAX_OCCURRENCES: usize = 4000;

/// Everything with a date.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agenda {
    items: BTreeMap<ItemId, Item>,
    last_poll: Option<DateTime>,
}

impl Agenda {
    pub fn add(&mut self, title: String, schedule: Schedule, kind: Kind) -> ItemId {
        let id = self
            .items
            .last_key_value()
            .map_or(ItemId::FIRST, |(last, _)| last.next());
        let item = Item {
            title,
            schedule,
            kind,
            switch: Switch::On,
        };
        self.items.insert(id, item);
        id
    }

    pub fn remove(&mut self, id: ItemId) -> Option<Item> {
        self.items.remove(&id)
    }

    #[must_use]
    pub fn get(&self, id: ItemId) -> Option<&Item> {
        self.items.get(&id)
    }

    pub fn get_mut(&mut self, id: ItemId) -> Option<&mut Item> {
        self.items.get_mut(&id)
    }

    pub fn items(&self) -> impl Iterator<Item = (ItemId, &Item)> {
        self.items.iter().map(|(id, item)| (*id, item))
    }

    /// The items of a calendar day, switched on or not.
    pub fn on_day(&self, day: Date) -> impl Iterator<Item = (ItemId, &Item)> {
        self.items()
            .filter(move |(_, item)| item.schedule.is_on(day))
    }

    fn active_items(&self) -> impl Iterator<Item = (ItemId, &Item)> {
        self.items().filter(|(_, item)| item.switch.is_on())
    }

    /// The next occurrence of each active item at `now` or later, soonest first.
    #[must_use]
    pub fn upcoming(&self, now: DateTime) -> Vec<Occurrence> {
        let next = |(id, item): (ItemId, &Item)| {
            let at = item.schedule.next_from(now)?;
            Some(Occurrence { at, id })
        };
        let mut found: Vec<Occurrence> = self.active_items().filter_map(next).collect();
        found.sort_unstable();
        found
    }

    /// Everything that happens after `after` and up to `until` included, in order.
    #[must_use]
    pub fn due_between(&self, after: DateTime, until: DateTime) -> Vec<Occurrence> {
        let Ok(from) = after.checked_add(1.nanosecond()) else {
            return Vec::new();
        };
        let mut found: Vec<Occurrence> = self
            .active_items()
            .flat_map(|(id, item)| {
                item.schedule
                    .occurrences(from)
                    .take_while(|at| *at <= until)
                    .take(MAX_OCCURRENCES)
                    .map(move |at| Occurrence { at, id })
            })
            .collect();
        found.sort_unstable();
        found
    }

    /// Reports what became due since the previous call. Call it often, and when the PC wakes up; save the agenda
    /// after a call that reports something.
    pub fn poll(&mut self, now: DateTime) -> Poll {
        let last = self.last_poll.unwrap_or(now);
        if now < last {
            // Waits for the clock to catch up after summer time, so that nothing rings twice.
            if now.saturating_add(SUMMER_TIME_HOURS.hours()) < last {
                self.last_poll = Some(now);
            }
            return Poll::default();
        }
        self.last_poll = Some(now);
        let recent = now.saturating_sub(LATE_AFTER_MINUTES.minutes());
        let (due, late): (Vec<_>, Vec<_>) = self
            .due_between(last, now)
            .into_iter()
            .partition(|occurrence| occurrence.at >= recent);
        Poll {
            due,
            missed: latest_of_each_item(&late),
        }
    }

    /// Average monthly cost of the recurring bills and subscriptions, one amount per currency.
    #[must_use]
    pub fn monthly_totals(&self) -> Vec<Money> {
        let mut totals: BTreeMap<Currency, Money> = BTreeMap::new();
        for (_, item) in self.active_items() {
            let Some(monthly) = item.monthly_price() else {
                continue;
            };
            totals
                .entry(monthly.currency().clone())
                .and_modify(|total| *total = total.plus(&monthly))
                .or_insert(monthly);
        }
        totals.into_values().collect()
    }
}

/// `occurrences` is in order, so the last one of each item wins.
fn latest_of_each_item(occurrences: &[Occurrence]) -> Vec<Occurrence> {
    let latest: BTreeMap<ItemId, DateTime> = occurrences
        .iter()
        .map(|occurrence| (occurrence.id, occurrence.at))
        .collect();
    let mut found: Vec<Occurrence> = latest
        .into_iter()
        .map(|(id, at)| Occurrence { at, id })
        .collect();
    found.sort_unstable();
    found
}
