//! Draws the controls of a view and records them.

mod editing;
mod editor;

use ledge_win::{
    Result,
    automation::FieldText,
    canvas::{Align, Canvas, Color, Flow, Rect, TextStyle},
};

use super::{
    Attention, Control, Point, Role, Scroll, Slot, TextRole, Theme, draw_hover, draw_icon,
    skin::{ValueLabel, draw_button, draw_row, draw_slider, draw_toggle},
};

const FOCUS_WIDTH: f32 = 2.0;
const PADDING: f32 = 12.0;
const BUTTON_GAP: f32 = 6.0;
const THUMB_WIDTH: f32 = 4.0;

/// One drawing of a view.
pub struct Ui<'frame, 'painter, A> {
    pub canvas: &'frame Canvas<'painter>,
    pub theme: Theme,
    attention: Attention,
    controls: Vec<Control<A>>,
    /// The focused control was out of sight: the list scrolled, so the view is drawn once more.
    must_repeat: bool,
}

impl<'frame, 'painter, A> Ui<'frame, 'painter, A> {
    pub const fn new(canvas: &'frame Canvas<'painter>, theme: Theme, attention: Attention) -> Self {
        Self {
            canvas,
            theme,
            attention,
            controls: Vec::new(),
            must_repeat: false,
        }
    }

    pub const fn must_repeat(&self) -> bool {
        self.must_repeat
    }

    /// Index of the control that has the keyboard.
    pub const fn focus(&self) -> Option<usize> {
        self.attention.focus
    }

    /// Gives the keyboard to the next control.
    pub const fn focus_next(&mut self) {
        self.attention.focus = Some(self.controls.len());
    }

    pub fn into_controls(self) -> Vec<Control<A>> {
        self.controls
    }

    /// One line in the main text colour, on the left.
    pub fn text(&self, text: &str, area: Rect, role: TextRole) -> Result<()> {
        self.canvas
            .text(text, area, &role.style(self.theme.text, Align::Left))
    }

    /// One line of secondary text.
    pub fn note(&self, text: &str, area: Rect, align: Align) -> Result<()> {
        let style = TextRole::Caption.style(self.theme.muted, align);
        self.canvas.text(text, area, &style)
    }

    /// Wrapped lines, from the top of the area.
    pub fn paragraph(&self, text: &str, area: Rect) -> Result<()> {
        let style = TextStyle {
            flow: Flow::Paragraph,
            ..TextRole::Label.style(self.theme.text, Align::Left)
        };
        self.canvas.text(text, area, &style)
    }

    pub fn icon(&self, glyph: char, area: Rect) -> Result<()> {
        draw_icon(self.canvas, glyph, area, self.theme.text)
    }

    /// A small tab or segment: only the selected one has a ground.
    pub fn segment(&mut self, slot: Slot<'_, A>, is_selected: bool) -> Result<()> {
        let color = if is_selected {
            draw_row(self.canvas, self.theme, slot.area, true);
            self.theme.text
        } else {
            self.theme.muted
        };
        let role = if is_selected {
            TextRole::Strong
        } else {
            TextRole::Label
        };
        self.canvas
            .text(slot.name, slot.area, &role.style(color, Align::Center))?;
        self.record(slot, Role::Choice { is_selected });
        Ok(())
    }

    /// The main action of a panel: at most one per view.
    pub fn main_button(&mut self, slot: Slot<'_, A>) -> Result<()> {
        self.filled_button(slot, self.theme.accent, self.theme.on_accent)
    }

    pub fn danger_button(&mut self, slot: Slot<'_, A>) -> Result<()> {
        self.filled_button(slot, self.theme.danger, self.theme.on_accent)
    }

    pub fn button(&mut self, slot: Slot<'_, A>) -> Result<()> {
        self.filled_button(slot, self.theme.raised, self.theme.text)
    }

    /// Buttons side by side, each as wide as its name needs.
    pub fn button_row(&mut self, area: Rect, buttons: &[(&str, A)]) -> Result<()>
    where
        A: Copy,
    {
        let style = TextRole::Strong.style(self.theme.text, Align::Center);
        let mut left = area.x;
        for &(name, action) in buttons {
            let text = self.canvas.measure(name, &style, area.width)?;
            let width = text.width + 2.0 * PADDING;
            let place = Rect::new(left, area.y, width, area.height);
            left = place.right() + BUTTON_GAP;
            self.button(Slot {
                area: place,
                name,
                action,
            })?;
        }
        Ok(())
    }

    pub fn icon_button(&mut self, slot: Slot<'_, A>, glyph: char) -> Result<()> {
        self.icon(glyph, slot.area)?;
        self.record(slot, Role::Button);
        Ok(())
    }

    /// An area that the caller has already drawn, or draws right after.
    pub fn region(&mut self, slot: Slot<'_, A>) {
        self.record(slot, Role::Button);
    }

