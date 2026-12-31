//! The windows of an app, as live pictures next to its icon. It never takes the focus.
// shortcut: it appears at once, make it grow from the icon when it gets a motion of its own.

use ledge_win::{
    Result,
    automation::{Assist, Frame},
    canvas::{Align, Heard, Rect},
    monitors::Monitor,
    surface::{Bounds, Button, Compositor, Input, Surface, SurfaceId},
    thumbnails::{Thumbnail, ThumbnailOpacity},
    windows_list::WindowId,
};

use crate::ui::{
    Attention, Control, Place, Point, Slot, TextRole, Theme, Ui, control_at, control_with_id, tree,
};

const PADDING: f32 = 12.0;
const GAP: f32 = 8.0;
const CARD: f32 = 208.0;
const HEAD: f32 = 32.0;
const PICTURE: f32 = 120.0;
const CLOSE_ICON: char = '\u{E711}';

/// What the user asked of a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardAction {
    Show(WindowId),
    Close(WindowId),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub window: WindowId,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub cards: Vec<Card>,
    pub bounds: Bounds,
    pub theme: Theme,
}

pub struct Preview {
    /// Declared first: the pictures leave before their surface.
    thumbnails: Vec<Option<Thumbnail>>,
    surface: Surface,
    shown: Option<Shown>,
    controls: Vec<Control<CardAction>>,
    pointer: Option<Point>,
    is_stale: bool,
}

/// The size of the panel for this many windows.
pub fn size_of(count: usize) -> (f32, f32) {
    let cards = (0..count).map(|_| CARD + GAP).sum::<f32>() - GAP;
    (2.0 * PADDING + cards, 2.0 * PADDING + HEAD + PICTURE)
}

/// How many of these windows fit on the screen.
// shortcut: the last windows of a very busy app are left out, scroll when that happens for real.
pub fn fitting(count: usize, screen_width: f32) -> usize {
    (1..=count)
        .take_while(|&count| size_of(count).0 + 2.0 * PADDING <= screen_width)
        .last()
        .unwrap_or(count.min(1))
}

impl Preview {
    pub fn open(compositor: &Compositor, monitor: &Monitor) -> Result<Self> {
        let hidden = Bounds {
            width: 1,
            height: 1,
            ..monitor.bounds
        };
        Ok(Self {
            thumbnails: Vec::new(),
            surface: compositor.surface("Ledge windows", hidden, monitor.scale)?,
            shown: None,
            controls: Vec::new(),
            pointer: None,
            is_stale: false,
        })
    }

    pub fn id(&self) -> SurfaceId {
        self.surface.id()
    }

    /// Follows the pointer and returns what a click asks for.
    pub fn handle(&mut self, input: Input) -> Option<CardAction> {
        let point = |x, y| Point::from_pixels(x, y, self.surface.scale());
        match input {
            Input::Move { x, y } => self.set_pointer(Some(point(x, y))),
            Input::Leave => self.set_pointer(None),
            Input::Release { x, y, button } => {
                let index = control_at(&self.controls, point(x, y))?;
                return asked(self.controls.get(index)?.action, button);
            }
            Input::Assist(Assist::Use(id)) => {
                let index = control_with_id(&self.controls, id)?;
                return Some(self.controls.get(index)?.action);
            }
            Input::Assist(Assist::Listen) => self.is_stale = true,
            _ => {}
        }
        None
    }

    fn set_pointer(&mut self, pointer: Option<Point>) {
        let control = |place: Option<Point>| place.and_then(|at| control_at(&self.controls, at));
        self.is_stale |= control(self.pointer) != control(pointer);
        self.pointer = pointer;
    }

    /// Shows these windows, or nothing.
    pub fn refresh(&mut self, wanted: Option<Shown>, scale: f32) -> Result<()> {
        let Some(wanted) = wanted else {
            self.hide();
            return Ok(());
        };
        if self.shown.as_ref() == Some(&wanted) && !self.is_stale {
            return Ok(());
        }
        let windows = |shown: &Shown| shown.cards.iter().map(|card| card.window).collect();
        let latest: Vec<WindowId> = windows(&wanted);
        if self.shown.as_ref().map(windows).as_ref() != Some(&latest) {
            // A window that closes right now has no picture.
            let picture = |window| Thumbnail::new(&self.surface, window).ok();
            self.thumbnails = latest.into_iter().map(picture).collect();
        }
        if self.surface.bounds() != wanted.bounds {
            self.surface.place(wanted.bounds, scale)?;
        }
        let is_first = self.shown.is_none();
        self.draw(&wanted)?;
        self.shown = Some(wanted);
        self.is_stale = false;
        if is_first {
            self.surface.set_visible(true);
        }
        Ok(())
    }

