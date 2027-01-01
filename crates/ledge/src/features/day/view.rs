//! The panel of the day.

use std::rc::Rc;

use jiff::{ZonedDateTime, civil::DateTime};
use ledge_core::{
    agenda::{Item, ItemId},
    settings::Feature,
    timer::format_remaining,
};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
    media::MediaCommand,
    surface::{Key, KeyPress},
};

use super::{
    head::{HEAD, WEEK, draw_head, draw_week},
    player::{PLAYER, draw_player},
};
use crate::{
    features::{
        PanelKind,
        calendar::{
            Editor, EditorAction, Planner, RowActions, describe, describe_next, draw_delete,
            draw_deleted, draw_item, draw_notice, understand, untimed_on,
        },
        music::{Music, Playing},
        notifications::{Notice, Notifications},
        outbox::{Outbox, Request},
        timer::Timers,
    },
    hour::hour,
    panel::{KeyHint, PanelSize, Response, View},
    preferences::Preferences,
    ui::{Gesture, Point, Rows, Scroll, Slot, TextField, TextRole, Ui},
};

const WIDTH: f32 = 360.0;
/// The most it takes, and what the fields of a change need.
const TALLEST: f32 = 480.0;
/// Room for what a typed line means, when nothing else is listed.
const SHORTEST_LIST: f32 = 72.0;
const PADDING: f32 = 16.0;
const GAP: f32 = 10.0;
const ROW: f32 = 40.0;
const TIME: f32 = 56.0;
const FIELD: f32 = 40.0;
const DELETE: f32 = 32.0;
const FREE: f32 = 20.0;
const VISIBLE_NOTICES: usize = 3;
const HINT: &str = "Add to today: lunch 13:00";
const KEYS: &[KeyHint] = &[KeyHint::new("Enter", "Add it, or keep the change")];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DayAction {
    Toggle(ItemId),
    Edit(ItemId),
    Editor(EditorAction),
    /// The field that adds something.
    Entry,
    Remove(ItemId),
    /// Brings back what was just deleted.
    Restore,
    Dismiss(ItemId),
    Open(PanelKind),
    Media(MediaCommand),
}

type Listed = Vec<(ItemId, Item)>;

/// What the page is made of.
pub struct DaySources {
    pub planner: Rc<Planner>,
    pub timers: Rc<Timers>,
    pub preferences: Rc<Preferences>,
    pub outbox: Rc<Outbox>,
    pub notifications: Rc<Notifications>,
    pub music: Rc<Music>,
}

pub struct DayView {
    sources: DaySources,
    now: DateTime,
    list: Scroll,
    entry: TextField,
    editor: Editor,
    /// Something was deleted here, and can come back.
    has_removed: bool,
    /// How many notifications wait, and the title of the last one.
    messages: Option<String>,
    playing: Option<Playing>,
    /// The state of the player that is shown.
    music_revision: u64,
    revision: u32,
}

impl DayView {
    pub fn new(sources: DaySources, now: DateTime) -> Self {
        Self {
            revision: sources.planner.revision(),
            editor: Editor::new(Rc::clone(&sources.planner)),
            has_removed: false,
            playing: sources.music.playing(),
            music_revision: sources.music.revision(),
            messages: describe_messages(&sources.notifications.notices()),
            sources,
            now,
            list: Scroll::default(),
            entry: TextField::default(),
        }
    }

    fn has_calendar(&self) -> bool {
        let preferences = self.sources.preferences.get();
        preferences.feature(Feature::Calendar).is_on()
    }

    /// What is still to come today, first in time first.
    fn next(&self) -> Listed {
        let agenda = self.sources.planner.agenda();
        let mut next: Listed = agenda
            .on_day(self.now.date())
            .filter(|(_, item)| item.switch.is_on())
            .filter(|(_, item)| {
                item.schedule
                    .time
                    .is_some_and(|time| time >= self.now.time())
            })
            .map(|(id, item)| (id, item.clone()))
            .collect();
        next.sort_by_key(|(_, item)| item.schedule.time);
        next
    }

    /// What is still to come, then what has no time.
    fn listed(&self) -> (Listed, Listed) {
        if !self.has_calendar() {
            return (Vec::new(), Vec::new());
        }
        let today = self.now.date();
        let tasks = untimed_on(&self.sources.planner.agenda(), today, today);
        (self.next(), tasks)
    }

    /// What waits in another panel.
    fn draw_links(&self, ui: &mut Ui<'_, '_, DayAction>, rows: &mut Rows) -> Result<()> {
        if let Some(playing) = self.playing.as_ref().filter(|_| !self.editor.is_open()) {
            draw_player(ui, rows.row(PLAYER), playing)?;
        }
        if let Some(name) = &self.messages {
            ui.button(Slot {
                area: rows.row(ROW),
                name,
                action: DayAction::Open(PanelKind::Notifications),
            })?;
        }
        if let Some(left) = self.sources.timers.remaining() {
            ui.button(Slot {
                area: rows.row(ROW),
                name: &format!("Timer: {} left", format_remaining(left)),
                action: DayAction::Open(PanelKind::Timer),
            })?;
        }
        Ok(())
    }

