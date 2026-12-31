//! The page that fills a space with windows.

use ledge_core::{
    spaces::{SavedWindow, SpaceNotifications, Target},
    text::WebLink,
};
use ledge_win::{Result, canvas::Rect, surface::Key};

use super::{
    Receiving, Spaces,
    row::draw_window_icon,
    view::{BUTTON, GAP, PADDING, Shown, SpacesAction, TITLE},
};
use crate::{
    features::placement::{AppIcons, Catalogue},
    panel::Response,
    ui::{Gesture, Rows, Scroll, Slot, TextField, TextRole, Ui},
};

pub(super) const ROW: f32 = 44.0;
const LIST: f32 = 5.0 * ROW;
pub(super) const SIDE: f32 = 40.0;
pub(super) const ICON: f32 = 20.0;
const DELETE_WIDTH: f32 = 128.0;
const ADD_WIDTH: f32 = 112.0;
const NOTE: f32 = 20.0;
pub(super) const BACK_ICON: char = '\u{E72B}';
const REMOVE_ICON: char = '\u{E711}';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageAction {
    Back,
    Name,
    Delete,
    Notifications,
    RemoveWindow(usize),
    Address,
    AddPage,
    PickApp,
    TakeWindows,
    Search,
    /// The position of the app in the catalogue.
    App(usize),
}

/// Deleting asks for a second click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Deletion {
    Idle,
    Asked,
}

pub struct EditPage {
    /// The position of the space.
    pub index: usize,
    name: TextField,
    address: TextField,
    /// Why the address was refused.
    refusal: Option<String>,
    deletion: Deletion,
}

impl EditPage {
    pub fn new(index: usize, name: &str) -> Self {
        Self {
            index,
            name: TextField::new(name),
            address: TextField::default(),
            refusal: None,
            deletion: Deletion::Idle,
        }
    }

    pub fn height(&self) -> f32 {
        let refusal = self.refusal.as_ref().map_or(0.0, |_| NOTE + GAP);
        2.0 * PADDING + TITLE + LIST + refusal + 3.0 * BUTTON + 4.0 * GAP
    }

    pub fn act(&mut self, spaces: &Spaces, action: PageAction, gesture: Gesture) -> Response {
        match action {
            PageAction::Name if self.name.apply(gesture) => {
                spaces.rename(self.index, self.name.text());
            }
            PageAction::Address => return self.edit_address(spaces, gesture),
            _ if gesture != Gesture::Click => return Response::Ignored,
            PageAction::AddPage => self.add_page(spaces),
            PageAction::Notifications => spaces.toggle_notifications(self.index),
            PageAction::RemoveWindow(window) => spaces.remove_window(self.index, window),
            PageAction::TakeWindows => spaces.capture(Receiving::Space(self.index)),
            PageAction::Delete if self.deletion == Deletion::Asked => spaces.remove(self.index),
            PageAction::Delete => self.deletion = Deletion::Asked,
            _ => return Response::Ignored,
        }
        Response::Redraw
    }

    fn edit_address(&mut self, spaces: &Spaces, gesture: Gesture) -> Response {
        if self.address.apply(gesture) {
            self.refusal = None;
            return Response::Redraw;
        }
        match gesture {
            Gesture::Edit(press) if press.key == Key::Enter => {
                self.add_page(spaces);
                Response::Redraw
            }
            _ => Response::Ignored,
        }
    }

    fn add_page(&mut self, spaces: &Spaces) {
        match WebLink::parse(&address(self.address.text())) {
            Ok(url) => {
                spaces.add(self.index, Target::WebPage { url });
                self.address.clear();
                self.refusal = None;
            }
            Err(error) => self.refusal = Some(format!("This page cannot be added: {error}")),
        }
    }
}

/// People leave out the start of an address.
fn address(typed: &str) -> String {
    let typed = typed.trim();
    if typed.contains("://") {
        typed.to_owned()
    } else {
        format!("https://{typed}")
    }
}

pub(super) type Drawn<'a, Page> = (&'a mut Page, &'a mut Scroll);
pub(super) type PageUi<'a, 'frame, 'painter> = &'a mut Ui<'frame, 'painter, SpacesAction>;

