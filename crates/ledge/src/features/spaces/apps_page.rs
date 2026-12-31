//! The installed apps, to pick one for a space.

use ledge_core::{identity::AppId, spaces::Target};
use ledge_win::{Result, canvas::Rect};

use super::{
    edit_page::{BACK_ICON, Drawn, ICON, PageAction, PageUi, ROW, SIDE, icon_place, slot},
    view::{AppsAnswer, GAP, PADDING, TITLE},
};
use crate::{
    features::placement::{AppIcons, Catalogue},
    panel::Response,
    ui::{Gesture, Rows, TextField, TextRole},
};

const APPS_LIST: f32 = 10.0 * ROW;

pub struct AppsPage {
    /// The position of the space that receives the app.
    pub index: usize,
    search: TextField,
}

impl AppsPage {
    pub const HEIGHT: f32 = 2.0 * PADDING + TITLE + GAP + APPS_LIST;

    pub fn new(index: usize) -> Self {
        Self {
            index,
            search: TextField::default(),
        }
    }

    pub fn act(
        &mut self,
        catalogue: &Catalogue,
        action: PageAction,
        gesture: Gesture,
    ) -> AppsAnswer {
        match action {
            PageAction::Search if self.search.apply(gesture) => AppsAnswer::Stay(Response::Redraw),
            PageAction::Back if gesture == Gesture::Click => AppsAnswer::Back,
            PageAction::App(position) if gesture == Gesture::Click => catalogue
                .apps()
                .get(position)
                .map_or(AppsAnswer::Stay(Response::Ignored), |app| {
                    AppsAnswer::Picked(Target::App {
                        id: AppId(app.id.0.clone()),
                        arguments: Vec::new(),
                    })
                }),
            _ => AppsAnswer::Stay(Response::Ignored),
        }
    }
}

pub fn draw_apps(
    ui: PageUi<'_, '_, '_>,
    area: Rect,
    (page, scroll): Drawn<'_, AppsPage>,
    (catalogue, icons): (&Catalogue, &AppIcons),
) -> Result<()> {
    let mut rows = Rows::new(area, GAP);
    let header = rows.row(TITLE);
    let search = Rect::new(
        header.x + SIDE + GAP,
        header.y,
        header.width - SIDE - GAP,
        header.height,
    );
    // The search comes first: it has the keyboard when the page opens.
    let field = slot(search, "Search an app", PageAction::Search);
    ui.field(field, &mut page.search, "Search an app")?;
    let back = Rect::new(header.x, header.y, SIDE, header.height);
    ui.icon_button(slot(back, "Back", PageAction::Back), BACK_ICON)?;
    let list = rows.row(APPS_LIST);
    let found = matching(catalogue, page.search.text());
    if found.is_empty() {
        let sentence = if catalogue.apps().is_empty() {
            "Reading the installed apps"
        } else {
            "No app has this name"
        };
        return ui.paragraph(sentence, list);
    }
    let height = found.iter().map(|_| ROW).sum();
    ui.scrolled(list, height, scroll, |ui, content| {
        let mut places = Rows::new(content, 0.0);
        for (position, name) in found {
            let row = places.row(ROW);
            if row.bottom() < list.y || row.y > list.bottom() {
                // Out of sight, but the keyboard can still reach it.
                ui.region(slot(row, name, PageAction::App(position)));
            } else {
                let app = AppId(catalogue.apps()[position].id.0.clone());
                draw_app(ui, row, (position, name, &app), icons)?;
            }
        }
        Ok(())
    })
}

fn draw_app(
    ui: PageUi<'_, '_, '_>,
    row: Rect,
    (position, name, app): (usize, &str, &AppId),
    icons: &AppIcons,
) -> Result<()> {
    ui.choice(slot(row, name, PageAction::App(position)), false);
    icons.draw(ui, app, icon_place(row))?;
    let left = row.x + ICON + 3.0 * GAP;
    let text = Rect::new(left, row.y, row.right() - left, row.height);
    ui.text(name, text, TextRole::Label)
}

/// The apps whose name contains the words typed, with their position in the catalogue.
fn matching<'a>(catalogue: &'a Catalogue, typed: &str) -> Vec<(usize, &'a str)> {
    let wanted = typed.trim().to_lowercase();
    let apps = catalogue.apps().iter().map(|app| app.name.as_str());
    apps.enumerate()
        .filter(|(_, name)| name.to_lowercase().contains(&wanted))
        .collect()
}
