//! The timer panel, with its alarms.

mod draw;

use std::rc::Rc;
use std::time::Duration;

use jiff::ZonedDateTime;
use ledge_core::agenda::ItemId;
use ledge_core::timer::format_remaining;
use ledge_core::when::parse_duration;
use ledge_win::Result;
use ledge_win::canvas::Rect;
use ledge_win::surface::{Key, KeyPress};

use super::{Timers, alarms};
use crate::features::calendar::{Planner, understand};
use crate::panel::{KeyHint, PanelSize, Response, View};
use crate::ui::{Gesture, Point, Scroll, TextField, Ui};

const SIZE: PanelSize = PanelSize {
    width: 400.0,
    height: 440.0,
};
const PADDING: f32 = 16.0;
const GAP: f32 = 8.0;
const TAB: f32 = 32.0;

const KEYS: &[KeyHint] = &[
    KeyHint::new("Enter", "Start, or add an alarm"),
    KeyHint::new("Space", "Pause or go on"),
    KeyHint::new("Page Up, Down", "Timer or alarms"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Timer,
    Alarms,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerAction {
    Show(Tab),
    Time,
    Preset(Duration),
    /// Start, pause or go on.
    Main,
    Cancel,
    Silence,
    AlarmEntry,
    AddAlarm,
    ToggleAlarm(ItemId),
    RemoveAlarm(ItemId),
}

pub struct TimerView {
    timers: Rc<Timers>,
    planner: Rc<Planner>,
    tab: Tab,
    time: TextField,
    alarm: TextField,
    /// Why the typed text was refused.
    problem: String,
    list: Scroll,
    revision: u32,
}

impl TimerView {
    pub fn new(timers: Rc<Timers>, planner: Rc<Planner>) -> Self {
        Self {
            time: TextField::new(&format_remaining(timers.chosen())),
            timers,
            revision: planner.revision(),
            planner,
            tab: Tab::Timer,
            alarm: TextField::default(),
            problem: String::new(),
            list: Scroll::default(),
        }
    }

    fn start_typed(&mut self) -> Response {
        match parse_time(self.time.text()) {
            Some(total) => {
                self.problem.clear();
                self.timers.count_down(total);
            }
            None => "Type a time like 5:00 or 20 minutes".clone_into(&mut self.problem),
        }
        Response::Redraw
    }

    fn add_alarm(&mut self) -> Response {
        let now = ZonedDateTime::now().datetime();
        let line = format!("alarm {}", self.alarm.text());
        match understand(&line, now, now.date()) {
            Ok(draft) => {
                self.problem.clear();
                self.planner.add(draft);
                self.alarm.clear();
            }
            Err(_) => "Type a time like 7:30 weekdays".clone_into(&mut self.problem),
        }
        Response::Redraw
    }

    fn main(&mut self) -> Response {
        if self.timers.timer().is_none() {
            return self.start_typed();
        }
        self.timers.toggle_pause();
        Response::Redraw
    }

    fn apply(&mut self, action: TimerAction) -> Response {
        match action {
            TimerAction::Show(tab) => {
                self.tab = tab;
                self.problem.clear();
            }
            TimerAction::Preset(time) => {
                self.time = TextField::new(&format_remaining(time));
                self.timers.count_down(time);
            }
            TimerAction::Main => return self.main(),
            TimerAction::Cancel => self.timers.cancel(),
            TimerAction::Silence => self.timers.silence(),
            TimerAction::AddAlarm => return self.add_alarm(),
            TimerAction::ToggleAlarm(id) => {
                let now = ZonedDateTime::now().datetime();
                self.planner.change(id, |alarm| alarms::toggle(alarm, now));
            }
            TimerAction::RemoveAlarm(id) => self.planner.remove(id),
            TimerAction::Time | TimerAction::AlarmEntry => return Response::Ignored,
        }
        Response::Redraw
    }
}

impl View for TimerView {
    type Action = TimerAction;

    fn name(&self) -> &'static str {
        "Ledge timer"
    }

    fn size(&self) -> PanelSize {
        SIZE
    }

    fn keys(&self) -> &'static [KeyHint] {
        KEYS
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, TimerAction>) -> Result<()> {
        let area = SIZE.area().inset(PADDING);
        if let Some(title) = self.timers.ringing_title() {
            return draw::draw_ringing(ui, area, &title);
        }
        let content = Rect::new(
            area.x,
            area.y + TAB + GAP,
            area.width,
            area.height - TAB - GAP,
        );
        // The content comes first, so that its field has the keyboard.
        match self.tab {
            Tab::Timer => self.draw_timer(ui, content)?,
            Tab::Alarms => self.draw_alarms(ui, content)?,
        }
        self.draw_tabs(ui, Rect::new(area.x, area.y, area.width, TAB))
    }

    fn act(&mut self, action: TimerAction, gesture: Gesture) -> Response {
        let field = match action {
            TimerAction::Time => Some(&mut self.time),
            TimerAction::AlarmEntry => Some(&mut self.alarm),
            _ => None,
        };
        match field {
            Some(field) => {
                if field.apply(gesture) {
                    Response::Redraw
                } else {
                    Response::Ignored
                }
            }
            None if gesture == Gesture::Click => self.apply(action),
            None => Response::Ignored,
        }
    }

    fn press_key(&mut self, press: KeyPress) -> Response {
        let is_running = self.timers.timer().is_some();
        match (press.key, self.tab) {
            _ if self.timers.ringing_title().is_some() => match press.key {
                Key::Enter | Key::Space | Key::Escape => self.apply(TimerAction::Silence),
                _ => Response::Ignored,
            },
            (Key::PageUp, _) => self.apply(TimerAction::Show(Tab::Timer)),
            (Key::PageDown, _) => self.apply(TimerAction::Show(Tab::Alarms)),
            (Key::Enter, Tab::Timer) => self.main(),
            (Key::Space, Tab::Timer) if is_running => self.main(),
            (Key::Enter, Tab::Alarms) => self.add_alarm(),
            _ => Response::Ignored,
        }
    }

    fn scroll(&mut self, _point: Point, steps: f32) -> Response {
        if self.tab == Tab::Alarms && self.list.turn(steps) {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    fn refresh(&mut self) -> bool {
        let has_changed = self.revision != self.planner.revision();
        self.revision = self.planner.revision();
        // The figure changes at each tick.
        has_changed || self.timers.remaining().is_some() || self.timers.ringing_title().is_some()
    }
}

impl Drop for TimerView {
    fn drop(&mut self) {
        self.timers.silence();
    }
}

/// Reads `5:00`, `1:02:03` or `20 minutes`.
fn parse_time(text: &str) -> Option<Duration> {
    if !text.contains(':') {
        return parse_duration(text);
    }
    let parts: Vec<u64> = text
        .trim()
        .split(':')
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    let ([_, rest @ ..], 2..=3) = (parts.as_slice(), parts.len()) else {
        return None;
    };
    if rest.iter().any(|part| *part >= 60) {
        return None;
    }
    let seconds = parts.iter().try_fold(0_u64, |total, part| {
        total.checked_mul(60)?.checked_add(*part)
    })?;
    (seconds > 0).then(|| Duration::from_secs(seconds))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_read_as_figures_or_words() {
        let cases = [
            ("5:00", Some(300)),
            (" 1:02:03 ", Some(3723)),
            ("90s", Some(90)),
            ("0:00", None),
            ("1:75", None),
            ("1:2:3:4", None),
            ("a:1", None),
        ];
        for (text, seconds) in cases {
            assert_eq!(parse_time(text), seconds.map(Duration::from_secs), "{text}");
        }
    }
}
