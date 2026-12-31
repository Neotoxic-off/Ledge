//! The spaces panel: the list, and the pages that fill a space.

use std::rc::Rc;

use ledge_core::spaces::{Space, Target};
use ledge_win::{Result, canvas::Rect, surface::Key, surface::KeyPress};

use super::{
    Receiving, Spaces,
    apps_page::{AppsPage, draw_apps},
    edit_page::{EditPage, PageAction, draw_edit},
    row::draw_space,
};
use crate::{
    features::placement::{AppIcons, Catalogue, IconsVersion, Opener, Progress},
    panel::{PanelSize, Response, View},
    ui::{Gesture, Point, Rows, Scroll, Slot, TextRole, Ui},
};

pub const WIDTH: f32 = 520.0;
pub const PADDING: f32 = 16.0;
pub const GAP: f32 = 8.0;
pub const TITLE: f32 = 28.0;
pub const BUTTON: f32 = 44.0;
const ROW: f32 = 72.0;
const VISIBLE_ROWS: f32 = 8.0;
const NOTE: f32 = 36.0;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpacesAction {
    Open(usize),
    Edit(usize),
    SaveLayout,
    Page(PageAction),
}

enum Page {
    List,
    Edit(EditPage),
    Apps(AppsPage),
}

/// What the panel shows, compared to know when to draw again.
#[derive(PartialEq)]
pub struct Shown {
    pub spaces: Vec<Space>,
    pub current: Option<usize>,
    pub catalogue: Rc<Catalogue>,
    progress: Option<Progress>,
    icons: IconsVersion,
}

pub struct SpacesView {
    spaces: Rc<Spaces>,
    opener: Rc<Opener>,
    icons: Rc<AppIcons>,
    shown: Shown,
    page: Page,
    scroll: Scroll,
}

impl SpacesView {
    pub fn new(spaces: Rc<Spaces>, opener: Rc<Opener>, icons: Rc<AppIcons>) -> Self {
        spaces.read_catalogue();
        Self {
            shown: Shown::read(&spaces, &opener, &icons),
            spaces,
            opener,
            icons,
            page: Page::List,
            scroll: Scroll::default(),
        }
    }

    fn show(&mut self, page: Page) -> Response {
        self.page = page;
        self.scroll = Scroll::default();
        self.shown = Shown::read(&self.spaces, &self.opener, &self.icons);
        Response::Redraw
    }

    fn edit(&mut self, index: usize) -> Response {
        let Some(space) = self.shown.spaces.get(index) else {
            return Response::Ignored;
        };
        let page = EditPage::new(index, &space.name);
        self.show(Page::Edit(page))
    }

    fn act_on_page(&mut self, action: PageAction, gesture: Gesture) -> Response {
        match &mut self.page {
            Page::List => Response::Ignored,
            Page::Edit(page) => match action {
                PageAction::Back if gesture == Gesture::Click => self.show(Page::List),
                PageAction::PickApp if gesture == Gesture::Click => {
                    let page = AppsPage::new(page.index);
                    self.show(Page::Apps(page))
                }
                _ => {
                    let response = page.act(&self.spaces, action, gesture);
                    if self.spaces.list().len() < self.shown.spaces.len() {
                        return self.show(Page::List);
                    }
                    self.shown = Shown::read(&self.spaces, &self.opener, &self.icons);
                    response
                }
            },
            Page::Apps(page) => {
                let index = page.index;
                match page.act(&self.shown.catalogue, action, gesture) {
                    AppsAnswer::Stay(response) => response,
                    AppsAnswer::Back => self.edit(index),
                    AppsAnswer::Picked(target) => {
                        self.spaces.add(index, target);
                        self.shown = Shown::read(&self.spaces, &self.opener, &self.icons);
                        self.edit(index)
                    }
                }
            }
        }
    }

    fn list_height(&self) -> f32 {
        self.shown.spaces.iter().map(|_| ROW + GAP).sum::<f32>()
    }

    fn draw_list(&mut self, ui: &mut Ui<'_, '_, SpacesAction>, area: Rect) -> Result<()> {
        let mut rows = Rows::new(area, GAP);
        ui.text("Spaces", rows.row(TITLE), TextRole::BodyStrong)?;
        let height = self.list_height();
        let list = rows.row(height.min(VISIBLE_ROWS * (ROW + GAP)));
        let (shown, icons) = (&self.shown, &self.icons);
        ui.scrolled(list, height, &mut self.scroll, |ui, content| {
            let mut places = Rows::new(content, GAP);
            shown
                .spaces
                .iter()
                .enumerate()
                .try_for_each(|(index, space)| {
                    draw_space(ui, places.row(ROW), (index, space), (shown, icons))
                })
        })?;
        if let Some(progress) = &shown.progress {
            ui.paragraph(&progress.sentence(), rows.row(NOTE))?;
        }
        ui.main_button(Slot {
            area: rows.row(BUTTON),
            name: "Save this layout",
            action: SpacesAction::SaveLayout,
        })
    }
}

impl View for SpacesView {
    type Action = SpacesAction;

    fn name(&self) -> &'static str {
        "Ledge spaces"
    }

    fn size(&self) -> PanelSize {
        let height = match &self.page {
            Page::List => {
                let note = self.shown.progress.as_ref().map_or(0.0, |_| NOTE + GAP);
                let list = self.list_height().min(VISIBLE_ROWS * (ROW + GAP));
                2.0 * PADDING + TITLE + GAP + list + GAP + note + BUTTON
            }
            Page::Edit(page) => page.height(),
            Page::Apps(_) => AppsPage::HEIGHT,
        };
        PanelSize {
            width: WIDTH,
            height,
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, SpacesAction>) -> Result<()> {
        let area = self.size().area().inset(PADDING);
        match &mut self.page {
            Page::List => self.draw_list(ui, area),
            Page::Edit(page) => draw_edit(
                ui,
                area,
                (page, &mut self.scroll),
                (&self.shown, &self.icons),
            ),
            Page::Apps(page) => draw_apps(
                ui,
                area,
                (page, &mut self.scroll),
                (&self.shown.catalogue, &self.icons),
            ),
        }
    }

    fn act(&mut self, action: SpacesAction, gesture: Gesture) -> Response {
        match action {
            SpacesAction::Page(action) => self.act_on_page(action, gesture),
            _ if gesture != Gesture::Click => Response::Ignored,
            SpacesAction::Open(index) if self.spaces.open(index) => Response::Close,
            // An empty space asks to be filled.
            SpacesAction::Open(index) | SpacesAction::Edit(index) => self.edit(index),
            SpacesAction::SaveLayout => {
                self.spaces.capture(Receiving::NewSpace);
                Response::Redraw
            }
        }
    }

    fn press_key(&mut self, press: KeyPress) -> Response {
        match (&self.page, press.key) {
            (Page::Edit(_), Key::Escape) => self.show(Page::List),
            (Page::Apps(page), Key::Escape) => {
                let index = page.index;
                self.edit(index)
            }
            _ => Response::Ignored,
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
        let latest = Shown::read(&self.spaces, &self.opener, &self.icons);
        let has_changed = latest != self.shown;
        self.shown = latest;
        has_changed
    }
}

impl Shown {
    fn read(spaces: &Spaces, opener: &Opener, icons: &AppIcons) -> Self {
        Self {
            spaces: spaces.list(),
            current: spaces.current(),
            catalogue: spaces.catalogue(),
            progress: opener.progress(),
            icons: icons.version(),
        }
    }
}

/// What the page of apps asks for.
pub enum AppsAnswer {
    Stay(Response),
    Back,
    Picked(Target),
}