    /// As tall as what the panel tells.
    fn height(&self) -> f32 {
        if self.editor.is_open() {
            return TALLEST;
        }
        let planner = &self.sources.planner;
        let notices = planner.notices().len().min(VISIBLE_NOTICES);
        let timer = usize::from(self.sources.timers.remaining().is_some());
        let mut height = 2.0 * PADDING + HEAD;
        let messages = usize::from(self.messages.is_some());
        height += self.playing.as_ref().map_or(0.0, |_| GAP + PLAYER);
        height += (0..notices + timer + messages)
            .map(|_| GAP + ROW)
            .sum::<f32>();
        if self.has_calendar() {
            height += GAP + WEEK + GAP + FIELD;
            if notices == 0 && describe_next(&planner.agenda(), self.now).is_some() {
                height += GAP + FREE;
            }
        }
        let (next, tasks) = self.listed();
        let list: f32 = next.iter().chain(&tasks).map(|_| ROW).sum();
        (height + GAP + list.max(SHORTEST_LIST)).min(TALLEST)
    }

    fn draw_list(&mut self, ui: &mut Ui<'_, '_, DayAction>, area: Rect) -> Result<()> {
        let (next, tasks) = self.listed();
        if next.is_empty() && tasks.is_empty() {
            return ui.note("Nothing left today", area, Align::Center);
        }
        let content = next.iter().chain(&tasks).map(|_| ROW).sum();
        ui.scrolled(area, content, &mut self.list, |ui, place| {
            let mut rows = Rows::new(place, 0.0);
            for (id, item) in &next {
                draw_timed(ui, rows.row(ROW), (*id, item))?;
            }
            tasks.iter().try_for_each(|(id, item)| {
                let actions = RowActions {
                    toggle: DayAction::Toggle(*id),
                    edit: DayAction::Edit(*id),
                    remove: DayAction::Remove(*id),
                };
                draw_item(ui, rows.row(ROW), item, actions)
            })
        })
    }

    fn removed_title(&self) -> Option<String> {
        let title = self.sources.planner.removed_title();
        title.filter(|_| self.has_removed)
    }

    fn foot_height(&self, width: f32) -> f32 {
        if self.editor.is_open() {
            Editor::height_in(width)
        } else if self.removed_title().is_some() {
            ROW + GAP + FIELD
        } else if self.entry.text().trim().is_empty() {
            FIELD
        } else {
            FREE + GAP + FIELD
        }
    }

    fn add(&mut self) -> Response {
        let Ok(draft) = understand(self.entry.text(), self.now, self.now.date()) else {
            return Response::Ignored;
        };
        self.sources.planner.add(draft);
        self.entry.clear();
        Response::Redraw
    }

    /// The fields of what is being changed, else what was deleted or understood and the field that
    /// adds something.
    fn draw_foot(&mut self, ui: &mut Ui<'_, '_, DayAction>, area: Rect) -> Result<()> {
        if self.editor.is_open() {
            return self.editor.draw(ui, area, self.now, DayAction::Editor);
        }
        if let Some(title) = self.removed_title() {
            let line = Rect::new(area.x, area.y, area.width, ROW);
            draw_deleted(ui, line, &title, DayAction::Restore)?;
        } else if !self.entry.text().trim().is_empty() {
            let line = Rect::new(area.x, area.y, area.width, FREE);
            let words = match understand(self.entry.text(), self.now, self.now.date()) {
                Ok(draft) => describe(&draft),
                Err(error) => error.to_string(),
            };
            ui.note(&words, line, Align::Left)?;
        }
        let slot = Slot {
            area: Rect::new(area.x, area.bottom() - FIELD, area.width, FIELD),
            name: "Add an event, something to do, an alarm or a bill",
            action: DayAction::Entry,
        };
        ui.field(slot, &mut self.entry, HINT)
    }
}

impl View for DayView {
    type Action = DayAction;

