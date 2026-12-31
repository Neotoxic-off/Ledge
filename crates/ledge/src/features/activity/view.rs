//! The panel of the two meters: the load, its last minute, and the programs behind it.

use std::{path::PathBuf, rc::Rc};

use ledge_core::identity::AppId;
use ledge_win::{
    Result,
    canvas::{Align, Rect},
    surface::{Key, KeyPress},
};

use super::{Activity, Findings, LISTED, Part, Program, busiest};
use crate::{
    bar::{Percent, draw_history},
    features::{AppIcons, IconsVersion, meters::bytes_in_words},
    panel::{PanelSize, Response, View},
    ui::{Gesture, Rows, Slot, TextRole, Ui},
};

const WIDTH: f32 = 380.0;
const PADDING: f32 = 20.0;
const GAP: f32 = 10.0;
const HEAD: f32 = 40.0;
const GRAPH: f32 = 84.0;
const GRAPH_INSET: f32 = 10.0;
const CARD_RADIUS: f32 = 14.0;
const DETAIL: f32 = 18.0;
const ROW: f32 = 44.0;
const ROW_INSET: f32 = 2.0;
const ICON: f32 = 26.0;
const SPACE: f32 = 10.0;
const VALUE: f32 = 70.0;
const BUTTON: f32 = 32.0;
const END_WIDTH: f32 = 60.0;
const FOOT: f32 = 40.0;
/// How strong the ground of a row is, whose length tells its part of the busiest one.
const LENGTH_ALPHA: f32 = 0.16;
const END_SIGN: char = '\u{E711}';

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

/// What the panel draws.
#[derive(Default)]
pub(super) struct Shown {
    pub(super) findings: Findings,
    /// The program that the user may end. The rows stand still while it is asked.
    pub(super) asked: Option<PathBuf>,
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
        // Only the program that the question names.
        if program == self.shown.asked
            && let Some(asked) = self.shown.asked.take()
        {
            self.activity.end(asked);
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
                self.shown.asked = rows.get(row).map(|one| one.path.clone());
            }
            ActivityAction::End(row) => self.end(row),
            ActivityAction::Keep => self.shown.asked = None,
            ActivityAction::OpenTaskManager => {
                self.activity.open_task_manager();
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
    /// What stands under the graph, before the count of the processes.
    pub detail: Option<String>,
}

pub(super) const fn size() -> PanelSize {
    let list = ROW * LISTED_ROWS;
    PanelSize {
        width: WIDTH,
        height: 2.0 * PADDING + HEAD + GRAPH + DETAIL + list + FOOT + 4.0 * GAP,
    }
}

/// [`LISTED`], as a length.
const LISTED_ROWS: f32 = 6.0;

impl Shown {
    fn rows(&self, part: Part) -> Vec<&Program> {
        busiest(&self.findings.programs, part, LISTED)
    }

    pub(super) fn draw(
        &self,
        ui: &mut Ui<'_, '_, ActivityAction>,
        (part, load): (Part, &Load),
        draw_icon: IconPainter<'_>,
    ) -> Result<()> {
        let mut rows = Rows::new(size().area().inset(PADDING), GAP);
        draw_head(ui, rows.row(HEAD), (part, load))?;
        let graph = rows.row(GRAPH);
        ui.card(graph, CARD_RADIUS);
        draw_history(ui, &load.history, graph.inset(GRAPH_INSET))?;
        ui.note(&self.detail(load), rows.row(DETAIL), Align::Left)?;
        let list = rows.row(ROW * LISTED_ROWS);
        let programs = self.rows(part);
        let most = programs.first().map_or(0, |first| first.load(part));
        let mut places = Rows::new(list, 0.0);
        for (index, program) in programs.into_iter().enumerate() {
            let length = Percent::of_total(program.load(part), most).part();
            let row = Row {
                index,
                program,
                area: places.row(ROW),
            };
            self.draw_row(ui, &row, (part, length), draw_icon)?;
        }
        ui.button(Slot {
            area: rows.row(FOOT),
            name: "Open Task Manager",
            action: ActivityAction::OpenTaskManager,
        })
    }

    fn detail(&self, load: &Load) -> String {
        let count = match self.findings.processes {
            0 => "Reading the programs".to_owned(),
            count => format!("{count} processes"),
        };
        match &load.detail {
            Some(detail) => format!("{detail}, {count}"),
            None => count,
        }
    }

