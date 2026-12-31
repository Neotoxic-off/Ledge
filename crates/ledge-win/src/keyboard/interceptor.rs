//! Decides which keys Ledge takes. It has no access to Windows and keeps no history of the keys.

use std::time::{Duration, Instant};

use windows::Win32::UI::Input::KeyboardAndMouse::{
    VK_ESCAPE, VK_LMENU, VK_LWIN, VK_MENU, VK_RMENU, VK_RWIN,
};

use super::{Combination, Key, Modifiers};

const ESCAPE: Key = Key(VK_ESCAPE.0 as u32);
const ALT_KEYS: [Key; 3] = [
    Key(VK_MENU.0 as u32),
    Key(VK_LMENU.0 as u32),
    Key(VK_RMENU.0 as u32),
];

const WINDOWS_KEYS: [Key; 2] = [Key(VK_LWIN.0 as u32), Key(VK_RWIN.0 as u32)];

/// Who shows the window switcher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AltTab {
    Ledge,
    Windows,
}

/// Who answers the Windows key pressed alone. Its combinations always reach Windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartKey {
    Ledge,
    Windows,
}

/// Which keys Ledge takes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interception {
    pub combinations: Vec<Combination>,
    pub alt_tab: AltTab,
    pub start_key: StartKey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Forward,
    Backward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardEvent {
    /// The user pressed one of the registered combinations.
    Pressed(Combination),
    /// Alt+Tab or Alt+Shift+Tab: show the switcher, or select the next window in it.
    SwitchStep(Direction),
    /// Alt was released: go to the selected window.
    SwitchDone,
    /// Escape: close the switcher and stay in the current window.
    SwitchCancelled,
    /// The Windows key was pressed and released alone.
    StartPressed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Transition {
    Down,
    Up,
}

/// What happens to a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Verdict {
    /// Other programs receive it.
    Pass(Option<KeyboardEvent>),
    /// Other programs never see it.
    Swallow(Option<KeyboardEvent>),
    /// Other programs receive it, after an unassigned key: they no longer see a lone modifier.
    Hide(KeyboardEvent),
}

/// Windows repeats a held key at least this often. A later press is a new one: the release was
/// lost, for example because an elevated window had the keyboard.
const LONGEST_REPEAT: Duration = Duration::from_millis(1_500);

/// A swallowed key and its last press.
struct Held {
    key: Key,
    since: Instant,
}

pub(super) struct Interceptor {
    interception: Interception,
    is_switching: bool,
    /// The swallowed keys that are still down. Their release must be swallowed too.
    swallowed: Vec<Held>,
    /// The Windows key that is down, while no other key was pressed.
    lone_windows_key: Option<Key>,
}

impl Interceptor {
    pub(super) fn new(interception: Interception) -> Self {
        Self {
            interception,
            is_switching: false,
            swallowed: Vec::new(),
            lone_windows_key: None,
        }
    }

    /// Gives every key back to the programs.
    pub(super) fn forget(&mut self) {
        self.is_switching = false;
        self.swallowed.clear();
        self.lone_windows_key = None;
    }

    pub(super) fn decide_at(
        &mut self,
        key: Key,
        transition: Transition,
        modifiers: Modifiers,
        now: Instant,
    ) -> Verdict {
        match transition {
            Transition::Down => self.press_at(Combination { modifiers, key }, now),
            Transition::Up => self.release(key),
        }
    }

    fn press_at(&mut self, pressed: Combination, now: Instant) -> Verdict {
        self.follow_windows_key(pressed);
        let is_repeat = self.is_repeat(pressed.key, now);
        let Some(event) = self.event_for(pressed) else {
            return if is_repeat {
                Verdict::Swallow(None)
            } else {
                Verdict::Pass(None)
            };
        };
        self.is_switching = match event {
            KeyboardEvent::SwitchStep(_) => true,
            KeyboardEvent::SwitchCancelled => false,
            _ => self.is_switching,
        };
        if !is_repeat {
            self.swallowed.push(Held {
                key: pressed.key,
                since: now,
            });
        }
        // Holding Tab goes through the windows, but holding a shortcut runs it once.
        if is_repeat && matches!(event, KeyboardEvent::Pressed(_)) {
            return Verdict::Swallow(None);
        }
        Verdict::Swallow(Some(event))
    }