    fn name(&self) -> &'static str {
        "Ledge your day"
    }

    fn size(&self) -> PanelSize {
        PanelSize {
            width: WIDTH,
            height: self.height(),
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, DayAction>) -> Result<()> {
        let area = self.size().area().inset(PADDING);
        let mut rows = Rows::new(area, GAP);
        draw_head(ui, rows.row(HEAD), self.now)?;
        if self.has_calendar() && !self.editor.is_open() {
            let agenda = self.sources.planner.agenda();
            let is_marked = |day| agenda.on_day(day).next().is_some();
            draw_week(ui, rows.row(WEEK), self.now.date(), is_marked)?;
        }
        let notices = self.sources.planner.notices();
        // The notices and the fields of a change need the room first.
        if self.has_calendar()
            && notices.is_empty()
            && !self.editor.is_open()
            && let Some(line) = describe_next(&self.sources.planner.agenda(), self.now)
        {
            ui.note(&line, rows.row(FREE), Align::Left)?;
        }
        for notice in notices.iter().rev().take(VISIBLE_NOTICES) {
            draw_notice(ui, rows.row(ROW), notice, DayAction::Dismiss(notice.id))?;
        }
        self.draw_links(ui, &mut rows)?;
        let rest = rows.rest();
        if !self.has_calendar() {
            return self.draw_list(ui, rest);
        }
        let height = self.foot_height(rest.width);
        let foot = Rect::new(rest.x, rest.bottom() - height, rest.width, height);
        let list = Rect::new(rest.x, rest.y, rest.width, foot.y - GAP - rest.y);
        self.draw_list(ui, list)?;
        self.draw_foot(ui, foot)
    }

    fn keys(&self) -> &'static [KeyHint] {
        KEYS
    }

    fn act(&mut self, action: DayAction, gesture: Gesture) -> Response {
        if let DayAction::Editor(part) = action {
            return self.editor.act(part, gesture, self.now);
        }
        if action == DayAction::Entry {
            return if self.entry.apply(gesture) {
                Response::Redraw
            } else {
                Response::Ignored
            };
        }
        if gesture != Gesture::Click {
            return Response::Ignored;
        }
        let planner = &self.sources.planner;
        match action {
            DayAction::Toggle(id) => planner.toggle_task(id, self.now.date()),
            DayAction::Edit(id) => self.editor.open(id),
            DayAction::Editor(_) | DayAction::Entry => return Response::Ignored,
            DayAction::Remove(id) => {
                self.editor.forget(id);
                planner.remove(id);
                self.has_removed = true;
            }
            DayAction::Media(command) => self.sources.music.send(command),
            DayAction::Restore => {
                planner.restore();
                self.has_removed = false;
            }
            DayAction::Dismiss(id) => planner.dismiss(id),
            DayAction::Open(panel) => {
                self.sources.outbox.push(Request::Open(panel));
                return Response::Close;
            }
        }
        Response::Redraw
    }

    fn press_key(&mut self, press: KeyPress) -> Response {
        match press.key {
            Key::Enter if self.editor.is_open() => self.editor.save(self.now),
            Key::Enter => self.add(),
            Key::Escape if self.editor.close() => Response::Redraw,
            _ => Response::Ignored,
        }
    }

    fn type_character(&mut self, character: char) -> Response {
        let field = if self.editor.is_open() {
            DayAction::Editor(EditorAction::Title)
        } else {
            DayAction::Entry
        };
        self.act(field, Gesture::Type(character))
    }

    fn scroll(&mut self, _point: Point, steps: f32) -> Response {
        if self.list.turn(steps) {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    fn refresh(&mut self) -> bool {
        let now = ZonedDateTime::now().datetime();
        let revision = self.sources.planner.revision();
        let is_same_minute = (now.date(), now.hour(), now.minute())
            == (self.now.date(), self.now.hour(), self.now.minute());
        let messages = describe_messages(&self.sources.notifications.notices());
        let has_changed = revision != self.revision || !is_same_minute || messages != self.messages;
        let music_revision = self.sources.music.revision();
        let has_new_song = music_revision != self.music_revision;
        if has_new_song {
            self.playing = self.sources.music.playing();
        }
        self.music_revision = music_revision;
        self.messages = messages;
        self.now = now;
        self.revision = revision;
        has_changed || has_new_song || self.sources.timers.remaining().is_some()
    }
}

fn describe_messages(notices: &[Notice]) -> Option<String> {
    let latest = notices.iter().max_by_key(|notice| notice.time)?;
    Some(match notices.len() {
        1 => format!("Notification: {}", latest.title),
        count => format!("{count} notifications: {}", latest.title),
    })
}

fn draw_timed(
    ui: &mut Ui<'_, '_, DayAction>,
    row: Rect,
    (id, item): (ItemId, &Item),
) -> Result<()> {
    let time = item.schedule.time.unwrap_or_default();
    let place = Rect::new(row.x, row.y, TIME, row.height);
    ui.text(&hour(time), place, TextRole::Strong)?;
    let delete = Rect::new(row.right() - DELETE, row.y, DELETE, row.height);
    ui.region(Slot {
        area: Rect::new(row.x, row.y, delete.x - row.x, row.height),
        name: &format!("Change {}", item.title),
        action: DayAction::Edit(id),
    });
    let title = Rect::new(place.right(), row.y, delete.x - place.right(), row.height);
    ui.text(&item.title, title, TextRole::Label)?;
    draw_delete(ui, delete, &item.title, DayAction::Remove(id))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use ledge_win::notifications::ToastId;

    use super::*;

    fn notice(title: &str, seconds: u64) -> Notice {
        Notice {
            id: ToastId(1),
            app_name: "Chat".to_owned(),
            app: None,
            title: title.to_owned(),
            body: String::new(),
            time: SystemTime::UNIX_EPOCH + Duration::from_secs(seconds),
            code: None,
        }
    }

    #[test]
    fn the_line_of_the_notifications_tells_the_newest() {
        assert_eq!(describe_messages(&[]), None);
        let one = [notice("Lunch?", 9)];
        assert_eq!(
            describe_messages(&one).as_deref(),
            Some("Notification: Lunch?")
        );
        let two = [notice("Lunch?", 9), notice("Hello", 3)];
        assert_eq!(
            describe_messages(&two).as_deref(),
            Some("2 notifications: Lunch?")
        );
    }
}
