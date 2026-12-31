//! The updates panel: what is new, and the button that installs it.

use std::rc::Rc;

use ledge_net::updates::Release;
use ledge_win::{
    Result,
    canvas::{Align, Rect},
    surface::{Key, KeyPress},
};

use super::{Trouble, UpdateState, Updates, worker::Request};
use crate::{
    bar::Percent,
    panel::{PanelSize, Response, View},
    ui::{Document, Gesture, Point, Rows, Scroll, Slot, TextField, TextRole, Ui},
};

const WIDTH: f32 = 420.0;
const PADDING: f32 = 16.0;
const GAP: f32 = 8.0;
const TITLE: f32 = 28.0;
const LINE: f32 = 20.0;
const TEXT: f32 = 60.0;
const NOTES: f32 = 260.0;
const BUTTON: f32 = 40.0;
const PROGRESS: f32 = 6.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateAction {
    Check,
    Download,
    Cancel,
    Install,
    EditToken,
    SaveToken,
}

pub struct UpdatesView {
    updates: Rc<Updates>,
    state: UpdateState,
    notes: Option<Document>,
    token: TextField,
    scroll: Scroll,
    seen: u64,
}

impl UpdatesView {
    pub fn new(updates: Rc<Updates>) -> Self {
        let mut view = Self {
            seen: updates.revision.get(),
            state: updates.state(),
            updates,
            notes: None,
            token: TextField::masked(),
            scroll: Scroll::default(),
        };
        view.update();
        view
    }

    fn update(&mut self) {
        self.state = self.updates.state();
        self.notes = match &self.state {
            UpdateState::Available(release) | UpdateState::Ready(release) => {
                Some(Document::new(release.notes.as_str()))
            }
            _ => None,
        };
    }

    fn draw_release(
        &mut self,
        ui: &mut Ui<'_, '_, UpdateAction>,
        rows: &mut Rows,
        release: &Release,
    ) -> Result<()> {
        let title = format!("Version {}: {}", release.version, release.title);
        ui.text(&title, rows.row(LINE), TextRole::Strong)?;
        let area = rows.row(NOTES);
        if let Some(notes) = &mut self.notes {
            let height = notes.fit(ui.canvas, area.width - GAP)?;
            ui.scrolled(area, height, &mut self.scroll, |ui, content| {
                notes.draw(ui, content, area)
            })?;
        }
        let (name, action) = match self.state {
            UpdateState::Ready(_) => ("Install and restart Ledge", UpdateAction::Install),
            _ => ("Download", UpdateAction::Download),
        };
        ui.main_button(Slot {
            area: rows.row(BUTTON),
            name,
            action,
        })
    }

    fn draw_trouble(
        &mut self,
        ui: &mut Ui<'_, '_, UpdateAction>,
        rows: &mut Rows,
        trouble: Trouble,
    ) -> Result<()> {
        ui.canvas.alert(trouble.sentence());
        ui.paragraph(trouble.sentence(), rows.row(TEXT))?;
        if trouble != Trouble::AccessNeeded {
            return ui.buttons(rows.row(BUTTON), &[("Check again", UpdateAction::Check)]);
        }
        let field = Slot {
            area: rows.row(BUTTON),
            name: "GitHub token",
            action: UpdateAction::EditToken,
        };
        ui.field(field, &mut self.token, "GitHub token, kept by Windows")?;
        ui.main_button(Slot {
            area: rows.row(BUTTON),
            name: "Save the token",
            action: UpdateAction::SaveToken,
        })
    }

    fn save_token(&mut self) {
        let token = self.token.text().trim();
        if token.is_empty() {
            return;
        }
        if let Err(error) = self.updates.set_token(token) {
            eprintln!("ledge: cannot keep the token: {error}");
        }
        self.token.clear();
    }

    fn needs_token(&self) -> bool {
        matches!(self.state, UpdateState::Failed(Trouble::AccessNeeded))
    }
}

