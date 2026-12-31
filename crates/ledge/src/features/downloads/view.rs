//! The downloads panel: the list, and where it comes from.

use std::rc::Rc;

use ledge_core::downloads::DownloadId;
use ledge_net::Order;
use ledge_win::{
    Result,
    native_host::Browser,
    surface::{Key, KeyPress},
};

use super::{
    Downloads,
    orders::Question,
    row::{ROW, draw_row},
    settings::TorrentProgram,
    sources_page::SourcesPage,
};
use crate::{
    panel::{PanelSize, Response, View},
    ui::{Gesture, Point, Rows, Scroll, TextRole, Ui},
};

pub const WIDTH: f32 = 420.0;
pub const PADDING: f32 = 16.0;
pub const GAP: f32 = 8.0;
const TITLE: f32 = 28.0;
const VISIBLE_ROWS: usize = 7;
const BUTTON: f32 = 40.0;
const EMPTY: f32 = 60.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadAction {
    /// For the download at this place of the list as it was last drawn, like the next one.
    Order(usize, Order),
    AskCancel(usize),
    /// Closes the question of a cancellation.
    Keep,
    OpenFolder,
    ClearFinished,
    ShowSources,
    ShowList,
    ToggleBrowser(Browser),
    ToggleSteam,
    /// `None` to follow no torrent program.
    Choose(Option<TorrentProgram>),
    EditPort,
    EditUser,
    EditPassword,
    SaveTorrents,
}

pub struct DownloadsView {
    downloads: Rc<Downloads>,
    /// The page of the sources, while it is open.
    sources: Option<SourcesPage>,
    seen: u64,
    /// The downloads last drawn, in order: the list may change before a click.
    drawn: Vec<DownloadId>,
    question: Question,
    scroll: Scroll,
}

impl DownloadsView {
    pub fn new(downloads: Rc<Downloads>) -> Self {
        Self {
            seen: downloads.revision.get(),
            downloads,
            sources: None,
            drawn: Vec::new(),
            question: Question::default(),
            scroll: Scroll::default(),
        }
    }

    fn draw_list(&mut self, ui: &mut Ui<'_, '_, DownloadAction>) -> Result<()> {
        let mut rows = Rows::new(self.size().area().inset(PADDING), GAP);
        ui.text("Downloads", rows.row(TITLE), TextRole::BodyStrong)?;
        let state = self.downloads.state.borrow();
        let ids = state.rows.iter().map(|row| row.download.id.clone());
        self.drawn = ids.collect();
        if state.rows.is_empty() {
            let help = "Nothing downloads. Choose the browsers and programs to follow in Sources.";
            ui.paragraph(help, rows.row(EMPTY))?;
        } else {
            let list = rows.row(list_height(state.rows.len().min(VISIBLE_ROWS)));
            let height = list_height(state.rows.len());
            ui.scrolled(list, height, &mut self.scroll, |ui, content| {
                let mut places = Rows::new(content, 0.0);
                state.rows.iter().enumerate().try_for_each(|(index, row)| {
                    let is_asked = self.question.is_about(&row.download.id);
                    draw_row(ui, places.row(ROW), (index, row), is_asked)
                })
            })?;
        }
        let buttons = [
            ("Open folder", DownloadAction::OpenFolder),
            ("Clear finished", DownloadAction::ClearFinished),
            ("Sources", DownloadAction::ShowSources),
        ];
        ui.buttons(rows.row(BUTTON), &buttons)
    }

    fn order(&mut self, index: usize, order: Order) {
        if let Some(id) = self.drawn.get(index)
            && self.question.allows(id, order)
        {
            self.downloads.order(id, order);
        }
    }

    fn save_torrents(&mut self) {
        if let Some(page) = &mut self.sources
            && page.save(&self.downloads)
        {
            self.sources = None;
        }
    }
}

impl View for DownloadsView {
    type Action = DownloadAction;

    fn name(&self) -> &'static str {
        "Ledge downloads"
    }

    fn size(&self) -> PanelSize {
        let content = match &self.sources {
            Some(page) => page.height(),
            None => match self.downloads.state.borrow().rows.len() {
                0 => TITLE + EMPTY + BUTTON + 2.0 * GAP,
                count => TITLE + list_height(count.min(VISIBLE_ROWS)) + BUTTON + 2.0 * GAP,
            },
        };
        PanelSize {
            width: WIDTH,
            height: 2.0 * PADDING + content,
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, DownloadAction>) -> Result<()> {
        let area = self.size().area().inset(PADDING);
        match &mut self.sources {
            Some(page) => page.draw(ui, area, &self.downloads),
            None => self.draw_list(ui),
        }
    }

    fn act(&mut self, action: DownloadAction, gesture: Gesture) -> Response {
        if gesture != Gesture::Click {
            let edited = self.sources.as_mut();
            return if edited.is_some_and(|page| page.edit(action, gesture)) {
                Response::Redraw
            } else {
                Response::Ignored
            };
        }
        match action {
            DownloadAction::Order(index, order) => self.order(index, order),
            DownloadAction::AskCancel(index) => {
                if let Some(id) = self.drawn.get(index) {
                    self.question.ask(id.clone());
                }
            }
            DownloadAction::Keep => {
                self.question.close();
            }
            DownloadAction::OpenFolder => {
                self.downloads.open_folder();
                return Response::Close;
            }
            DownloadAction::ClearFinished => self.downloads.clear_finished(),
            DownloadAction::ShowSources => self.sources = Some(SourcesPage::new(&self.downloads)),
            DownloadAction::ShowList => self.sources = None,
            DownloadAction::SaveTorrents => self.save_torrents(),
            choice => {
                if let Some(page) = &mut self.sources {
                    page.choose(choice, &self.downloads);
                }
            }
        }
        Response::Redraw
    }

    fn press_key(&mut self, press: KeyPress) -> Response {
        match press.key {
            Key::Escape if self.sources.is_some() => self.sources = None,
            Key::Escape if self.question.close() => {}
            Key::Enter => self.save_torrents(),
            _ => return Response::Ignored,
        }
        Response::Redraw
    }

    fn scroll(&mut self, _point: Point, steps: f32) -> Response {
        if self.sources.is_none() && self.scroll.turn(steps) {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    fn refresh(&mut self) -> bool {
        let latest = self.downloads.revision.get();
        std::mem::replace(&mut self.seen, latest) != latest
    }
}

fn list_height(count: usize) -> f32 {
    std::iter::repeat_n(ROW, count).sum()
}