    /// Like [`Ui::choice`], on a ground that the caller has drawn.
    pub fn record_choice(&mut self, slot: Slot<'_, A>, is_selected: bool) {
        self.record(slot, Role::Choice { is_selected });
    }

    /// A row that can be the selected one. The caller draws its content after this call.
    pub fn choice(&mut self, slot: Slot<'_, A>, is_selected: bool) {
        draw_row(self.canvas, self.theme, slot.area, is_selected);
        self.record(slot, Role::Choice { is_selected });
    }

    /// A label with its state, on or off.
    pub fn toggle(&mut self, slot: Slot<'_, A>, is_on: bool) -> Result<()> {
        draw_toggle(self.canvas, self.theme, slot.area, (slot.name, is_on))?;
        self.record(slot, Role::Toggle { is_on });
        Ok(())
    }

    /// A value from 0 to 1, with its name and the value in words.
    pub fn slider(&mut self, slot: Slot<'_, A>, value: f32, shown: &str) -> Result<()> {
        let value = value.clamp(0.0, 1.0);
        let label = ValueLabel {
            name: slot.name,
            value: shown,
        };
        draw_slider(self.canvas, self.theme, slot.area, value, label)?;
        self.record(slot, Role::Slider { value });
        self.tell(|| FieldText::Line(shown.to_owned()));
        Ok(())
    }

    /// Draws a list of the given height in an area, scrolled.
    pub fn scrolled(
        &mut self,
        area: Rect,
        content_height: f32,
        scroll: &mut Scroll,
        draw: impl FnOnce(&mut Self, Rect) -> Result<()>,
    ) -> Result<()> {
        scroll.fit(area.height, content_height);
        let content = Rect::new(area.x, area.y - scroll.offset(), area.width, content_height);
        let first = self.controls.len();
        let pointer = self.attention.pointer;
        // A control hidden behind the edge of the list must not light up.
        self.attention.pointer = pointer.filter(|point| point.is_in(area));
        let canvas = self.canvas;
        let drawn = canvas.clipped(area, |_| draw(self, content));
        self.attention.pointer = pointer;
        drawn?;
        self.reveal_focus(first, content.y, scroll);
        self.clip_controls(first, area);
        self.draw_thumb(area, *scroll);
        Ok(())
    }

    fn filled_button(&mut self, slot: Slot<'_, A>, fill: Color, text: Color) -> Result<()> {
        draw_button(self.canvas, self.theme, slot.area, fill);
        let style = TextRole::Strong.style(text, Align::Center);
        self.canvas.text(slot.name, slot.area, &style)?;
        self.record(slot, Role::Button);
        Ok(())
    }

    fn reveal_focus(&mut self, first: usize, content_top: f32, scroll: &mut Scroll) {
        let focused = self
            .attention
            .focus
            .filter(|&index| self.attention.shows_focus && index >= first)
            .and_then(|index| self.controls.get(index));
        if let Some(control) = focused {
            self.must_repeat |= scroll.reveal(control.area.y - content_top, control.area.height);
        }
    }

    /// Controls keep their index even out of sight, so that the keyboard can reach them.
    fn clip_controls(&mut self, first: usize, area: Rect) {
        for control in &mut self.controls[first..] {
            let top = control.area.y.max(area.y);
            let bottom = control.area.bottom().min(area.bottom());
            control.area.y = top;
            control.area.height = (bottom - top).max(0.0);
        }
    }

    fn draw_thumb(&self, area: Rect, scroll: Scroll) {
        if let Some((top, height)) = scroll.thumb() {
            let thumb = Rect::new(
                area.right() - THUMB_WIDTH,
                area.y + area.height * top,
                THUMB_WIDTH,
                area.height * height,
            );
            self.canvas.fill(thumb, THUMB_WIDTH / 2.0, self.theme.faint);
        }
    }

    /// Completes the last control for a screen reader, when one listens.
    fn tell(&mut self, text: impl FnOnce() -> FieldText) {
        if self.canvas.is_heard()
            && let Some(control) = self.controls.last_mut()
        {
            control.text = Some(text());
        }
    }

    fn record(&mut self, slot: Slot<'_, A>, role: Role) {
        let radius = self.theme.control_radius;
        let is_pointed = |point: Point| point.is_in(slot.area);
        if self.attention.pointer.is_some_and(is_pointed) {
            draw_hover(self.canvas, self.theme, slot.area, radius);
        }
        let has_focus = self.attention.focus == Some(self.controls.len());
        if has_focus && self.attention.shows_focus {
            self.canvas
                .stroke(slot.area, radius, FOCUS_WIDTH, self.theme.text);
        }
        self.controls.push(Control {
            area: slot.area,
            name: slot.name.to_owned(),
            role,
            text: None,
            action: slot.action,
        });
    }
}
