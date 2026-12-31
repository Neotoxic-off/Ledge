//! The panel of the two meters: the load, its last minute, and the programs behind it.

use std::{
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};

use ledge_core::identity::AppId;
use ledge_win::{
    Result,
    canvas::{Align, Rect},
    desktop::WindowsTool,
    surface::{Key, KeyPress},
};

use super::{Activity, Findings, LISTED, Part, Program, busiest};
use crate::{
    bar::{Percent, color_of, draw_history},
    features::{AppIcons, IconsVersion, meters::bytes_in_words},
    panel::{PanelSize, Response, View},
    ui::{Gesture, Rows, Slot, TextRole, Ui},
};

pub const WIDTH: f32 = 340.0;
pub const PADDING: f32 = 16.0;
pub const GAP: f32 = 10.0;
pub const HEAD: f32 = 28.0;
pub const CARD: f32 = 72.0;
pub const CARD_INSET: f32 = 14.0;
pub const CARD_RADIUS: f32 = 14.0;
const RING: f32 = 44.0;
const RING_WIDTH: f32 = 5.0;
/// The figure of the card and the words under it.
pub const FIGURE: f32 = 26.0;
pub const WORDS: f32 = 92.0;
pub const NOTE: f32 = 16.0;
const LABEL: f32 = 16.0;
pub const ROW: f32 = 38.0;
const ICON: f32 = 24.0;
const TILE_RADIUS: f32 = 7.0;
/// How strong the ground of a letter is.
const TILE_ALPHA: f32 = 0.2;
pub const SPACE: f32 = 10.0;
const VALUE: f32 = 70.0;
const BUTTON: f32 = 28.0;
const END_WIDTH: f32 = 56.0;
const TASK_MANAGER_SIGN: char = '\u{E9D9}';
const END_SIGN: char = '\u{E711}';
/// A double click on a row must not also answer its question.
const DOUBLE_CLICK: Duration = Duration::from_millis(600);

/// The programs are named by their row as it was last drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityAction {
    Ask(usize),
    End(usize),
    Keep,
    OpenTaskManager,
}

pub struct ActivityView {
    activity: Rc<Activity>,
    icons: Rc<AppIcons>,
    part: Part,
    seen: (u64, IconsVersion),
    shown: Shown,
}

/// The program that may end, and when the user was asked.
pub(super) struct Question {
    pub(super) program: PathBuf,
    pub(super) since: Instant,
}

/// What the panel draws.
#[derive(Default)]
pub(super) struct Shown {
    pub(super) findings: Findings,
    /// The program that the user may end. The rows stand still while it is asked.
    pub(super) asked: Option<Question>,
    pub(super) refused: Option<PathBuf>,
}

impl ActivityView {
    pub fn new(activity: Rc<Activity>, icons: Rc<AppIcons>, part: Part) -> Self {
        activity.watch();
        Self {
            seen: (activity.revision(), icons.version()),
            activity,
            icons,
            part,
            shown: Shown::default(),
        }
    }

    fn end(&mut self, row: usize) {
        let rows = self.shown.rows(self.part);
        let program = rows.get(row).map(|one| one.path.clone());
        let asked = self.shown.asked.take_if(|asked| {
            // Only the program that the question names.
            program.as_ref() == Some(&asked.program) && asked.since.elapsed() >= DOUBLE_CLICK
        });
        if let Some(asked) = asked {
            self.activity.end(asked.program);
        }
    }
}

impl View for ActivityView {
    type Action = ActivityAction;