    /// Whether a swallowed key is still held. Forgets it when its release was lost.
    fn is_repeat(&mut self, key: Key, now: Instant) -> bool {
        let Some(index) = self.swallowed.iter().position(|held| held.key == key) else {
            return false;
        };
        if now.duration_since(self.swallowed[index].since) > LONGEST_REPEAT {
            self.swallowed.swap_remove(index);
            return false;
        }
        self.swallowed[index].since = now;
        true
    }

    fn follow_windows_key(&mut self, pressed: Combination) {
        let is_first = pressed.modifiers == Modifiers::NONE && WINDOWS_KEYS.contains(&pressed.key);
        // Windows repeats the key while it is held.
        let is_repeat = self.lone_windows_key == Some(pressed.key);
        self.lone_windows_key = (is_first || is_repeat).then_some(pressed.key);
    }

    fn event_for(&self, pressed: Combination) -> Option<KeyboardEvent> {
        if self.is_switching && pressed.key == ESCAPE {
            return Some(KeyboardEvent::SwitchCancelled);
        }
        if self.interception.alt_tab == AltTab::Ledge
            && let Some(direction) = switch_direction(pressed)
        {
            return Some(KeyboardEvent::SwitchStep(direction));
        }
        self.interception
            .combinations
            .contains(&pressed)
            .then_some(KeyboardEvent::Pressed(pressed))
    }

    fn release(&mut self, key: Key) -> Verdict {
        if let Some(index) = self.swallowed.iter().position(|held| held.key == key) {
            self.swallowed.swap_remove(index);
            return Verdict::Swallow(None);
        }
        if self.is_switching && ALT_KEYS.contains(&key) {
            self.is_switching = false;
            // The program that saw Alt go down must see it go up.
            return Verdict::Pass(Some(KeyboardEvent::SwitchDone));
        }
        let was_alone = self.lone_windows_key.take() == Some(key);
        if was_alone && self.interception.start_key == StartKey::Ledge {
            return Verdict::Hide(KeyboardEvent::StartPressed);
        }
        Verdict::Pass(None)
    }
}

