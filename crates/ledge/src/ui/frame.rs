//! Draws the controls of a view and records them.

mod editing;
mod editor;

use ledge_core::style::Style;
use ledge_win::{
    Result,
    automation::FieldText,
    canvas::{Align, Canvas, Color, Flow, Rect, TextStyle},
};

use super::{
    Attention, Control, Point, Role, Scroll, Slot, TextRole, Theme, draw_hover, draw_icon,
    skin::{
        ValueLabel, button_radius, draw_button, draw_row, draw_signed_slider, draw_slider,
        draw_switch, draw_toggle, slider_shape,
    },
};

const FOCUS_WIDTH: f32 = 2.0;
const LARGEST_CIRCLE: f32 = 36.0;
const PADDING: f32 = 12.0;
const CARD_ALPHA: f32 = 0.055;
const TINT_ALPHA: f32 = 0.28;
const BUTTON_GAP: f32 = 6.0;
const THUMB_WIDTH: f32 = 4.0;
/// Beside the rows, in the margin of the panel.
const THUMB_GAP: f32 = 6.0;

/// One drawing of a view.
pub struct Ui<'frame, 'painter, A> {
    pub canvas: &'frame Canvas<'painter>,
    pub theme: Theme,
    attention: Attention,
    controls: Vec<Control<A>>,
    /// The focused control was out of sight: the list scrolled, so the view is drawn once more.
    must_repeat: bool,
    /// The strength of the light under the pointer: 1 is the usual one.
    glow: f32,
}

impl<'frame, 'painter, A> Ui<'frame, 'painter, A> {
    pub const fn new(canvas: &'frame Canvas<'painter>, theme: Theme, attention: Attention) -> Self {
        Self {
            canvas,
            theme,
            attention,
            controls: Vec::new(),
            must_repeat: false,
            glow: 1.0,
        }
    }

    /// For a light that grows, or that answers to a press.
    pub const fn with_glow(mut self, glow: f32) -> Self {
        self.glow = glow;
        self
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
        let shape = round_shape(slot.area);
        self.record_shaped(slot, Role::Button, shape);
        Ok(())
    }

    /// An area that the caller has already drawn, or draws right after.
    pub fn region(&mut self, slot: Slot<'_, A>) {
        self.record(slot, Role::Button);
    }

    /// A round area on something that has its own light.
    pub fn quiet_region(&mut self, slot: Slot<'_, A>) {
        let shape = round_shape(slot.area);
        self.record_shaped(slot, Role::Button, shape);
    }

    /// Like [`Ui::choice`], on a ground that the caller has drawn.
    pub fn record_choice(&mut self, slot: Slot<'_, A>, is_selected: bool) {
        self.record(slot, Role::Choice { is_selected });
    }

    /// Like [`Ui::record_choice`], for a round ground.
    pub fn round_choice(&mut self, slot: Slot<'_, A>, is_selected: bool) {
        let shape = round_shape(slot.area);
        self.record_shaped(slot, Role::Choice { is_selected }, shape);
    }

    /// A row that can be the selected one. The caller draws its content after this call.
    pub fn choice(&mut self, slot: Slot<'_, A>, is_selected: bool) {
        draw_row(self.canvas, self.theme, slot.area, is_selected);
        self.record(slot, Role::Choice { is_selected });
    }

    /// Like [`Ui::choice`], for long lists: on glass, only the selected row has a ground.
    pub fn quiet_choice(&mut self, slot: Slot<'_, A>, is_selected: bool) {
        if is_selected || self.theme.style != Style::Glass {
            self.choice(slot, is_selected);
        } else {
            self.record_choice(slot, is_selected);
        }
    }

    /// A label with its state, on or off.
    pub fn toggle(&mut self, slot: Slot<'_, A>, is_on: bool) -> Result<()> {
        draw_toggle(self.canvas, self.theme, slot.area, (slot.name, is_on))?;
        self.record(slot, Role::Toggle { is_on });
        Ok(())
    }