    fn name(&self) -> &'static str {
        match self.part {
            Part::Processor => "Ledge processor use",
            Part::Memory => "Ledge memory use",
        }
    }

    fn size(&self) -> PanelSize {
        size()
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, ActivityAction>) -> Result<()> {
        let load = match self.part {
            Part::Processor => self.activity.meters.processor_load(),
            Part::Memory => self.activity.meters.memory_load(),
        };
        self.shown
            .draw(ui, (self.part, &load), &|frame, app, area| {
                self.icons.draw(frame, app, area)
            })
    }

    fn act(&mut self, action: ActivityAction, gesture: Gesture) -> Response {
        if gesture != Gesture::Click {
            return Response::Ignored;
        }
        match action {
            ActivityAction::Ask(row) => {
                let rows = self.shown.rows(self.part);
                self.shown.asked = rows.get(row).map(|one| Question {
                    program: one.path.clone(),
                    since: Instant::now(),
                });
            }
            ActivityAction::End(row) => self.end(row),
            ActivityAction::Keep => self.shown.asked = None,
            ActivityAction::OpenTaskManager => {
                self.activity.open_tool(WindowsTool::TaskManager);
                return Response::Close;
            }
        }
        Response::Redraw
    }

    fn press_key(&mut self, press: KeyPress) -> Response {
        if press.key == Key::Escape && self.shown.asked.take().is_some() {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    fn refresh(&mut self) -> bool {
        let latest = (self.activity.revision(), self.icons.version());
        if latest == self.seen {
            return false;
        }
        self.seen = latest;
        self.shown.refused = self.activity.refused();
        if self.shown.asked.is_none() {
            self.shown.findings = self.activity.findings().clone();
        }
        true
    }
}

impl Drop for ActivityView {
    fn drop(&mut self) {
        self.activity.rest();
    }
}

/// Draws the icon of an app in its place.
type IconPainter<'a> = &'a dyn Fn(&Ui<'_, '_, ActivityAction>, &AppId, Rect) -> Result<()>;

/// How busy a part of the PC is.
pub struct Load {
    /// The latest one is the last.
    pub history: Vec<Percent>,
    /// What stands next to the title.
    pub detail: String,
}

pub(super) const fn size() -> PanelSize {
    PanelSize {
        width: WIDTH,
        height: 2.0 * PADDING + HEAD + CARD + LABEL + ROW * LISTED_ROWS + 3.0 * GAP,
    }
}

/// [`LISTED`], as a length.
const LISTED_ROWS: f32 = 6.0;

impl Shown {
    fn rows(&self, part: Part) -> Vec<&Program> {
        let programs = &self.findings.programs;
        // A share needs two readings: before the second one, the order would mean nothing.
        let is_measured = part == Part::Memory || programs.iter().any(|one| one.share > 0);
        if is_measured {
            busiest(programs, part, LISTED)
        } else {
            Vec::new()
        }
    }

    pub(super) fn draw(
        &self,
        ui: &mut Ui<'_, '_, ActivityAction>,
        (part, load): (Part, &Load),
        draw_icon: IconPainter<'_>,
    ) -> Result<()> {
        let mut rows = Rows::new(size().area().inset(PADDING), GAP);
        draw_head(ui, rows.row(HEAD), (part, load))?;
        let card = rows.row(CARD);
        ui.card(card, CARD_RADIUS);
        self.draw_load(ui, card.inset(CARD_INSET), (part, load))?;
        let label = match part {
            Part::Processor => "Works the hardest",
            Part::Memory => "Takes the most memory",
        };
        ui.note(label, rows.row(LABEL), Align::Left)?;
        let mut places = Rows::new(rows.row(ROW * LISTED_ROWS), 0.0);
        for (index, program) in self.rows(part).into_iter().enumerate() {
            let row = Row {
                index,
                program,
                area: places.row(ROW),
            };
            self.draw_row(ui, &row, part, draw_icon)?;
        }
        Ok(())
    }

    /// The load now: as a ring for what fills up, with its last minute for what goes up and down.
    fn draw_load(
        &self,
        ui: &Ui<'_, '_, ActivityAction>,
        area: Rect,
        (part, load): (Part, &Load),
    ) -> Result<()> {
        let latest = load.history.last().copied().unwrap_or(Percent::of(0.0));
        let words = match part {
            Part::Processor => area.x,
            Part::Memory => {
                let ring = Rect::new(area.x, area.y, RING, RING);
                ui.canvas.arc(ring, 1.0, RING_WIDTH, ui.theme.track)?;
                let color = color_of(latest, ui.theme);
                let filled = ui.eased(0, ring, latest.part());
                ui.canvas.arc(ring, filled, RING_WIDTH, color)?;
                ring.right() + CARD_INSET
            }
        };
        let figure = Rect::new(words, area.y, WORDS, FIGURE);
        ui.text(&format!("{}%", latest.get()), figure, TextRole::Title)?;
        let note = Rect::new(words, area.bottom() - NOTE, WORDS, NOTE);
        if part == Part::Memory {
            return ui.note("in use", note, Align::Left);
        }
        ui.note(&self.count(), note, Align::Left)?;
        let left = note.right() + SPACE;
        let graph = Rect::new(left, area.y, area.right() - left, area.height);
        draw_history(ui, &load.history, graph)
    }

    fn count(&self) -> String {
        match self.findings.processes {
            0 => "Reading".to_owned(),
            count => format!("{count} processes"),
        }
    }

    fn draw_row(
        &self,
        ui: &mut Ui<'_, '_, ActivityAction>,
        row: &Row<'_>,
        part: Part,
        draw_icon: IconPainter<'_>,
    ) -> Result<()> {
        let (area, program) = (row.area, row.program);
        let is_asked = |asked: &Question| asked.program == program.path;
        let is_asked = self.asked.as_ref().is_some_and(is_asked);
        let is_open = program.can_end && !is_asked && ui.is_looked_at(area);
        if program.can_end && !is_asked {
            // First, so that its light lies under the words.
            ui.region(Slot {
                area,
                name: &format!("End {}", program.name),
                action: ActivityAction::Ask(row.index),
            });
        }
        let top = area.y + (area.height - ICON) / 2.0;
        let icon = Rect::new(area.x + SPACE / 2.0, top, ICON, ICON);
        row.draw_icon(ui, icon, draw_icon)?;
        let words = icon.right() + SPACE;
        if is_asked {
            return row.draw_question(ui, words);
        }
        let mut right = area.right() - SPACE;
        if is_open {
            let sign = Rect::new(area.right() - BUTTON, area.y, BUTTON, area.height);
            ui.icon(END_SIGN, sign)?;
            right = sign.x - SPACE / 2.0;
        }
        let value = Rect::new(right - VALUE, area.y, VALUE, area.height);
        let name = Rect::new(words, area.y, value.x - words, area.height);
        if self.refused.as_ref() == Some(&program.path) {
            ui.two_lines(&program.name, "Windows did not end it", name)?;
        } else {
            ui.text(&program.name, name, TextRole::Label)?;
        }
        let quiet = TextRole::Label.style(ui.theme.muted, Align::Right);
        ui.canvas.text(&in_words(program, part), value, &quiet)
    }
}

/// One program, in its place.
struct Row<'a> {
    index: usize,
    program: &'a Program,
    area: Rect,
}

