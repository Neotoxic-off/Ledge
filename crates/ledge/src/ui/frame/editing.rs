//! A line of text that the user can edit.

use ledge_win::{
    Result,
    canvas::{Align, Rect, TextMap},
};

use super::{PADDING, Ui};
use crate::ui::{Role, Slot, TextField, TextRole, text_field::Target};

const CARET_WIDTH: f32 = 1.5;
const SELECTION_ALPHA: f32 = 0.35;
/// A line is laid out without a limit, then scrolled.
const LINE_WIDTH: f32 = 1.0e6;

impl<A> Ui<'_, '_, A> {
    /// A line of text the user can edit.
    pub fn field(&mut self, slot: Slot<'_, A>, field: &mut TextField, hint: &str) -> Result<()> {
        self.styled_field(slot, field, hint, TextRole::Label)
    }

    /// The same as [`Ui::field`], in another size.
    pub fn styled_field(
        &mut self,
        slot: Slot<'_, A>,
        field: &mut TextField,
        hint: &str,
        role: TextRole,
    ) -> Result<()> {
        let area = slot.area;
        self.canvas
            .fill(area, self.theme.control_radius, self.theme.raised);
        let inner = Rect::new(
            area.x + PADDING,
            area.y,
            (area.width - 2.0 * PADDING).max(0.0),
            area.height,
        );
        if field.text().is_empty() {
            let faint = role.style(self.theme.faint, Align::Left);
            // The caret stands before the first letter, not on it.
            let after = Rect::new(
                inner.x + 2.0 * CARET_WIDTH,
                inner.y,
                inner.width,
                inner.height,
            );
            self.canvas.text(hint, after, &faint)?;
        }
        self.draw_line(field, inner, role)?;
        self.record(slot, Role::TextField);
        self.tell(|| field.spoken());
        Ok(())
    }

    fn draw_line(&self, field: &mut TextField, inner: Rect, role: TextRole) -> Result<()> {
        let text = field.shown().into_owned();
        let line = Rect::new(inner.x, inner.y, LINE_WIDTH, inner.height);
        let style = role.style(self.theme.text, Align::Left);
        let mut map = self.canvas.text_map(&text, line, &style)?;
        place_caret(field, &map, inner)?;
        let caret = map.caret(field.to_shown(field.caret()))?;
        let offset = field.scroll_line(caret.x - inner.x, inner.width);
        map.move_to(inner.x - offset, inner.y);
        let visible = Rect::new(inner.x, inner.y, inner.width + CARET_WIDTH, inner.height);
        self.canvas.clipped(visible, |canvas| {
            if self.next_has_focus() {
                let selection = field.selection();
                let shown = field.to_shown(selection.start)..field.to_shown(selection.end);
                self.draw_selection(&map.selection(shown)?);
                self.draw_caret(map.caret(field.to_shown(field.caret()))?);
            }
            canvas.draw_map(&map, style.color);
            Ok(())
        })
    }

    pub(super) fn next_has_focus(&self) -> bool {
        self.attention.focus == Some(self.controls.len())
    }

    pub(super) fn draw_selection(&self, areas: &[Rect]) {
        let color = self.theme.accent.with_alpha(SELECTION_ALPHA);
        for area in areas {
            self.canvas.fill(*area, 0.0, color);
        }
    }

    pub(super) fn draw_caret(&self, place: Rect) {
        let caret = Rect::new(place.x, place.y, CARET_WIDTH, place.height);
        self.canvas.fill(caret, 0.0, self.theme.accent);
    }
}

/// Turns the clicks received since the last drawing into positions.
fn place_caret(field: &mut TextField, map: &TextMap<'_>, inner: Rect) -> Result<()> {
    for (target, reach) in field.take_targets() {
        if let Target::Point(point) = target {
            let x = inner.x + point.x - PADDING + field.offset();
            let position = map.position_at(x, inner.y + inner.height / 2.0)?;
            field.put_caret(field.position_of(position), reach);
        }
    }
    Ok(())
}
