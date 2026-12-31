//! Atlas: every screen drawn small, with the windows at their true place.

use ledge_win::canvas::Rect;

use super::{Card, Extent, GAP, MARGIN, Mark, Names, PADDING, Plan, Scene};

const WIDTH: f32 = 900.0;
const HEIGHT: f32 = 560.0;
const HEADLINE: f32 = 40.0;

pub(super) fn atlas(scene: &Scene<'_>) -> Plan {
    let size = Extent {
        width: WIDTH.min(scene.space.width - 2.0 * MARGIN),
        height: HEIGHT.min(scene.space.height - 2.0 * MARGIN),
    };
    let map = Rect::new(
        PADDING,
        PADDING,
        size.width - 2.0 * PADDING,
        size.height - 2.0 * PADDING - HEADLINE - GAP,
    );
    let miniature = Miniature::new(around(scene.screens), map);
    // From back to front, then the selected one.
    let others = (0..scene.places.len())
        .rev()
        .filter(|window| *window != scene.selected);
    let selected = (scene.selected < scene.places.len()).then_some(scene.selected);
    let cards = others.chain(selected).map(|window| {
        let picture = miniature.place(scene.places[window]);
        Card {
            picture: Some(picture),
            mark: Mark::Outline,
            ..Card::new(window, picture)
        }
    });
    Plan {
        cards: cards.collect(),
        names: Names::Headline(Rect::new(
            PADDING,
            size.height - PADDING - HEADLINE,
            size.width - 2.0 * PADDING,
            HEADLINE,
        )),
        size,
    }
}

/// The way from the real screens to the map.
struct Miniature {
    desk: Rect,
    map: Rect,
    ratio: f32,
}

impl Miniature {
    fn new(desk: Rect, map: Rect) -> Self {
        let across = map.width / desk.width.max(1.0);
        let ratio = across.min(map.height / desk.height.max(1.0));
        Self { desk, map, ratio }
    }

    fn place(&self, window: Rect) -> Rect {
        let Self { desk, map, ratio } = *self;
        let left = map.x + (map.width - desk.width * ratio) / 2.0;
        let top = map.y + (map.height - desk.height * ratio) / 2.0;
        let shape = Rect::new(
            left + (window.x - desk.x) * ratio,
            top + (window.y - desk.y) * ratio,
            window.width * ratio,
            window.height * ratio,
        );
        inside(shape, map)
    }
}

/// The smallest rectangle around the screens.
fn around(screens: &[Rect]) -> Rect {
    let mut areas = screens.iter().copied();
    let first = areas.next().unwrap_or(Rect::new(0.0, 0.0, 1.0, 1.0));
    areas.fold(first, |whole, screen| {
        let (x, y) = (whole.x.min(screen.x), whole.y.min(screen.y));
        Rect::new(
            x,
            y,
            whole.right().max(screen.right()) - x,
            whole.bottom().max(screen.bottom()) - y,
        )
    })
}

/// Cuts what a window has outside of the screens.
fn inside(shape: Rect, map: Rect) -> Rect {
    let x = shape.x.clamp(map.x, map.right());
    let y = shape.y.clamp(map.y, map.bottom());
    Rect::new(
        x,
        y,
        shape.right().clamp(x, map.right()) - x,
        shape.bottom().clamp(y, map.bottom()) - y,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screens_are_measured_together() {
        let screens = [
            Rect::new(0.0, 0.0, 1920.0, 1080.0),
            Rect::new(-1080.0, -400.0, 1080.0, 1920.0),
        ];
        assert_eq!(around(&screens), Rect::new(-1080.0, -400.0, 3000.0, 1920.0));
    }

    #[test]
    fn the_selected_window_is_in_front_of_the_others() {
        let place = Rect::new(0.0, 0.0, 960.0, 540.0);
        let scene = Scene {
            turn: 0.0,
            arrival: 1.0,
            caption: 0.0,
            ratios: &[1.0; 3],
            selected: 1,
            space: Extent {
                width: 1920.0,
                height: 1080.0,
            },
            screens: &[Rect::new(0.0, 0.0, 1920.0, 1080.0)],
            places: &[place; 3],
        };
        let order: Vec<usize> = atlas(&scene).cards.iter().map(|card| card.window).collect();
        assert_eq!(order, [2, 0, 1]);
    }
}
