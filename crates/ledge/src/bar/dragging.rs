//! Moving a pill along the bar, by hand or from the keyboard.

use ledge_core::settings::Module;
use ledge_win::{
    surface::{Button, Input, pointer_position},
    windows_list::{self, WindowId},
};

use super::{
    Bar, PillKind,
    layout::{row, to_pixels},
    reorder::settle,
};

/// The hand must travel this far before a click becomes a drag.
const THRESHOLD: f32 = 6.0;
/// How far beyond the centre of a neighbour the dragged pill goes before they swap.
const HYSTERESIS: f32 = 8.0;

/// A pill that the user pressed.
pub struct Drag {
    pill: PillKind,
    /// Where the pointer was, on the screen.
    start: i32,
    /// From the left side of the pill to the pointer.
    grip: i32,
    phase: Phase,
}

enum Phase {
    Pressed,
    /// The window that had the keyboard before.
    Moving(Option<WindowId>),
}

/// What an input meant for the drag.
pub enum Dragged {
    Nothing,
    Moving,
    /// The modules that are visible, in their new order.
    Dropped {
        moved: Module,
        shown: Vec<Module>,
    },
}

impl Bar {
    pub(super) const fn is_dragging(&self) -> bool {
        matches!(
            &self.drag,
            Some(Drag {
                phase: Phase::Moving(_),
                ..
            })
        )
    }

    /// Follows the hand on the pill at `index`.
    pub(super) fn follow_hand(&mut self, index: usize, input: Input) -> Dragged {
        match input {
            Input::Press { .. } => {
                self.press_pill(index);
                Dragged::Nothing
            }
            Input::Move { .. } if self.drag.is_some() => self.drag_pill(),
            // The button went up elsewhere, without a word.
            Input::Leave if !self.is_dragging() => {
                self.drag = None;
                Dragged::Nothing
            }
            Input::Release {
                button: Button::Left,
                ..
            } => self.drop_pill(),
            _ => Dragged::Nothing,
        }
    }

    fn press_pill(&mut self, index: usize) {
        let pill = &self.pills[index];
        self.drag = pointer_position().ok().map(|(x, _)| Drag {
            pill: pill.kind,
            start: x,
            grip: x - pill.surface().bounds().x,
            phase: Phase::Pressed,
        });
    }

    fn drag_pill(&mut self) -> Dragged {
        let threshold = to_pixels(THRESHOLD, self.monitor.scale);
        let (Ok((x, _)), Some(drag)) = (pointer_position(), &self.drag) else {
            return Dragged::Nothing;
        };
        if matches!(drag.phase, Phase::Pressed) {
            if x.abs_diff(drag.start) < threshold {
                return Dragged::Nothing;
            }
            self.start_moving();
        }
        if let Err(error) = self.carry(x) {
            eprintln!("ledge: cannot move a pill: {error}");
            self.cancel_drag();
        }
        Dragged::Moving
    }

    /// Takes the keyboard too, so that Escape gives up.
    fn start_moving(&mut self) {
        let previous = windows_list::foreground();
        let Some(drag) = &mut self.drag else {
            return;
        };
        drag.phase = Phase::Moving(previous);
        let kind = drag.pill;
        if let Some(pill) = self.pills.iter_mut().find(|pill| pill.kind == kind) {
            pill.set_pointer(None);
            // Without the keyboard the drag still works; only Escape does not.
            let _has_keyboard = pill.surface().focus();
        }
    }

    /// Puts the pill under the pointer, and lets the neighbours it passed give way.
    fn carry(&mut self, pointer: i32) -> ledge_win::Result<()> {
        let Some(drag) = &self.drag else {
            return Ok(());
        };
        let (kind, left) = (drag.pill, pointer - drag.grip);
        let shown: Vec<usize> = (0..self.pills.len())
            .filter(|&index| self.pills[index].has_content())
            .collect();
        let held = shown
            .iter()
            .position(|&index| self.pills[index].kind == kind);
        let Some(from) = held else {
            return Ok(());
        };
        let pill = &mut self.pills[shown[from]];
        pill.hold_at(left)?;
        let half = pill.surface().bounds().width / 2;
        let centre = left.saturating_add_unsigned(half);
        let slack = to_pixels(HYSTERESIS, self.monitor.scale).cast_signed();
        let widths: Vec<f32> = shown
            .iter()
            .map(|&index| self.pills[index].width())
            .collect();
        let to = settle(&widths, from, (centre, slack), |widths| {
            row(widths, &[], &self.monitor, self.edge)
        });
        let moved = self.pills.remove(shown[from]);
        self.pills.insert(shown[to], moved);
        Ok(())
    }

    fn drop_pill(&mut self) -> Dragged {
        let Some(drag) = self.drag.take() else {
            return Dragged::Nothing;
        };
        let Phase::Moving(previous) = drag.phase else {
            return Dragged::Nothing;
        };
        self.let_go(drag.pill);
        give_back(previous);
        Dragged::Dropped {
            moved: drag.pill.module(),
            shown: self.shown_modules(),
        }
    }

    /// The pill returns to where it was.
    pub(super) fn cancel_drag(&mut self) {
        if let Some(drag) = self.drag.take()
            && let Phase::Moving(previous) = drag.phase
        {
            self.let_go(drag.pill);
            give_back(previous);
        }
    }

    /// Another window took the keyboard, and keeps it.
    pub(super) fn abandon_drag(&mut self, pill: PillKind) {
        let is_held = self.drag.as_ref().is_some_and(|drag| drag.pill == pill);
        if is_held && self.is_dragging() {
            self.drag = None;
            self.let_go(pill);
        }
    }

    fn let_go(&mut self, kind: PillKind) {
        if let Some(pill) = self.pills.iter_mut().find(|pill| pill.kind == kind) {
            pill.let_go();
        }
    }

    pub(super) fn shown_modules(&self) -> Vec<Module> {
        let shown = self.pills.iter().filter(|pill| pill.has_content());
        shown.map(|pill| pill.kind.module()).collect()
    }
}

/// Gives the keyboard back to the window that had it.
pub(super) fn give_back(previous: Option<WindowId>) {
    if let Some(Err(error)) = previous.map(windows_list::focus) {
        // The window may have closed meanwhile.
        eprintln!("ledge: cannot give the keyboard back: {error}");
    }
}