impl Row<'_> {
    /// The icon of the program, or its first letter when it has none.
    fn draw_icon(
        &self,
        ui: &Ui<'_, '_, ActivityAction>,
        area: Rect,
        draw_icon: IconPainter<'_>,
    ) -> Result<()> {
        if self.program.has_icon {
            let app = AppId(self.program.path.to_string_lossy().into_owned());
            return draw_icon(ui, &app, area);
        }
        let ground = ui.theme.accent.with_alpha(TILE_ALPHA);
        ui.canvas.fill(area, TILE_RADIUS, ground);
        let letter: String = self
            .program
            .name
            .chars()
            .take(1)
            .flat_map(char::to_uppercase)
            .collect();
        let style = TextRole::Strong.style(ui.theme.accent, Align::Center);
        ui.canvas.text(&letter, area, &style)
    }

    fn draw_question(&self, ui: &mut Ui<'_, '_, ActivityAction>, words: f32) -> Result<()> {
        let keep = self.area.right() - END_WIDTH;
        let end = keep - SPACE / 2.0 - END_WIDTH;
        let place = Rect::new(words, self.area.y, end - SPACE - words, self.area.height);
        let title = format!("End {}?", self.program.name);
        ui.two_lines(&title, "Unsaved work is lost", place)?;
        // First, so that Enter pressed twice ends nothing.
        ui.button(Slot {
            area: self.button(keep),
            name: "Keep",
            action: ActivityAction::Keep,
        })?;
        ui.danger_button(Slot {
            area: self.button(end),
            name: "End",
            action: ActivityAction::End(self.index),
        })
    }

    fn button(&self, left: f32) -> Rect {
        let top = self.area.y + (self.area.height - BUTTON) / 2.0;
        Rect::new(left, top, END_WIDTH, BUTTON)
    }
}

fn draw_head(
    ui: &mut Ui<'_, '_, ActivityAction>,
    area: Rect,
    (part, load): (Part, &Load),
) -> Result<()> {
    let title = match part {
        Part::Processor => "Processor",
        Part::Memory => "Memory",
    };
    ui.text(title, area, TextRole::BodyStrong)?;
    let button = Rect::new(area.right() - HEAD, area.y, HEAD, HEAD);
    let detail = Rect::new(area.x, area.y, button.x - SPACE / 2.0 - area.x, HEAD);
    ui.note(&load.detail, detail, Align::Right)?;
    let slot = Slot {
        area: button,
        name: "Open Task Manager",
        action: ActivityAction::OpenTaskManager,
    };
    ui.icon_button(slot, TASK_MANAGER_SIGN)
}

fn in_words(program: &Program, part: Part) -> String {
    match part {
        Part::Processor => format!("{}.{}%", program.share / 10, program.share % 10),
        Part::Memory => bytes_in_words(program.memory),
    }
}
