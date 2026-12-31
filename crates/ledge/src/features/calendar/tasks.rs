//! Things to do: reminders without a time, ticked by switching them off.

use jiff::{ToSpan, civil::Date};
use ledge_core::{
    agenda::{Agenda, Item, ItemId, Kind},
    schedule::Repeat,
    switch::Switch,
};

pub fn is_task(item: &Item) -> bool {
    item.kind == Kind::Reminder && item.schedule.time.is_none()
}

/// What has no time on a day. Today also shows what is late.
pub fn untimed_on(agenda: &Agenda, day: Date, today: Date) -> Vec<(ItemId, Item)> {
    let is_late = |item: &Item| {
        day == today
            && is_task(item)
            && item.switch.is_on()
            && item.schedule.repeat == Repeat::Never
            && item.schedule.date < today
    };
    agenda
        .items()
        .filter(|(_, item)| item.schedule.time.is_none())
        .filter(|(_, item)| item.schedule.is_on(day) || is_late(item))
        .map(|(id, item)| (id, item.clone()))
        .collect()
}

/// Ticks a task or takes the tick back. One that repeats goes on to its next day.
pub fn toggle(item: &mut Item, day: Date) {
    if item.schedule.repeat != Repeat::Never {
        let next = item.schedule.day_from(day.saturating_add(1.day()));
        item.schedule.date = next.unwrap_or(item.schedule.date);
        return;
    }
    item.switch = match item.switch {
        Switch::On => Switch::Off,
        Switch::Off => Switch::On,
    };
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use ledge_core::schedule::{Interval, Schedule};

    use super::*;

    const MONDAY: Date = date(2027, 1, 4);

    fn add(agenda: &mut Agenda, title: &str, day: Date, repeat: Repeat) -> ItemId {
        let schedule = Schedule {
            date: day,
            time: None,
            end: None,
            repeat,
        };
        agenda.add(title.to_owned(), schedule, Kind::Reminder)
    }

    fn titles(agenda: &Agenda, day: Date) -> Vec<String> {
        let found = untimed_on(agenda, day, MONDAY);
        found.into_iter().map(|(_, item)| item.title).collect()
    }

    #[test]
    fn late_tasks_stay_on_today_until_they_are_done() {
        let mut agenda = Agenda::default();
        let late = add(&mut agenda, "late", date(2027, 1, 1), Repeat::Never);
        add(&mut agenda, "now", MONDAY, Repeat::Never);
        assert_eq!(titles(&agenda, MONDAY), ["late", "now"]);
        assert_eq!(titles(&agenda, date(2027, 1, 5)), Vec::<String>::new());
        if let Some(item) = agenda.get_mut(late) {
            toggle(item, MONDAY);
        }
        assert_eq!(titles(&agenda, MONDAY), ["now"]);
        assert_eq!(titles(&agenda, date(2027, 1, 1)), ["late"]);
    }

    #[test]
    fn a_repeated_task_moves_to_its_next_day() {
        let mut agenda = Agenda::default();
        let daily = Repeat::Daily {
            every: Interval::ONE,
        };
        let id = add(&mut agenda, "daily", MONDAY, daily);
        if let Some(item) = agenda.get_mut(id) {
            toggle(item, MONDAY);
        }
        assert_eq!(titles(&agenda, MONDAY), Vec::<String>::new());
        assert_eq!(titles(&agenda, date(2027, 1, 5)), ["daily"]);
    }
}
