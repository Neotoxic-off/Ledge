//! Everything with a date: events, things to do, alarms, bills and subscriptions.

mod change;
mod editor;
mod entry;
mod free;
mod month;
mod rows;
mod tasks;
mod timeline;
mod view;

use std::{
    cell::{Cell, Ref, RefCell},
    path::Path,
};

use jiff::civil::{Date, DateTime};
use ledge_core::{
    agenda::{Agenda, Item, ItemId, Kind, Occurrence},
    schedule::Repeat,
    store::{load_json, save_json},
    switch::Switch,
};
use ledge_win::shell::Waker;

use super::document::Document;
pub use editor::{Editor, EditorAction};
pub use entry::{Draft, describe, describe_repeat, understand};
pub use free::describe_next;
pub use rows::{RowActions, draw_delete, draw_deleted, draw_item, draw_notice};
pub use tasks::untimed_on;
pub use view::CalendarView;

const AGENDA_FILE: &str = "agenda.json";
/// Older notices give way to new ones.
const MAX_NOTICES: usize = 20;

/// Something that has become due and waits to be seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub id: ItemId,
    pub title: String,
    pub at: DateTime,
}

/// What became due since the last look at the clock.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Due {
    pub alarms: Vec<Notice>,
    /// Everything else, and what was missed while the PC slept.
    pub others: Vec<Notice>,
}

pub struct Planner {
    agenda: RefCell<Agenda>,
    document: Document<Agenda>,
    notices: RefCell<Vec<Notice>>,
    /// The last item removed, until another one is.
    removed: RefCell<Option<Item>>,
    /// Changes when something else has to be shown.
    revision: Cell<u32>,
}

impl Planner {
    pub fn open(folder: &Path, waker: Waker) -> Self {
        let path = folder.join(AGENDA_FILE);
        let (agenda, document) = Document::open(&path, waker, (load_json, save_json));
        Self {
            agenda: RefCell::new(agenda),
            document,
            notices: RefCell::default(),
            removed: RefCell::default(),
            revision: Cell::new(0),
        }
    }

    pub fn agenda(&self) -> Ref<'_, Agenda> {
        self.agenda.borrow()
    }

    pub const fn revision(&self) -> u32 {
        self.revision.get()
    }

    /// Changes one item and saves the agenda.
    pub fn change(&self, id: ItemId, change: impl FnOnce(&mut Item)) {
        if let Some(item) = self.agenda.borrow_mut().get_mut(id) {
            change(item);
        }
        self.save();
    }

    pub fn add(&self, draft: Draft) {
        self.agenda
            .borrow_mut()
            .add(draft.title, draft.schedule, draft.kind);
        self.save();
    }

    pub fn toggle_task(&self, id: ItemId, day: Date) {
        self.change(id, |item| tasks::toggle(item, day));
    }

    pub fn remove(&self, id: ItemId) {
        let removed = self.agenda.borrow_mut().remove(id);
        self.removed.replace(removed);
        self.save();
    }

    /// The title of the item that [`Planner::restore`] would bring back.
    pub fn removed_title(&self) -> Option<String> {
        let removed = self.removed.borrow();
        removed.as_ref().map(|item| item.title.clone())
    }

    pub fn restore(&self) {
        if let Some(item) = self.removed.take() {
            let mut agenda = self.agenda.borrow_mut();
            let id = agenda.add(item.title, item.schedule, item.kind);
            if let Some(restored) = agenda.get_mut(id) {
                restored.switch = item.switch;
            }
        }
        self.save();
    }

    /// Looks at the clock. Call it often, and when the PC wakes up.
    pub fn poll(&self, now: DateTime) -> Due {
        let due = check(&mut self.agenda.borrow_mut(), now);
        if due != Due::default() {
            self.save();
        }
        due
    }

    /// Keeps notices until the user has seen them.
    pub fn announce(&self, notices: Vec<Notice>) {
        let mut waiting = self.notices.borrow_mut();
        waiting.extend(notices);
        let excess = waiting.len().saturating_sub(MAX_NOTICES);
        waiting.drain(..excess);
        self.touch();
    }

    pub fn notices(&self) -> Vec<Notice> {
        self.notices.borrow().clone()
    }

    pub fn dismiss(&self, id: ItemId) {
        self.notices.borrow_mut().retain(|notice| notice.id != id);
        self.touch();
    }

    fn save(&self) {
        self.document.save(self.agenda.borrow().clone());
        self.touch();
    }

    fn touch(&self) {
        self.revision.set(self.revision.get().wrapping_add(1));
    }
}

fn check(agenda: &mut Agenda, now: DateTime) -> Due {
    let poll = agenda.poll(now);
    let mut due = Due::default();
    for occurrence in poll.due {
        let Some(item) = agenda.get_mut(occurrence.id) else {
            continue;
        };
        let notice = notice_of(item, occurrence);
        if item.kind != Kind::Alarm {
            due.others.push(notice);
            continue;
        }
        // An alarm that rang once is spent, like the one of a phone.
        if item.schedule.repeat == Repeat::Never {
            item.switch = Switch::Off;
        }
        due.alarms.push(notice);
    }
    for occurrence in poll.missed {
        due.others.extend(
            agenda
                .get(occurrence.id)
                .map(|item| notice_of(item, occurrence)),
        );
    }
    due
}

fn notice_of(item: &Item, occurrence: Occurrence) -> Notice {
    Notice {
        id: occurrence.id,
        title: item.title.clone(),
        at: occurrence.at,
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::{Time, date};
    use ledge_core::schedule::Schedule;

    use super::*;

    #[test]
    fn alarms_ring_once_and_missed_items_are_told_apart() {
        let day = date(2027, 1, 4);
        let at = |hour| Schedule::once(day, Some(Time::constant(hour, 0, 0, 0)));
        let mut agenda = Agenda::default();
        let alarm = agenda.add("up".to_owned(), at(9), Kind::Alarm);
        agenda.add("call".to_owned(), at(7), Kind::Reminder);
        assert_eq!(check(&mut agenda, day.at(6, 0, 0, 0)), Due::default());
        let due = check(&mut agenda, day.at(9, 0, 1, 0));
        let titles = |notices: &[Notice]| -> Vec<String> {
            notices.iter().map(|notice| notice.title.clone()).collect()
        };
        assert_eq!(titles(&due.alarms), ["up"]);
        assert_eq!(titles(&due.others), ["call"]);
        assert_eq!(agenda.get(alarm).map(|item| item.switch), Some(Switch::Off));
    }
}
