//! The Start panel: a grid of apps, and under it the field that filters them.

mod grid;

use std::rc::Rc;

use ledge_win::{
    Result,
    apps::App,
    canvas::{Align, Rect},
    surface::{Key, KeyPress},
};

use super::{Start, catalogue::name_of};
use crate::{
    panel::{KeyHint, PanelSize, Response, View},
    ui::{Gesture, Point, Scroll, Slot, TextField, TextRole, Ui},
};
use grid::{COLUMNS, HEADER, Layout, is_visible, moved};

const PADDING: f32 = 16.0;
const FIELD: f32 = 48.0;
const FIELD_GAP: f32 = 12.0;
const WIDTH: f32 = 740.0;
/// Room for the apps: a few of them, or results that scroll.
const SHORTEST: f32 = 212.0;
const TALLEST: f32 = 424.0;
const ICON: f32 = 48.0;
const ICON_TOP: f32 = 12.0;
const NAME_TOP: f32 = 64.0;
const NAME_HEIGHT: f32 = 20.0;
const NAME_MARGIN: f32 = 6.0;
const UNKNOWN_APP: char = '\u{ECAA}';
const SEARCH_ICON: char = '\u{E721}';
const PLACEHOLDER: &str = "Search apps";
/// Three full screens of results: nobody reads further.
const MAX_RESULTS: usize = 84;

