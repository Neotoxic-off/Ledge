//! The panel that asks which windows of the last session to open.

use std::rc::Rc;

use ledge_win::{
    Result,
    canvas::{Align, Rect},
};

use super::{Offer, Offered, Session};
use crate::{
    features::placement::{AppIcons, IconsVersion, app_of},
    hour::hour,
    panel::{PanelSize, Response, View},
    ui::{Gesture, Point, Rows, Scroll, Slot, TextRole, Ui},
};

const WIDTH: f32 = 480.0;
const PADDING: f32 = 16.0;
const TITLE: f32 = 28.0;
const CAPTION: f32 = 20.0;
const GAP: f32 = 8.0;
const ROW: f32 = 44.0;
const VISIBLE_ROWS: f32 = 9.0;
const BUTTON: f32 = 44.0;
const DISMISS_WIDTH: f32 = 128.0;
const ICON: f32 = 20.0;
const NAME_WIDTH: f32 = 128.0;
const SCREEN_WIDTH: f32 = 88.0;
const CHECKED: char = '\u{E73A}';
const UNCHECKED: char = '\u{E739}';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionAction {
    /// The position of a window.
    Choose(usize),
    Restore,
    Dismiss,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Choice {
    Open,
    Leave,
}

pub struct SessionView {
    session: Rc<Session>,
    icons: Rc<AppIcons>,
    offer: Rc<Offer>,
    /// One for each window of the offer.
    choices: Vec<Choice>,
    scroll: Scroll,
    icons_version: IconsVersion,
}

impl SessionView {
    /// `None` once the user has answered.
    pub fn new(session: Rc<Session>, icons: Rc<AppIcons>) -> Option<Self> {
        let offer = session.offer()?;
        let choose = |window: &Offered| {
            if window.can_open() {
                Choice::Open
            } else {
                Choice::Leave
            }
        };
        Some(Self {
            choices: offer.windows.iter().map(choose).collect(),
            icons_version: icons.version(),
            session,
            icons,
            offer,
            scroll: Scroll::default(),
        })
    }

    fn chosen(&self) -> impl Iterator<Item = &Offered> {
        let windows = self.offer.windows.iter().zip(&self.choices);
        windows
            .filter(|(_, choice)| **choice == Choice::Open)
            .map(|(window, _)| window)
    }

    fn list_height(&self) -> f32 {
        self.choices.iter().map(|_| ROW).sum()
    }

    fn visible_height(&self) -> f32 {
        self.list_height().min(VISIBLE_ROWS * ROW)
    }

    fn draw_buttons(&self, ui: &mut Ui<'_, '_, SessionAction>, row: Rect) -> Result<()> {
        let left = Rect::new(row.x, row.y, DISMISS_WIDTH, row.height);
        ui.button(Slot {
            area: left,
            name: "Not now",
            action: SessionAction::Dismiss,
        })?;
        let right = Rect::new(
            left.right() + GAP,
            row.y,
            row.width - DISMISS_WIDTH - GAP,
            row.height,
        );
        let name = match self.chosen().count() {
            0 => return ui.note("Choose a window to restore", right, Align::Center),
            1 => "Restore 1 window".to_owned(),
            count => format!("Restore {count} windows"),
        };
        ui.main_button(Slot {
            area: right,
            name: &name,
            action: SessionAction::Restore,
        })
    }
}

impl View for SessionView {
    type Action = SessionAction;

    fn name(&self) -> &'static str {
        "Ledge last session"
    }

    fn size(&self) -> PanelSize {
        PanelSize {
            width: WIDTH,
            height: 2.0 * PADDING + TITLE + CAPTION + self.visible_height() + BUTTON + 3.0 * GAP,
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, SessionAction>) -> Result<()> {
        let mut rows = Rows::new(self.size().area().inset(PADDING), GAP);
        ui.text("Last session", rows.row(TITLE), TextRole::BodyStrong)?;
        let date = self.offer.saved_at;
        let date = format!("{}, {}", date.strftime("%A %-d %B"), hour(date.time()));
        ui.note(&date, rows.row(CAPTION), Align::Left)?;
        let list = rows.row(self.visible_height());
        let height = self.list_height();
        let (offer, choices, icons) = (&self.offer, &self.choices, &self.icons);
        ui.scrolled(list, height, &mut self.scroll, |ui, content| {
            let mut places = Rows::new(content, 0.0);
            let windows = offer.windows.iter().zip(choices).enumerate();
            windows
                .into_iter()
                .try_for_each(|(index, (window, choice))| {
                    draw_window(ui, places.row(ROW), (index, window, *choice), icons)
                })
        })?;
        self.draw_buttons(ui, rows.row(BUTTON))
    }

    fn act(&mut self, action: SessionAction, gesture: Gesture) -> Response {
        if gesture != Gesture::Click {
            return Response::Ignored;
        }
        match action {
            SessionAction::Choose(index) => {
                let Some(choice) = self.choices.get_mut(index) else {
                    return Response::Ignored;
                };
                *choice = match choice {
                    Choice::Open => Choice::Leave,
                    Choice::Leave => Choice::Open,
                };
                Response::Redraw
            }
            SessionAction::Restore => {
                self.session.restore(self.chosen());
                Response::Close
            }
            SessionAction::Dismiss => {
                self.session.dismiss();
                Response::Close
            }
        }
    }

    fn scroll(&mut self, _point: Point, steps: f32) -> Response {
        if self.scroll.turn(steps) {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    fn refresh(&mut self) -> bool {
        let version = self.icons.version();
        let has_changed = version != self.icons_version;
        self.icons_version = version;
        has_changed
    }
}

fn draw_window(
    ui: &mut Ui<'_, '_, SessionAction>,
    row: Rect,
    (index, offered, choice): (usize, &Offered, Choice),
    icons: &AppIcons,
) -> Result<()> {
    let is_open = choice == Choice::Open;
    let mut left = row.x + GAP;
    let mut column = |width: f32| {
        let place = Rect::new(left, row.y, width, row.height);
        left += width + GAP;
        place
    };
    let (check, icon, name) = (column(ICON), column(ICON), column(NAME_WIDTH));
    let title = column(WIDTH - 2.0 * PADDING - 2.0 * ICON - NAME_WIDTH - SCREEN_WIDTH - 6.0 * GAP);
    if offered.can_open() {
        ui.record_choice(
            Slot {
                area: row,
                name: &format!("{}, {}", offered.name, offered.window.title),
                action: SessionAction::Choose(index),
            },
            is_open,
        );
        ui.icon(if is_open { CHECKED } else { UNCHECKED }, check)?;
    }
    if let Some(app) = app_of(&offered.window.target) {
        icons.draw(ui, app, centred(icon))?;
    }
    ui.text(&offered.name, name, TextRole::Strong)?;
    if !offered.can_open() {
        return ui.note("No longer installed", title, Align::Left);
    }
    ui.note(&offered.window.title, title, Align::Left)?;
    ui.note(&offered.screen, column(SCREEN_WIDTH), Align::Right)
}

fn centred(column: Rect) -> Rect {
    let top = column.y + (column.height - ICON) / 2.0;
    Rect::new(column.x, top, ICON, ICON)
}