pub fn draw_edit(
    ui: PageUi<'_, '_, '_>,
    area: Rect,
    (page, scroll): Drawn<'_, EditPage>,
    (shown, icons): (&Shown, &AppIcons),
) -> Result<()> {
    let Some(space) = shown.spaces.get(page.index) else {
        return Ok(());
    };
    let mut rows = Rows::new(area, GAP);
    draw_header(ui, rows.row(TITLE), page)?;
    ui.toggle(
        slot(
            rows.row(BUTTON),
            "Hold notifications back",
            PageAction::Notifications,
        ),
        space.notifications == SpaceNotifications::Hold,
    )?;
    let list = rows.row(LIST);
    if space.windows.is_empty() {
        ui.paragraph("Add an app or a page, or take the open windows", list)?;
    }
    let height = space.windows.iter().map(|_| ROW).sum();
    ui.scrolled(list, height, scroll, |ui, content| {
        let mut places = Rows::new(content, 0.0);
        let windows = space.windows.iter().enumerate();
        windows.into_iter().try_for_each(|(index, window)| {
            let name = window_name(window, &shown.catalogue);
            draw_window(ui, places.row(ROW), (index, window, &name), icons)
        })
    })?;
    draw_address(ui, rows.row(BUTTON), page)?;
    if let Some(refusal) = &page.refusal {
        ui.canvas.alert(refusal);
        ui.text(refusal, rows.row(NOTE), TextRole::Caption)?;
    }
    let (left, right) = halves(rows.row(BUTTON));
    ui.button(slot(left, "Use the open windows", PageAction::TakeWindows))?;
    ui.main_button(slot(right, "Add an app", PageAction::PickApp))
}

fn draw_header(ui: PageUi<'_, '_, '_>, row: Rect, page: &mut EditPage) -> Result<()> {
    let back = Rect::new(row.x, row.y, SIDE, row.height);
    ui.icon_button(slot(back, "Back", PageAction::Back), BACK_ICON)?;
    let delete = Rect::new(row.right() - DELETE_WIDTH, row.y, DELETE_WIDTH, row.height);
    let name = Rect::new(
        back.right() + GAP,
        row.y,
        delete.x - back.right() - 2.0 * GAP,
        row.height,
    );
    let name = slot(name, "Name of the space", PageAction::Name);
    ui.field(name, &mut page.name, "Name")?;
    match page.deletion {
        Deletion::Idle => ui.button(slot(delete, "Delete", PageAction::Delete)),
        Deletion::Asked => ui.danger_button(slot(delete, "Delete it?", PageAction::Delete)),
    }
}

fn draw_address(ui: PageUi<'_, '_, '_>, row: Rect, page: &mut EditPage) -> Result<()> {
    let button = Rect::new(row.right() - ADD_WIDTH, row.y, ADD_WIDTH, row.height);
    let field = Rect::new(row.x, row.y, row.width - ADD_WIDTH - GAP, row.height);
    let field = slot(field, "Web address", PageAction::Address);
    ui.field(field, &mut page.address, "Web address")?;
    ui.button(slot(button, "Add page", PageAction::AddPage))
}

fn draw_window(
    ui: PageUi<'_, '_, '_>,
    row: Rect,
    (index, window, name): (usize, &SavedWindow, &str),
    icons: &AppIcons,
) -> Result<()> {
    let remove = Rect::new(row.right() - SIDE, row.y + 2.0, SIDE, SIDE);
    draw_window_icon(ui, icon_place(row), window, icons)?;
    let text = Rect::new(
        row.x + ICON + 3.0 * GAP,
        row.y,
        remove.x - row.x - ICON - 4.0 * GAP,
        row.height,
    );
    ui.text(name, text, TextRole::Label)?;
    let name = format!("Remove {name}");
    ui.icon_button(
        slot(remove, &name, PageAction::RemoveWindow(index)),
        REMOVE_ICON,
    )
}

fn window_name(window: &SavedWindow, catalogue: &Catalogue) -> String {
    match &window.target {
        Target::App { id, .. } => catalogue.name(id),
        Target::WebPage { url } => url.host().to_owned(),
    }
}

pub(super) const fn slot(area: Rect, name: &str, action: PageAction) -> Slot<'_, SpacesAction> {
    Slot {
        area,
        name,
        action: SpacesAction::Page(action),
    }
}

pub(super) fn icon_place(row: Rect) -> Rect {
    Rect::new(row.x + GAP, row.y + (row.height - ICON) / 2.0, ICON, ICON)
}

fn halves(row: Rect) -> (Rect, Rect) {
    let width = (row.width - GAP) / 2.0;
    (
        Rect::new(row.x, row.y, width, row.height),
        Rect::new(row.x + width + GAP, row.y, width, row.height),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_may_leave_out_its_start() {
        let cases = [
            ("example.org/a", "https://example.org/a"),
            (" http://example.org ", "http://example.org"),
        ];
        for (typed, expected) in cases {
            assert_eq!(address(typed), expected);
        }
    }
}