impl View for UpdatesView {
    type Action = UpdateAction;

    fn name(&self) -> &'static str {
        "Ledge updates"
    }

    fn size(&self) -> PanelSize {
        let content = match self.state {
            UpdateState::Available(_) | UpdateState::Ready(_) => LINE + NOTES + BUTTON + 3.0 * GAP,
            UpdateState::Failed(Trouble::AccessNeeded) => TEXT + 2.0 * BUTTON + 3.0 * GAP,
            _ => TEXT + BUTTON + 2.0 * GAP,
        };
        PanelSize {
            width: WIDTH,
            height: 2.0 * PADDING + TITLE + LINE + GAP + content,
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, UpdateAction>) -> Result<()> {
        let mut rows = Rows::new(self.size().area().inset(PADDING), GAP);
        ui.text("Updates", rows.row(TITLE), TextRole::BodyStrong)?;
        let running = concat!("You use version ", env!("CARGO_PKG_VERSION"));
        ui.note(running, rows.row(LINE), Align::Left)?;
        let check = [("Check now", UpdateAction::Check)];
        match self.state.clone() {
            UpdateState::Available(release) | UpdateState::Ready(release) => {
                self.draw_release(ui, &mut rows, &release)
            }
            UpdateState::Failed(trouble) => self.draw_trouble(ui, &mut rows, trouble),
            UpdateState::Downloading(progress) => {
                draw_download(ui, rows.row(TEXT), progress)?;
                ui.buttons(rows.row(BUTTON), &[("Cancel", UpdateAction::Cancel)])
            }
            UpdateState::Checking => ui.paragraph("Asking GitHub.", rows.row(TEXT)),
            UpdateState::Unknown => {
                ui.paragraph("Ledge has not checked yet.", rows.row(TEXT))?;
                ui.buttons(rows.row(BUTTON), &check)
            }
            UpdateState::UpToDate => {
                ui.paragraph("This is the latest version.", rows.row(TEXT))?;
                ui.buttons(rows.row(BUTTON), &check)
            }
        }
    }

    fn act(&mut self, action: UpdateAction, gesture: Gesture) -> Response {
        match (action, gesture) {
            (UpdateAction::EditToken, gesture) => {
                return if self.token.apply(gesture) {
                    Response::Redraw
                } else {
                    Response::Ignored
                };
            }
            (UpdateAction::Check, Gesture::Click) => self.updates.worker.request(Request::Check),
            (UpdateAction::Download, Gesture::Click) => {
                self.updates.worker.request(Request::Download);
            }
            (UpdateAction::Cancel, Gesture::Click) => {
                self.updates.worker.request(Request::Cancel);
            }
            (UpdateAction::Install, Gesture::Click) => {
                self.updates.worker.request(Request::Install);
            }
            (UpdateAction::SaveToken, Gesture::Click) => self.save_token(),
            _ => return Response::Ignored,
        }
        Response::Redraw
    }

    fn press_key(&mut self, press: KeyPress) -> Response {
        if press.key == Key::Enter && self.needs_token() {
            self.save_token();
            return Response::Redraw;
        }
        Response::Ignored
    }

    fn scroll(&mut self, _point: Point, steps: f32) -> Response {
        if self.scroll.turn(steps) {
            Response::Redraw
        } else {
            Response::Ignored
        }
    }

    fn refresh(&mut self) -> bool {
        let latest = self.updates.revision.get();
        let has_changed = std::mem::replace(&mut self.seen, latest) != latest;
        if has_changed {
            self.update();
        }
        has_changed
    }
}

fn draw_download(ui: &Ui<'_, '_, UpdateAction>, area: Rect, progress: Percent) -> Result<()> {
    let mut rows = Rows::new(area, GAP);
    let text = format!("Downloading, {}%", progress.get());
    ui.note(&text, rows.row(LINE), Align::Left)?;
    ui.progress(rows.row(PROGRESS), progress.part());
    Ok(())
}
