//! The Start panel: the field at the bottom, and the results that grow upwards from it.

mod draw;

pub use draw::COLUMNS;

use std::rc::Rc;

use ledge_win::Result;
use ledge_win::canvas::Rect;
use ledge_win::surface::{Key, KeyPress};

use super::target::Target;
use super::worker::ShellRequest;
use super::{Start, copy};
use crate::features::PanelKind;
use crate::panel::{KeyHint, PanelSize, Response, View};
use crate::ui::{Gesture, Slot, TextField, TextRole, Ui};

const SIZE: PanelSize = PanelSize {
    width: 720.0,
    height: 560.0,
};
const PADDING: f32 = 16.0;
const GAP: f32 = 8.0;
const FIELD: f32 = 48.0;
const ACTIONS: f32 = 32.0;
/// The best hit and what fits above it.
const MAX_RESULTS: usize = 9;
/// A single letter would find most of the disk.
const SHORTEST_FILE_QUERY: usize = 2;

const KEYS: &[KeyHint] = &[
    KeyHint::new("Up, Down", "Another result"),
    KeyHint::new("Enter", "Open, or copy a result"),
    KeyHint::new("Ctrl+Z", "Undo in the field"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verb {
    Open,
    TogglePin,
    OpenFolder,
    CopyPath,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartAction {
    Query,
    Result(usize),
    Pinned(usize),
    Tool(PanelKind),
    /// Something else to do with the selected result.
    Selected(Verb),
}

pub struct StartView {
    start: Rc<Start>,
    query: TextField,
    results: Vec<Target>,
    selected: usize,
    revision: u32,
}

impl StartView {
    pub fn new(start: Rc<Start>) -> Self {
        start.prepare();
        Self {
            query: TextField::default(),
            results: Vec::new(),
            selected: 0,
            revision: start.revision(),
            start,
        }
    }

    fn is_empty(&self) -> bool {
        self.query.text().trim().is_empty()
    }

    fn edit(&mut self, gesture: Gesture) -> Response {
        let before = self.query.text().to_owned();
        if !self.query.apply(gesture) {
            return Response::Ignored;
        }
        let query = self.query.text().trim();
        if self.query.text() != before {
            if query.chars().count() >= SHORTEST_FILE_QUERY {
                self.start.search_files(query);
            }
            self.selected = 0;
            self.search();
        }
        Response::Redraw
    }

    fn search(&mut self) {
        self.results = self.start.search(self.query.text().trim(), MAX_RESULTS);
        self.selected = self.selected.min(self.results.len().saturating_sub(1));
    }

    fn open(&self, target: Option<&Target>) -> Response {
        let Some(target) = target else {
            return Response::Ignored;
        };
        self.start.launch(target);
        Response::Close
    }

    fn apply(&mut self, verb: Verb) -> Response {
        let Some(target) = self.results.get(self.selected) else {
            return Response::Ignored;
        };
        match (verb, target) {
            (Verb::TogglePin, Target::App(app)) => {
                self.start.toggle_pin(app);
                Response::Redraw
            }
            (Verb::OpenFolder, _) => match folder_of(target) {
                Some(folder) => {
                    self.start.ask(ShellRequest::OpenFolder(folder));
                    Response::Close
                }
                None => Response::Ignored,
            },
            (Verb::CopyPath, Target::File(file)) => {
                copy(&file.path.to_string_lossy());
                Response::Close
            }
            (Verb::Open, _) => self.open(Some(target)),
            _ => Response::Ignored,
        }
    }

    fn verbs(&self) -> Vec<(&'static str, StartAction)> {
        let Some(target) = self.results.get(self.selected) else {
            return Vec::new();
        };
        let mut verbs = vec![match target {
            Target::Sum(_) => ("Copy", Verb::Open),
            _ => ("Open", Verb::Open),
        }];
        if let Target::App(app) = target {
            let is_pinned = self.start.is_pinned(app);
            verbs.push((if is_pinned { "Unpin" } else { "Pin" }, Verb::TogglePin));
        }
        if folder_of(target).is_some() {
            verbs.push(("Open its folder", Verb::OpenFolder));
        }
        if let Target::File(_) = target {
            verbs.push(("Copy its path", Verb::CopyPath));
        }
        verbs
            .into_iter()
            .map(|(name, verb)| (name, StartAction::Selected(verb)))
            .collect()
    }
}

impl View for StartView {
    type Action = StartAction;

    fn name(&self) -> &'static str {
        "Ledge start"
    }

    fn size(&self) -> PanelSize {
        if self.is_empty() {
            PanelSize {
                height: 2.0 * PADDING + self.home_height() + GAP + FIELD,
                ..SIZE
            }
        } else {
            SIZE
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
                name: "Search apps, files and settings, or type a sum",
                action: StartAction::Query,
            },
            &mut self.query,
            "Search apps, files and settings, or type a sum",
            TextRole::Body,
        )?;
        if self.is_empty() {
            return self.draw_home(ui, area);
        }
        let actions = Rect::new(area.x, field.y - GAP - ACTIONS, area.width, ACTIONS);
        let content = Rect::new(area.x, area.y, area.width, actions.y - GAP - area.y);
        self.draw_results(ui, content)?;
        ui.button_row(actions, &self.verbs())
    }

    fn act(&mut self, action: StartAction, gesture: Gesture) -> Response {
        if action == StartAction::Query {
            return self.edit(gesture);
        }
        if gesture != Gesture::Click {
            return Response::Ignored;
        }
        match action {
            StartAction::Result(index) => self.open(self.results.get(index)),
            StartAction::Pinned(index) => self.open(self.start.pinned().get(index)),
            StartAction::Tool(panel) => self.open(Some(&Target::Tool(panel))),
            StartAction::Selected(verb) => self.apply(verb),
            StartAction::Query => Response::Ignored,
        }
    }

    fn press_key(&mut self, press: KeyPress) -> Response {
        if self.results.is_empty() {
            return Response::Ignored;
        }
        match press.key {
            // The list grows upwards: up goes away from the best hit.
            Key::Up => self.selected = (self.selected + 1).min(self.results.len() - 1),
            Key::Down => self.selected = self.selected.saturating_sub(1),
            Key::Enter => return self.open(self.results.get(self.selected)),
            _ => return Response::Ignored,
        }
        Response::Redraw
    }

    /// Typing always reaches the field, wherever the keyboard is.
    fn type_character(&mut self, character: char) -> Response {
        self.edit(Gesture::Type(character))
    }

    fn refresh(&mut self) -> bool {
        let has_changed = self.revision != self.start.revision();
        self.revision = self.start.revision();
        if has_changed && !self.is_empty() {
            let selected = self.results.get(self.selected).cloned();
            self.search();
            // Results that arrive late do not change what Enter opens once a row was chosen.
            if self.selected > 0 {
                let place = self
                    .results
                    .iter()
                    .position(|target| Some(target) == selected.as_ref());
                self.selected = place.unwrap_or(0);
            }
        }
        has_changed
    }
}

impl Drop for StartView {
    fn drop(&mut self) {
        self.start.rest();
    }
}

fn folder_of(target: &Target) -> Option<std::path::PathBuf> {
    let path = match target {
        Target::App(app) => app.program.as_deref()?,
        Target::File(file) => &file.path,
        Target::Page(_) | Target::Tool(_) | Target::Sum(_) => return None,
    };
    path.parent().map(std::path::Path::to_owned)
}
