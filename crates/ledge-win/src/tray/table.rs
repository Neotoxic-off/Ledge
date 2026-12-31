//! The icons received so far.

use super::{
    TrayIcon, TrayKey,
    message::{Message, Verb},
};
use crate::{apps::Icon, windows_list::WindowId};

/// How to reach the program of an icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    pub owner: WindowId,
    pub id: u32,
    pub callback: u32,
    /// The behaviour the program asked for: 0, 3 or 4.
    pub version: u32,
}

struct Entry {
    shown: TrayIcon,
    target: Target,
    is_hidden: bool,
}

#[derive(Default)]
pub struct Table(Vec<Entry>);

impl Table {
    /// Returns false when the message is about an icon that is not known. `picture` is the icon of
    /// the message, already copied.
    pub fn apply(&mut self, message: Message, picture: Option<Icon>) -> bool {
        let known = self
            .0
            .iter()
            .position(|entry| entry.shown.key == message.key);
        match (message.verb, known) {
            (Verb::Delete, Some(index)) => {
                self.0.remove(index);
            }
            (Verb::SetVersion(version), Some(index)) => self.0[index].target.version = version,
            (Verb::Add | Verb::Modify, Some(index)) => self.0[index].update(message, picture),
            // A program that was there before Ledge may only ever modify its icon.
            (Verb::Add | Verb::Modify, None) if message.callback.is_some() => {
                let mut entry = Entry::new(&message);
                entry.update(message, picture);
                self.0.push(entry);
            }
            _ => return false,
        }
        true
    }

    /// Drops the icons whose program is gone. Returns true when there was one.
    pub fn retain_owners(&mut self, is_alive: impl Fn(WindowId) -> bool) -> bool {
        let before = self.0.len();
        self.0.retain(|entry| is_alive(entry.target.owner));
        self.0.len() != before
    }

    pub fn icons(&self) -> Vec<TrayIcon> {
        self.0
            .iter()
            .filter(|entry| !entry.is_hidden)
            .map(|entry| entry.shown.clone())
            .collect()
    }

    pub fn target(&self, key: TrayKey) -> Option<Target> {
        self.0
            .iter()
            .find(|entry| entry.shown.key == key)
            .map(|entry| entry.target)
    }
}

impl Entry {
    const fn new(message: &Message) -> Self {
        Self {
            shown: TrayIcon {
                key: message.key,
                tip: String::new(),
                icon: None,
            },
            target: Target {
                owner: message.owner,
                id: message.id,
                callback: 0,
                version: 0,
            },
            is_hidden: false,
        }
    }

    fn update(&mut self, message: Message, picture: Option<Icon>) {
        // An icon with an identifier can move to a new window of its program.
        self.target.owner = message.owner;
        self.target.id = message.id;
        self.target.callback = message.callback.unwrap_or(self.target.callback);
        self.is_hidden = message.is_hidden.unwrap_or(self.is_hidden);
        if let Some(tip) = message.tip {
            self.shown.tip = tip;
        }
        if message.icon.is_some() {
            self.shown.icon = picture;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::message::{parse, tests::data},
        *,
    };

    const CALLBACK: u32 = 0x01;

    fn send(table: &mut Table, verb: u32, fields: &[(usize, u32)]) -> Option<bool> {
        parse(&data(verb, fields)).map(|message| table.apply(message, None))
    }

    #[test]
    fn an_icon_lives_from_add_to_delete() {
        let mut table = Table::default();
        let icon = [(12, 7), (16, 1), (20, CALLBACK), (24, 1025)];
        assert_eq!(send(&mut table, 0, &icon), Some(true));
        // Its version comes in a message of its own.
        assert_eq!(
            send(&mut table, 4, &[(12, 7), (16, 1), (808, 4)]),
            Some(true)
        );
        let key = table.icons().first().map(|shown| shown.key);
        let target = key.and_then(|key| table.target(key));
        assert_eq!(
            target.map(|target| (target.callback, target.version)),
            Some((1025, 4))
        );
        assert_eq!(send(&mut table, 2, &[(12, 7), (16, 1)]), Some(true));
        assert_eq!(send(&mut table, 2, &[(12, 7), (16, 1)]), Some(false));
    }

    #[test]
    fn icons_of_dead_programs_are_dropped() {
        let mut table = Table::default();
        for owner in [7, 8] {
            send(&mut table, 0, &[(12, owner), (20, CALLBACK)]);
        }
        assert!(table.retain_owners(|owner| owner == WindowId::from_number(8)));
        assert_eq!(table.icons().len(), 1);
        assert!(!table.retain_owners(|_| true));
    }

    #[test]
    fn a_hidden_icon_is_kept_but_not_listed() {
        const STATE: u32 = 0x08;
        let mut table = Table::default();
        send(&mut table, 0, &[(20, CALLBACK | STATE), (288, 1), (292, 1)]);
        assert_eq!(table.icons().len(), 0);
        send(&mut table, 1, &[(20, STATE), (288, 0), (292, 1)]);
        assert_eq!(table.icons().len(), 1);
    }
}
