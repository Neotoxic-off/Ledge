//! How the timer panel is drawn.

use std::time::{Duration, Instant};

use ledge_core::agenda::{Item, ItemId};
use ledge_core::timer::{Timer, format_remaining};
use ledge_win::Result;
use ledge_win::canvas::{Align, Rect};

use super::super::alarms;
use super::{GAP, Tab, TimerAction, TimerView};
use crate::ui::{Rows, Slot, TextRole, Ui};

const FIGURE: f32 = 88.0;
const FLOOR: f32 = 4.0;
const PRESET: f32 = 40.0;
const MAIN: f32 = 44.0;
const SIDE_BUTTON: f32 = 112.0;
const ALARM: f32 = 56.0;
const DELETE: f32 = 40.0;
const PRESETS: [(&str, Duration); 4] = [
    ("1 min", Duration::from_mins(1)),
    ("5 min", Duration::from_mins(5)),
    ("10 min", Duration::from_mins(10)),
    ("25 min", Duration::from_mins(25)),
];
const DELETE_ICON: char = '\u{E74D}';

impl TimerView {
    pub(super) fn draw_tabs(&self, ui: &mut Ui<'_, '_, TimerAction>, area: Rect) -> Result<()> {
        let width = area.width / 2.0;
        for (tab, name, left) in [
            (Tab::Timer, "Timer", area.x),
            (Tab::Alarms, "Alarms", area.x + width),
        ] {
            let slot = Slot {
                area: Rect::new(left, area.y, width, area.height),
                name,
                action: TimerAction::Show(tab),
            };
            ui.segment(slot, tab == self.tab)?;
        }
        Ok(())
    }

    pub(super) fn draw_timer(
        &mut self,
        ui: &mut Ui<'_, '_, TimerAction>,
        area: Rect,
    ) -> Result<()> {
        let timer = self.timers.timer();
        let mut rows = Rows::new(area, GAP);
        let figure = rows.row(FIGURE);
        if let Some(timer) = timer {
            // A control as well: the keyboard stays in the same place when the timer starts.
            ui.region(Slot {
                area: figure,
                name: "Pause or go on",
                action: TimerAction::Main,
            });
            draw_countdown(ui, figure, timer)?;
        } else {
            let slot = Slot {
                area: figure,
                name: "Time of the timer",
                action: TimerAction::Time,
            };
            ui.styled_field(slot, &mut self.time, "5:00", TextRole::LargeFigure)?;
        }
        ui.canvas.alert(&self.problem);
        ui.note(&self.problem, rows.row(PRESET), Align::Left)?;
        let presets = rows.row(PRESET);
        draw_timer_buttons(ui, foot(area), timer)?;
        draw_presets(ui, presets)
    }

    pub(super) fn draw_alarms(
        &mut self,
        ui: &mut Ui<'_, '_, TimerAction>,
        area: Rect,
    ) -> Result<()> {
        let foot = foot(area);
        self.draw_alarm_entry(ui, foot)?;
        let note = Rect::new(area.x, foot.y - PRESET, area.width, PRESET);
        let alarms = alarms::list(&self.planner.agenda());
        let line = if self.problem.is_empty() && alarms.is_empty() {
            "No alarm. Type a time below to add one."
        } else {
            &self.problem
        };
        ui.canvas.alert(&self.problem);
        ui.note(line, note, Align::Left)?;
        let list = Rect::new(area.x, area.y, area.width, note.y - area.y);
        let content = alarms.iter().map(|_| ALARM + GAP).sum();
        ui.scrolled(list, content, &mut self.list, |ui, place| {
            let mut rows = Rows::new(place, GAP);
            alarms
                .iter()
                .try_for_each(|(id, alarm)| draw_alarm(ui, rows.row(ALARM), *id, alarm))
        })
    }

