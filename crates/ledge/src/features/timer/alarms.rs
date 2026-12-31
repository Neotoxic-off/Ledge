//! Alarms, as items of the agenda.

use jiff::{ToSpan, civil::DateTime};
use ledge_core::{
    agenda::{Agenda, Item, ItemId, Kind},
    schedule::Repeat,
    switch::Switch,
};

use crate::features::calendar::describe_repeat;
use crate::hour::hour;

pub fn list(agenda: &Agenda) -> Vec<(ItemId, Item)> {
    let mut alarms: Vec<(ItemId, Item)> = agenda
        .items()
        .filter(|(_, item)| item.kind == Kind::Alarm)
        .map(|(id, item)| (id, item.clone()))
        .collect();
    alarms.sort_by_key(|(_, item)| item.schedule.time);
    alarms
}

/// `07:30  Wake up, weekdays`.
pub fn describe(alarm: &Item) -> String {
    let time = hour(alarm.schedule.time.unwrap_or_default());
    let when = describe_repeat(alarm.schedule.repeat)
        .unwrap_or_else(|| alarm.schedule.date.strftime("%a %-d %b").to_string());
    format!("{time}  {}, {when}", alarm.title)
}

/// Switches an alarm. One that has already rung comes back at its next time.
pub fn toggle(alarm: &mut Item, now: DateTime) {
    if alarm.switch.is_on() {
        alarm.switch = Switch::Off;
        return;
    }
    alarm.switch = Switch::On;
    let schedule = &mut alarm.schedule;
    if schedule.repeat == Repeat::Never && schedule.next_from(now).is_none() {
        let is_later_today = schedule.time.is_some_and(|time| time > now.time());
        schedule.date = if is_later_today {
            now.date()
        } else {
            now.date().saturating_add(1.day())
        };
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Time, date};
    use ledge_core::schedule::Schedule;

    use super::*;

    #[test]
    fn an_alarm_that_rang_comes_back_at_its_next_time() {
        let day = date(2027, 1, 4);
        let mut alarm = Item {
            title: "up".to_owned(),
            schedule: Schedule::once(day, Some(Time::constant(7, 30, 0, 0))),
            kind: Kind::Alarm,
            switch: Switch::Off,
        };
        toggle(&mut alarm, day.at(8, 0, 0, 0));
        assert_eq!(alarm.schedule.date, date(2027, 1, 5));
        assert_eq!(describe(&alarm), "07:30  up, Tue 5 Jan");
        toggle(&mut alarm, day.at(8, 0, 0, 0));
        assert_eq!(alarm.switch, Switch::Off);
        toggle(&mut alarm, date(2027, 1, 6).at(6, 0, 0, 0));
        assert_eq!(alarm.schedule.date, date(2027, 1, 6));
    }
}