const KEYS: &[KeyHint] = &[
    KeyHint::new("Arrows", "Another app"),
    KeyHint::new("Enter", "Open the app"),
    KeyHint::new("Right click", "Pin or unpin the app"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartAction {
    Query,
    /// The position of the app in what is shown.
    App(usize),
}

pub struct StartView {
    start: Rc<Start>,
    query: TextField,
    /// The pinned apps first, or the results from the best one.
    shown: Vec<App>,
    pinned: usize,
    /// How tall the list is.
    room: f32,
    selected: usize,
    list: Scroll,
    revision: u32,
}

impl StartView {
    pub fn new(start: Rc<Start>) -> Self {
        start.prepare();
        let mut view = Self {
            query: TextField::default(),
            shown: Vec::new(),
            pinned: 0,
            room: SHORTEST,
            selected: 0,
            list: Scroll::default(),
            revision: start.revision(),
            start,
        };
        view.read();
        view
    }

    fn is_home(&self) -> bool {
        self.query.text().trim().is_empty()
    }

    /// Shows the apps that match, or those at hand.
    fn read(&mut self) {
        if self.is_home() {
            let (pinned, others) = self.start.home();
            self.pinned = pinned.len();
            self.shown = pinned;
            self.shown.extend(others);
            // It stays while the user types: the panel does not jump at each letter.
            self.room = self.layout().height().clamp(SHORTEST, TALLEST);
        } else {
            self.pinned = 0;
            self.shown = self.start.search(self.query.text().trim(), MAX_RESULTS);
        }
        self.selected = self.selected.min(self.shown.len().saturating_sub(1));
    }

    fn edit(&mut self, gesture: Gesture) -> Response {
        if let Gesture::Edit(press) = gesture
            && let Some(response) = self.go(press.key)
        {
            return response;
        }
        let before = self.query.text().to_owned();
        if !self.query.apply(gesture) {
            return Response::Ignored;
        }
        if self.query.text() != before {
            self.selected = 0;
            self.list = Scroll::default();
            self.read();
        }
        Response::Redraw
    }

    /// Moves the selection in the grid. `None` for a key that does something else.
    fn go(&mut self, key: Key) -> Option<Response> {
        let last = self.shown.len().checked_sub(1)?;
        self.selected = match key {
            Key::Left => self.selected.saturating_sub(1),
            Key::Right => (self.selected + 1).min(last),
            Key::Up => self.selected.saturating_sub(COLUMNS),
            Key::Down => (self.selected + COLUMNS).min(last),
            _ => return None,
        };
        let cell = self.layout().cell(self.selected);
        self.list.reveal(cell.y, cell.height);
        Some(Response::Redraw)
    }

    fn open(&self, index: usize) -> Response {
        let Some(app) = self.shown.get(index) else {
            return Response::Ignored;
        };
        self.start.launch(app);
        Response::Close
    }

    fn toggle_pin(&mut self, index: usize) -> Response {
        let Some(app) = self.shown.get(index) else {
            return Response::Ignored;
        };
        self.start.toggle_pin(app);
        self.read();
        Response::Redraw
    }

    fn layout(&self) -> Layout {
        Layout {
            pinned: self.pinned,
            count: self.shown.len(),
            has_headers: self.is_home(),
        }
    }

    fn draw_grid(&mut self, ui: &mut Ui<'_, '_, StartAction>, area: Rect) -> Result<()> {
        let (layout, mut list) = (self.layout(), self.list);
        let drawn = ui.scrolled(area, layout.height(), &mut list, |ui, place| {
            for (name, top) in layout.headers() {
                let line = Rect::new(place.x + NAME_MARGIN, place.y + top, place.width, HEADER);
                ui.note(name, line, Align::Left)?;
            }
            for (index, app) in self.shown.iter().enumerate() {
                let cell = moved(layout.cell(index), place);
                let is_selected = !self.is_home() && index == self.selected;
                self.draw_app(
                    ui,
                    (index, app),
                    (cell, is_visible(cell, area)),
                    is_selected,
                )?;
            }
            Ok(())
        });
        self.list = list;
        drawn
    }

    fn draw_app(
        &self,
        ui: &mut Ui<'_, '_, StartAction>,
        (index, app): (usize, &App),
        (cell, is_visible): (Rect, bool),
        is_selected: bool,
    ) -> Result<()> {
        let name = name_of(app);
        let slot = Slot {
            area: cell,
            name: &name,
            action: StartAction::App(index),
        };
        ui.quiet_choice(slot, is_selected);
        if !is_visible {
            return Ok(());
        }
        let left = cell.x + (cell.width - ICON) / 2.0;
        let icon = Rect::new(left, cell.y + ICON_TOP, ICON, ICON);
        match self.start.icon(ui.canvas, app) {
            Some(image) => ui.canvas.image(&image, icon, 1.0),
            None => ui.icon(UNKNOWN_APP, icon)?,
        }
        let label = Rect::new(
            cell.x + NAME_MARGIN,
            cell.y + NAME_TOP,
            2.0f32.mul_add(-NAME_MARGIN, cell.width),
            NAME_HEIGHT,
        );
        ui.note(&name, label, Align::Center)
    }
}

impl View for StartView {
    type Action = StartAction;

    fn name(&self) -> &'static str {
        "Ledge start"
    }

    fn size(&self) -> PanelSize {
        PanelSize {
            width: WIDTH,
            height: 2.0 * PADDING + self.room + FIELD_GAP + FIELD,
        }
    }

    fn keys(&self) -> &'static [KeyHint] {
        KEYS
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, StartAction>) -> Result<()> {
        let area = self.size().area().inset(PADDING);
        let field = Rect::new(area.x, area.bottom() - FIELD, area.width, FIELD);
        // Drawn first: the first control has the keyboard when the panel opens.
        ui.styled_field(
            Slot {
                area: field,
                name: PLACEHOLDER,
                action: StartAction::Query,
            },
            &mut self.query,
            PLACEHOLDER,
            TextRole::Body,
        )?;
        let sign = Rect::new(field.right() - FIELD, field.y, FIELD, FIELD);
        ui.icon(SEARCH_ICON, sign)?;
        let content = Rect::new(area.x, area.y, area.width, field.y - FIELD_GAP - area.y);
        if self.shown.is_empty() {
            let line = Rect::new(content.x, content.y, content.width, HEADER);
            return ui.text("No app has this name.", line, TextRole::Label);
        }
        self.draw_grid(ui, content)
    }

    fn act(&mut self, action: StartAction, gesture: Gesture) -> Response {
        match (action, gesture) {
            (StartAction::Query, _) => self.edit(gesture),
            (StartAction::App(index), Gesture::Click) => self.open(index),
            (StartAction::App(index), Gesture::RightClick) => self.toggle_pin(index),
            (StartAction::App(_), _) => Response::Ignored,
        }
    }

    fn scroll(&mut self, _point: Point, steps: f32) -> Response {
        if self.list.turn(steps) {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    fn press_key(&mut self, press: KeyPress) -> Response {
        match press.key {
            Key::Enter if !self.is_home() => self.open(self.selected),
            key => self.go(key).unwrap_or(Response::Ignored),
        }
    }

    /// Typing always reaches the field, wherever the keyboard is.
    fn type_character(&mut self, character: char) -> Response {
        self.edit(Gesture::Type(character))
    }

    fn refresh(&mut self) -> bool {
        let has_changed = self.revision != self.start.revision();
        if has_changed {
            self.revision = self.start.revision();
            self.read();
        }
        has_changed
    }
}