    fn draw_alarm_entry(&mut self, ui: &mut Ui<'_, '_, TimerAction>, foot: Rect) -> Result<()> {
        let field = Rect::new(foot.x, foot.y, foot.width - SIDE_BUTTON - GAP, MAIN);
        let entry = Slot {
            area: field,
            name: "New alarm",
            action: TimerAction::AlarmEntry,
        };
        ui.field(entry, &mut self.alarm, "7:30 weekdays")?;
        ui.main_button(Slot {
            area: Rect::new(field.right() + GAP, foot.y, SIDE_BUTTON, MAIN),
            name: "Add",
            action: TimerAction::AddAlarm,
        })
    }
}

fn foot(area: Rect) -> Rect {
    Rect::new(area.x, area.bottom() - MAIN, area.width, MAIN)
}

/// What rings, and one way to stop it.
pub(super) fn draw_ringing(
    ui: &mut Ui<'_, '_, TimerAction>,
    area: Rect,
    title: &str,
) -> Result<()> {
    let line = Rect::new(area.x, area.y + FIGURE, area.width, FIGURE);
    let style = TextRole::Figure.style(ui.theme.text, Align::Center);
    ui.canvas.alert(title);
    ui.canvas.text(title, line, &style)?;
    ui.main_button(Slot {
        area: foot(area),
        name: "Stop",
        action: TimerAction::Silence,
    })
}

fn draw_presets(ui: &mut Ui<'_, '_, TimerAction>, area: Rect) -> Result<()> {
    let width = (area.width + GAP) / 4.0;
    let mut left = area.x;
    for (name, time) in PRESETS {
        ui.button(Slot {
            area: Rect::new(left, area.y, width - GAP, area.height),
            name,
            action: TimerAction::Preset(time),
        })?;
        left += width;
    }
    Ok(())
}

fn draw_timer_buttons(
    ui: &mut Ui<'_, '_, TimerAction>,
    foot: Rect,
    timer: Option<Timer>,
) -> Result<()> {
    let name = match timer {
        None => "Start",
        Some(timer) if timer.is_paused() => "Go on",
        Some(_) => "Pause",
    };
    let left = foot.x + SIDE_BUTTON + GAP;
    ui.main_button(Slot {
        area: Rect::new(left, foot.y, foot.right() - left, MAIN),
        name,
        action: TimerAction::Main,
    })?;
    if timer.is_none() {
        return Ok(());
    }
    ui.button(Slot {
        area: Rect::new(foot.x, foot.y, SIDE_BUTTON, MAIN),
        name: "Cancel",
        action: TimerAction::Cancel,
    })
}

fn draw_alarm(ui: &mut Ui<'_, '_, TimerAction>, row: Rect, id: ItemId, alarm: &Item) -> Result<()> {
    let switch = Slot {
        area: Rect::new(row.x, row.y, row.width - DELETE, row.height),
        name: &alarms::describe(alarm),
        action: TimerAction::ToggleAlarm(id),
    };
    ui.toggle(switch, alarm.switch.is_on())?;
    let delete = Slot {
        area: Rect::new(row.right() - DELETE, row.y, DELETE, row.height),
        name: &format!("Delete {}", alarm.title),
        action: TimerAction::RemoveAlarm(id),
    };
    ui.icon_button(delete, DELETE_ICON)
}

/// The figure stands on a line that shortens.
fn draw_countdown(ui: &Ui<'_, '_, TimerAction>, area: Rect, timer: Timer) -> Result<()> {
    let left = timer.remaining(Instant::now());
    ui.text(&format_remaining(left), area, TextRole::LargeFigure)?;
    let floor = Rect::new(area.x, area.bottom() - FLOOR, area.width, FLOOR);
    ui.canvas.fill(floor, 0.0, ui.theme.track);
    let share = left.div_duration_f32(timer.total().max(Duration::from_secs(1)));
    let rest = Rect::new(floor.x, floor.y, floor.width * share, FLOOR);
    ui.canvas.fill(rest, 0.0, ui.theme.accent);
    Ok(())
}