    fn draw_row(
        &self,
        ui: &mut Ui<'_, '_, ActivityAction>,
        row: &Row<'_>,
        (part, length): (Part, f32),
        draw_icon: IconPainter<'_>,
    ) -> Result<()> {
        let (area, program) = (row.area, row.program);
        let icon = Rect::new(
            area.x + SPACE,
            area.y + (area.height - ICON) / 2.0,
            ICON,
            ICON,
        );
        let words = icon.right() + SPACE;
        let last = area.right() - ROW_INSET - BUTTON;
        let is_asked = self.asked.as_ref() == Some(&program.path);
        let ground = Rect::new(
            area.x,
            area.y + ROW_INSET,
            last - SPACE - area.x,
            area.height - 2.0 * ROW_INSET,
        );
        if !is_asked {
            draw_length(ui, ground, (row.index, length));
        }
        let app = AppId(program.path.to_string_lossy().into_owned());
        draw_icon(ui, &app, icon)?;
        if is_asked {
            return row.draw_question(ui, words);
        }
        let value = Rect::new(last - 2.0 * SPACE - VALUE, area.y, VALUE, area.height);
        let name = Rect::new(words, area.y, value.x - words, area.height);
        let is_refused = self.refused.as_ref() == Some(&program.path);
        if is_refused {
            ui.two_lines(&program.name, "Windows did not end it", name)?;
        } else {
            ui.text(&program.name, name, TextRole::Label)?;
        }
        let strong = TextRole::Strong.style(ui.theme.text, Align::Right);
        ui.canvas.text(&in_words(program, part), value, &strong)?;
        if program.can_end {
            row.draw_end(ui, last)?;
        }
        Ok(())
    }
}

/// One program, in its place.
struct Row<'a> {
    index: usize,
    program: &'a Program,
    area: Rect,
}

impl Row<'_> {
    fn draw_end(&self, ui: &mut Ui<'_, '_, ActivityAction>, left: f32) -> Result<()> {
        let slot = Slot {
            area: self.button(left, BUTTON),
            name: &format!("End {}", self.program.name),
            action: ActivityAction::Ask(self.index),
        };
        ui.icon_button(slot, END_SIGN)
    }

    /// The button that changes nothing is where the first click was, so a double click ends nothing.
    fn draw_question(&self, ui: &mut Ui<'_, '_, ActivityAction>, words: f32) -> Result<()> {
        let keep = self.area.right() - END_WIDTH;
        let end = keep - SPACE - END_WIDTH;
        let place = Rect::new(words, self.area.y, end - SPACE - words, self.area.height);
        let title = format!("End {}?", self.program.name);
        ui.two_lines(&title, "Unsaved work is lost", place)?;
        // First, so that Enter pressed twice ends nothing either.
        ui.button(Slot {
            area: self.button(keep, END_WIDTH),
            name: "Keep",
            action: ActivityAction::Keep,
        })?;
        ui.danger_button(Slot {
            area: self.button(end, END_WIDTH),
            name: "End",
            action: ActivityAction::End(self.index),
        })
    }

    fn button(&self, left: f32, width: f32) -> Rect {
        let top = self.area.y + (self.area.height - BUTTON) / 2.0;
        Rect::new(left, top, width, BUTTON)
    }
}

fn draw_head(
    ui: &Ui<'_, '_, ActivityAction>,
    area: Rect,
    (part, load): (Part, &Load),
) -> Result<()> {
    let title = match part {
        Part::Processor => "Processor",
        Part::Memory => "Memory",
    };
    ui.text(title, area, TextRole::Title)?;
    let latest = load.history.last().copied().unwrap_or(Percent::of(0.0));
    let value = format!("{}%", latest.get());
    let figure = TextRole::Figure.style(ui.theme.text, Align::Right);
    ui.canvas.text(&value, area, &figure)
}

/// The ground of a row, as long as what its program takes.
fn draw_length(ui: &Ui<'_, '_, ActivityAction>, area: Rect, (index, length): (usize, f32)) {
    let radius = ui.theme.control_radius.min(area.height / 2.0);
    let length = ui.eased(index, area, length);
    let ground = Rect::new(
        area.x,
        area.y,
        (area.width * length).max(area.height),
        area.height,
    );
    let color = ui.theme.accent.with_alpha(LENGTH_ALPHA);
    ui.canvas.fill(ground, radius, color);
}

fn in_words(program: &Program, part: Part) -> String {
    match part {
        Part::Processor => format!("{}.{}%", program.share / 10, program.share % 10),
        Part::Memory => bytes_in_words(program.memory),
    }
}