    /// A sheet that carries rows or a group of controls.
    pub fn card(&self, area: Rect, radius: f32) {
        self.canvas
            .fill(area, radius, self.theme.text.with_alpha(CARD_ALPHA));
    }

    /// A track with a knob on the right of `place`. The caller draws the words of the row.
    pub fn switch(&mut self, slot: Slot<'_, A>, place: Rect, is_on: bool) {
        draw_switch(self.canvas, self.theme, place, is_on);
        self.record(slot, Role::Toggle { is_on });
    }

    /// A value from 0 to 1, with its name and the value in words.
    pub fn slider(&mut self, slot: Slot<'_, A>, value: f32, shown: &str) -> Result<()> {
        let value = value.clamp(0.0, 1.0);
        let label = ValueLabel {
            name: slot.name,
            value: shown,
        };
        draw_slider(self.canvas, self.theme, slot.area, value, label)?;
        let shape = slider_shape(self.theme, slot.area);
        self.record_shaped(slot, Role::Slider { value }, shape);
        self.tell(|| FieldText::Line(shown.to_owned()));
        Ok(())
    }

    /// A thick slider with its sign and its value inside.
    pub fn signed_slider(
        &mut self,
        slot: Slot<'_, A>,
        glyph: char,
        (value, shown): (f32, &str),
    ) -> Result<()> {
        let value = value.clamp(0.0, 1.0);
        let shape = draw_signed_slider(self.canvas, self.theme, slot.area, (value, glyph, shown))?;
        self.record_shaped(slot, Role::Slider { value }, shape);
        self.tell(|| FieldText::Line(shown.to_owned()));
        Ok(())
    }

    /// A large tile, which takes a little of the accent when it is on. The caller draws its content after this call.
    pub fn tinted(&mut self, slot: Slot<'_, A>, is_on: bool) {
        let fill = if is_on {
            self.theme.accent.with_alpha(TINT_ALPHA)
        } else {
            self.theme.raised
        };
        self.canvas.fill(slot.area, self.theme.control_radius, fill);
        self.record(slot, Role::Choice { is_selected: is_on });
    }

    /// A small tile, which the accent fills when it is on. Returns the colour of what the caller draws on it.
    pub fn filled_tile(&mut self, slot: Slot<'_, A>, is_on: bool) -> Color {
        let (fill, ink) = if is_on {
            (self.theme.accent, self.theme.on_accent)
        } else {
            (self.theme.raised, self.theme.text)
        };
        self.canvas.fill(slot.area, self.theme.control_radius, fill);
        self.record(slot, Role::Choice { is_selected: is_on });
        ink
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
        let shape = (slot.area, button_radius(self.theme, slot.area));
        self.record_shaped(slot, Role::Button, shape);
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
                area.right() + THUMB_GAP,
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
        let radius = self.theme.control_radius.min(slot.area.height / 2.0);
        let shape = (slot.area, radius);
        self.record_shaped(slot, role, shape);
    }

    /// The light of the pointer and the ring of the keyboard follow `shape`, not the area to click.
    fn record_shaped(&mut self, slot: Slot<'_, A>, role: Role, (shape, radius): (Rect, f32)) {
        let is_pointed = |point: Point| point.is_in(slot.area);
        if self.attention.pointer.is_some_and(is_pointed) {
            draw_hover(self.canvas, self.theme, shape, (radius, self.glow));
        }
        let has_focus = self.attention.focus == Some(self.controls.len());
        if has_focus && self.attention.shows_focus {
            self.canvas
                .stroke(shape, radius, FOCUS_WIDTH, self.theme.text);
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

/// The circle in the middle of the area of an icon.
fn round_shape(area: Rect) -> (Rect, f32) {
    let side = area.width.min(area.height).min(LARGEST_CIRCLE);
    let left = area.x + (area.width - side) / 2.0;
    let top = area.y + (area.height - side) / 2.0;
    (Rect::new(left, top, side, side), side / 2.0)
}