fn switch_direction(pressed: Combination) -> Option<Direction> {
    if pressed.key != Key::TAB {
        return None;
    }
    if pressed.modifiers == Modifiers::ALT {
        Some(Direction::Forward)
    } else if pressed.modifiers == Modifiers::ALT | Modifiers::SHIFT {
        Some(Direction::Backward)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Transition::{Down, Up},
        Verdict::{Hide, Pass, Swallow},
        *,
    };

    impl Interceptor {
        fn decide(&mut self, key: Key, transition: Transition, held: Modifiers) -> Verdict {
            self.decide_at(key, transition, held, Instant::now())
        }
    }

    #[test]
    fn a_key_whose_release_was_lost_is_not_eaten_later() {
        let mut keys = interceptor(AltTab::Ledge);
        let start = Instant::now();
        let first = keys.decide_at(Key::TAB, Down, ALT, start);
        assert!(matches!(first, Swallow(Some(_))));
        let later = start + LONGEST_REPEAT + Duration::from_millis(1);
        assert_eq!(
            keys.decide_at(Key::TAB, Down, Modifiers::NONE, later),
            Pass(None)
        );
    }

    const G: Key = Key(0x47);
    const LEFT_ALT: Key = ALT_KEYS[1];
    const ALT: Modifiers = Modifiers::ALT;

    fn shortcut() -> Combination {
        Combination {
            modifiers: Modifiers::WINDOWS | ALT,
            key: G,
        }
    }

    fn interceptor(alt_tab: AltTab) -> Interceptor {
        Interceptor::new(Interception {
            combinations: vec![shortcut()],
            alt_tab,
            start_key: StartKey::Ledge,
        })
    }

    #[test]
    fn registered_combination_is_swallowed_and_reported_once_while_held() {
        let mut keys = interceptor(AltTab::Ledge);
        let modifiers = shortcut().modifiers;
        let pressed = Some(KeyboardEvent::Pressed(shortcut()));
        assert_eq!(keys.decide(G, Down, modifiers), Swallow(pressed));
        assert_eq!(keys.decide(G, Down, modifiers), Swallow(None));
        // The modifiers may be released first.
        assert_eq!(keys.decide(G, Down, Modifiers::NONE), Swallow(None));
        assert_eq!(keys.decide(G, Up, Modifiers::NONE), Swallow(None));
        assert_eq!(keys.decide(G, Up, Modifiers::NONE), Pass(None));
        assert_eq!(keys.decide(G, Down, modifiers), Swallow(pressed));
    }

    #[test]
    fn other_combinations_reach_the_programs() {
        let mut keys = interceptor(AltTab::Ledge);
        let extra = shortcut().modifiers | Modifiers::SHIFT;
        for (key, modifiers) in [
            (G, Modifiers::NONE),
            (G, ALT),
            (G, extra),
            (Key(0x48), shortcut().modifiers),
            (Key::TAB, Modifiers::NONE),
            (Key::TAB, ALT | Modifiers::CONTROL),
            (ESCAPE, ALT),
        ] {
            assert_eq!(keys.decide(key, Down, modifiers), Pass(None));
            assert_eq!(keys.decide(key, Up, modifiers), Pass(None));
        }
    }

    #[test]
    fn alt_tab_steps_until_alt_is_released() {
        let mut keys = interceptor(AltTab::Ledge);
        let forward = Some(KeyboardEvent::SwitchStep(Direction::Forward));
        let backward = Some(KeyboardEvent::SwitchStep(Direction::Backward));
        assert_eq!(keys.decide(Key::TAB, Down, ALT), Swallow(forward));
        assert_eq!(keys.decide(Key::TAB, Down, ALT), Swallow(forward));
        assert_eq!(keys.decide(Key::TAB, Up, ALT), Swallow(None));
        let shifted = ALT | Modifiers::SHIFT;
        assert_eq!(keys.decide(Key::TAB, Down, shifted), Swallow(backward));
        assert_eq!(keys.decide(Key::TAB, Up, shifted), Swallow(None));
        let done = Some(KeyboardEvent::SwitchDone);
        assert_eq!(keys.decide(LEFT_ALT, Up, Modifiers::NONE), Pass(done));
        assert_eq!(keys.decide(LEFT_ALT, Up, Modifiers::NONE), Pass(None));
    }

    #[test]
    fn escape_cancels_the_switch() {
        let mut keys = interceptor(AltTab::Ledge);
        keys.decide(Key::TAB, Down, ALT);
        keys.decide(Key::TAB, Up, ALT);
        let cancelled = Some(KeyboardEvent::SwitchCancelled);
        assert_eq!(keys.decide(ESCAPE, Down, ALT), Swallow(cancelled));
        assert_eq!(keys.decide(ESCAPE, Up, ALT), Swallow(None));
        assert_eq!(keys.decide(LEFT_ALT, Up, Modifiers::NONE), Pass(None));
    }

    #[test]
    fn the_windows_key_counts_only_when_pressed_alone() {
        const LEFT_WINDOWS: Key = WINDOWS_KEYS[0];
        const HELD: Modifiers = Modifiers::WINDOWS;
        let mut keys = interceptor(AltTab::Windows);
        for modifiers in [Modifiers::NONE, HELD] {
            assert_eq!(keys.decide(LEFT_WINDOWS, Down, modifiers), Pass(None));
        }
        let start = Hide(KeyboardEvent::StartPressed);
        assert_eq!(keys.decide(LEFT_WINDOWS, Up, HELD), start);
        // Win+E belongs to Windows.
        let other = Key(0x45);
        assert_eq!(keys.decide(LEFT_WINDOWS, Down, Modifiers::NONE), Pass(None));
        assert_eq!(keys.decide(other, Down, HELD), Pass(None));
        assert_eq!(keys.decide(other, Up, HELD), Pass(None));
        assert_eq!(keys.decide(LEFT_WINDOWS, Up, HELD), Pass(None));
        // Another modifier was already held.
        assert_eq!(
            keys.decide(LEFT_WINDOWS, Down, Modifiers::CONTROL),
            Pass(None)
        );
        assert_eq!(keys.decide(LEFT_WINDOWS, Up, HELD), Pass(None));
    }

    #[test]
    fn alt_tab_is_left_to_windows_when_asked() {
        let mut keys = interceptor(AltTab::Windows);
        assert_eq!(keys.decide(Key::TAB, Down, ALT), Pass(None));
    }
}