    pub fn hide(&mut self) {
        if self.shown.take().is_some() {
            self.surface.set_visible(false);
            self.thumbnails.clear();
            self.pointer = None;
        }
    }

    fn draw(&mut self, shown: &Shown) -> Result<()> {
        let scale = self.surface.scale();
        let mut pictures = Vec::with_capacity(self.thumbnails.len());
        for (thumbnail, card) in self.thumbnails.iter().zip(places()) {
            pictures.push(thumbnail.as_ref().and_then(|thumbnail| {
                let place = thumbnail.place_in(picture_of(card)).ok()?;
                thumbnail.show(place, scale, ThumbnailOpacity::FULL).ok()?;
                Some(place)
            }));
        }
        let attention = Attention {
            pointer: self.pointer,
            ..Attention::default()
        };
        let (width, height) = size_of(shown.cards.len());
        let (area, theme) = (Rect::new(0.0, 0.0, width, height), shown.theme);
        let controls = &mut self.controls;
        let mut heard = None;
        self.surface.draw(|canvas| {
            canvas.fill(area, theme.body_radius, theme.background);
            canvas.stroke(area, theme.body_radius, 1.0, theme.border);
            let mut ui = Ui::new(canvas, theme, attention);
            for ((card, picture), place) in shown.cards.iter().zip(pictures).zip(places()) {
                draw_card(&mut ui, card, picture, place)?;
            }
            *controls = ui.into_controls();
            heard = canvas.take_heard();
            Ok(())
        })?;
        self.surface
            .set_glass(theme.glass(area), theme.body_radius)?;
        if let Some(heard) = heard {
            self.publish(&heard);
        }
        Ok(())
    }

    fn publish(&self, heard: &Heard) {
        let place = Place::whole(self.surface.scale());
        let tree = tree(Frame::List, &self.controls, None, heard, place);
        self.surface.publish(tree);
    }
}

/// A middle click closes a window wherever it falls on its card.
const fn asked(action: CardAction, button: Button) -> Option<CardAction> {
    let (CardAction::Show(window) | CardAction::Close(window)) = action;
    match button {
        Button::Left => Some(action),
        Button::Middle => Some(CardAction::Close(window)),
        Button::Right => None,
    }
}

/// The places of the cards, from left to right.
fn places() -> impl Iterator<Item = Rect> {
    std::iter::successors(Some(PADDING), |left| Some(left + CARD + GAP))
        .map(|left| Rect::new(left, PADDING, CARD, HEAD + PICTURE))
}

const fn picture_of(card: Rect) -> Rect {
    Rect::new(card.x, card.y + HEAD, card.width, card.height - HEAD)
}

fn draw_card(
    ui: &mut Ui<'_, '_, CardAction>,
    card: &Card,
    picture: Option<Rect>,
    place: Rect,
) -> Result<()> {
    ui.region(Slot {
        area: place,
        name: &card.title,
        action: CardAction::Show(card.window),
    });
    let title = Rect::new(place.x + GAP, place.y, place.width - GAP - HEAD, HEAD);
    ui.text(&card.title, title, TextRole::Label)?;
    let close = Slot {
        area: Rect::new(place.right() - HEAD, place.y, HEAD, HEAD),
        name: &format!("Close {}", card.title),
        action: CardAction::Close(card.window),
    };
    ui.icon_button(close, CLOSE_ICON)?;
    match picture {
        Some(area) => {
            ui.canvas.erase(area);
            Ok(())
        }
        None => ui.note("No picture", picture_of(place), Align::Center),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_windows_that_fit_are_shown() {
        assert_eq!(size_of(1).0, 232.0);
        assert_eq!(size_of(2).0, 448.0);
        assert_eq!(fitting(5, 480.0), 2);
        assert_eq!(fitting(2, 1920.0), 2);
        assert_eq!(fitting(3, 100.0), 1);
        assert_eq!(fitting(0, 1920.0), 0);
    }

    #[test]
    fn a_middle_click_closes_and_a_right_click_does_nothing() {
        let window = WindowId::from_number(1);
        let on = |button| asked(CardAction::Show(window), button);
        assert_eq!(on(Button::Left), Some(CardAction::Show(window)));
        assert_eq!(on(Button::Middle), Some(CardAction::Close(window)));
        assert_eq!(on(Button::Right), None);
    }
}
