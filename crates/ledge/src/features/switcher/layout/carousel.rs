//! Windows on a wheel: the selected one is large in the middle, the others recede on both sides.

use ledge_win::canvas::Rect;

use super::{Card, Extent, Mark, Names, Plan, Scene, fit};

/// The most that the picture in the middle takes of the width of the screen.
const WIDTH_SHARE: f32 = 0.46;
const WIDTH_SHARE_PORTRAIT: f32 = 0.5;
const HEIGHT_SHARE: f32 = 0.52;
/// The height of the middle for its width: a taller window is shown smaller.
const TALLEST: f32 = 0.6;
/// The size and the opacity of a picture at each distance from the middle, in windows.
const SIZES: [f32; 5] = [1.0, 0.32, 0.16, 0.12, 0.1];
const OPACITIES: [f32; 5] = [1.0, 0.85, 0.55, 0.3, 0.0];
const FARTHEST: f32 = 4.0;
/// A window that goes round from one end to the other fades over this part of a step.
const SEAM: f32 = 0.5;
/// How close to the edge of the screen a card starts to fade.
const EDGE: f32 = 24.0;
/// The size of the wheel when it starts to appear.
const SMALLEST: f32 = 0.94;

/// Between a picture and the outline of its card.
pub const MAT: f32 = 6.0;
const GAP: f32 = 14.0;
const SMALL_ICON: f32 = 24.0;
const ICON: f32 = 32.0;
const SHEET_HEIGHT: f32 = 60.0;
const SHEET_PADDING: f32 = 14.0;
const SHEET_WIDTH: (f32, f32) = (200.0, 460.0);
const LINE: f32 = 20.0;

/// A window at its place around the wheel.
struct Spoke {
    window: usize,
    /// How many windows it is from the middle, to the right.
    offset: f32,
    picture: Extent,
    /// Its middle, from any common point.
    centre: f32,
    opacity: f32,
}

pub fn carousel(scene: &Scene<'_>) -> Plan {
    let middle = middle_of(scene);
    let content = middle.height + 2.0 * MAT + GAP + SHEET_HEIGHT;
    let line = f32::midpoint(scene.space.height - content, middle.height) + MAT;
    let sheet = sheet_of(scene, line + middle.height / 2.0 + MAT + GAP);
    let spokes = spokes(scene, middle);
    let shift = scene.space.width / 2.0 - turned_centre(&spokes);
    let cards = spokes
        .iter()
        .filter_map(|spoke| {
            let place = Rect::new(
                spoke.centre + shift - spoke.picture.width / 2.0,
                line - spoke.picture.height / 2.0,
                spoke.picture.width,
                spoke.picture.height,
            );
            card(scene, spoke, (place, sheet))
        })
        .collect();
    Plan {
        size: scene.space,
        cards,
        names: Names::Veil(sheet),
    }
}

/// The largest picture, which never changes for a screen: nothing jumps when the selection does.
fn middle_of(scene: &Scene<'_>) -> Extent {
    let share = if scene.is_portrait() {
        WIDTH_SHARE_PORTRAIT
    } else {
        WIDTH_SHARE
    };
    let width = scene.space.width * share;
    Extent {
        width,
        height: (width * TALLEST).min(scene.space.height * HEIGHT_SHARE),
    }
}

fn sheet_of(scene: &Scene<'_>, top: f32) -> Rect {
    let wanted = scene.caption + ICON + 3.0 * SHEET_PADDING;
    let width = wanted.clamp(SHEET_WIDTH.0, SHEET_WIDTH.1);
    Rect::new((scene.space.width - width) / 2.0, top, width, SHEET_HEIGHT)
}

/// The windows near enough to show, from left to right and one after the other.
fn spokes(scene: &Scene<'_>, middle: Extent) -> Vec<Spoke> {
    let count = scene.ratios.len();
    let growth = SMALLEST + (1.0 - SMALLEST) * scene.arrival;
    let mut spokes: Vec<Spoke> = (0..count)
        .map(|window| {
            let (offset, seam) = offset_of(window, count, (scene.selected, scene.turn));
            let size = growth * at_distance(&SIZES, offset);
            let room = Rect::new(0.0, 0.0, middle.width * size, middle.height * size);
            let picture = fit(scene.ratio(window), room);
            Spoke {
                window,
                offset,
                picture: Extent {
                    width: picture.width,
                    height: picture.height,
                },
                centre: 0.0,
                opacity: at_distance(&OPACITIES, offset) * seam,
            }
        })
        .filter(|spoke| spoke.offset.abs() < FARTHEST || spoke.window == scene.selected)
        .collect();
    spokes.sort_by(|one, other| one.offset.total_cmp(&other.offset));
    let mut left = 0.0;
    for spoke in &mut spokes {
        let width = spoke.picture.width + 2.0 * MAT;
        spoke.centre = left + width / 2.0;
        left += width + GAP;
    }
    spokes
}

/// How far a window is from the middle, and how visible it is while it goes round the back.
fn offset_of(window: usize, count: usize, (selected, turn): (usize, f32)) -> (f32, f32) {
    let straight = number(window) - number(selected) - turn;
    if count <= 2 {
        // Two windows have no back to go round: they rock.
        return (straight, 1.0);
    }
    // Between two places, so that no window at rest is there.
    let first = -number((count - 1) / 2) - SEAM;
    let along = (straight - first).rem_euclid(number(count));
    let to_seam = along.min(number(count) - along);
    (first + along, (to_seam / SEAM).min(1.0))
}

/// The point between two spokes that is in the middle of the screen.
fn turned_centre(spokes: &[Spoke]) -> f32 {
    let after = spokes.partition_point(|spoke| spoke.offset <= 0.0);
    let left = after.checked_sub(1).and_then(|index| spokes.get(index));
    match (left, spokes.get(after)) {
        (Some(left), Some(right)) => left.centre - left.offset * (right.centre - left.centre),
        // Past the last window, or before the first one.
        (Some(end), None) | (None, Some(end)) => end.centre - end.offset * end.picture.width,
        (None, None) => 0.0,
    }
}

/// `None` for a window that does not show. The selected one is always there, for its name.
fn card(scene: &Scene<'_>, spoke: &Spoke, (picture, sheet): (Rect, Rect)) -> Option<Card> {
    let area = picture.inset(-MAT);
    let to_edge = area.x.min(scene.space.width - area.right());
    // A picture cannot be cut by the edge of the screen: it fades before.
    let opacity = spoke.opacity * (to_edge / EDGE).clamp(0.0, 1.0);
    let is_selected = spoke.window == scene.selected;
    let is_visible = opacity > 0.0;
    if !is_visible && !is_selected {
        return None;
    }
    let card = Card {
        picture: is_visible.then_some(picture),
        mark: Mark::Frame,
        opacity,
        ..Card::new(spoke.window, if is_visible { area } else { sheet })
    };
    Some(if is_selected {
        named(card, sheet)
    } else {
        // The icon comes once the card has left the sheet.
        let icon_opacity = opacity * (2.0 * spoke.offset.abs() - 1.0).clamp(0.0, 1.0);
        Card {
            icon: (icon_opacity > 0.0).then(|| small_icon(area)),
            icon_opacity,
            ..card
        }
    })
}

fn small_icon(card: Rect) -> Rect {
    Rect::new(
        card.x + (card.width - SMALL_ICON) / 2.0,
        card.bottom() + GAP / 2.0,
        SMALL_ICON,
        SMALL_ICON,
    )
}

/// Adds the icon and the two lines of the sheet.
fn named(mut card: Card, sheet: Rect) -> Card {
    let inside = sheet.inset(SHEET_PADDING);
    let left = inside.x + ICON + SHEET_PADDING;
    let top = sheet.y + SHEET_HEIGHT / 2.0;
    let line = |y| Rect::new(left, y, inside.right() - left, LINE);
    card.icon = Some(Rect::new(inside.x, inside.y, ICON, ICON));
    card.title = Some(line(top - LINE));
    card.app = Some(line(top));
    card
}

/// Reads a table at a distance between two of its entries.
fn at_distance(table: &[f32; 5], offset: f32) -> f32 {
    let distance = offset.abs();
    let mut value = table[0];
    for (index, pair) in table.windows(2).enumerate() {
        let part = (distance - number(index)).clamp(0.0, 1.0);
        value += part * (pair[1] - pair[0]);
    }
    value
}

/// Nobody has more windows than this.
fn number(count: usize) -> f32 {
    f32::from(u16::try_from(count).unwrap_or(u16::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LANDSCAPE: Extent = Extent {
        width: 1920.0,
        height: 1080.0,
    };
    const PORTRAIT: Extent = Extent {
        width: 1080.0,
        height: 1920.0,
    };

    fn show(ratios: &[f32], space: Extent, (selected, turn): (usize, f32)) -> Plan {
        carousel(&Scene {
            ratios,
            selected,
            space,
            screens: &[],
            places: &[],
            turn,
            arrival: 1.0,
            caption: 240.0,
        })
    }

    fn picture(plan: &Plan, window: usize) -> Option<Rect> {
        plan.cards
            .iter()
            .find(|card| card.window == window)?
            .picture
    }

    fn middle(area: Rect) -> f32 {
        area.x + area.width / 2.0
    }

    #[test]
    fn the_selected_window_is_the_largest_and_in_the_middle() {
        for space in [LANDSCAPE, PORTRAIT] {
            for count in [1, 2, 3, 4, 40] {
                let ratios = vec![1.78; count];
                let plan = show(&ratios, space, (count - 1, 0.0));
                let Some(chosen) = picture(&plan, count - 1) else {
                    panic!("{count} windows, none selected");
                };
                assert!((middle(chosen) - space.width / 2.0).abs() < 0.1, "{count}");
                assert!(chosen.width <= space.width * 0.5 + 0.1);
                assert!(chosen.height <= space.height * HEIGHT_SHARE);
                let others = plan.cards.iter().filter(|card| card.window != count - 1);
                for picture in others.filter_map(|card| card.picture) {
                    assert!(picture.width < chosen.width);
                }
            }
        }
    }

    #[test]
    fn the_two_sides_are_symmetric() {
        let plan = show(&[1.78; 40], LANDSCAPE, (0, 0.0));
        for (right, left) in [(1, 39), (2, 38)] {
            let (Some(right), Some(left)) = (picture(&plan, right), picture(&plan, left)) else {
                panic!("two windows show on each side");
            };
            let sum = middle(right) + middle(left);
            assert!((sum - LANDSCAPE.width).abs() < 0.1, "{sum}");
            assert!((right.width - left.width).abs() < 0.1);
        }
    }

    #[test]
    fn nothing_overlaps_or_leaves_the_screen_while_it_turns() {
        let ratios = [1.78, 0.5, 2.4, 1.0, 1.78, 0.7, 1.3];
        for space in [LANDSCAPE, PORTRAIT] {
            for count in 1..=ratios.len() {
                for step in -20_i8..=20 {
                    let turn = f32::from(step) / 10.0;
                    let plan = show(&ratios[..count], space, (0, turn));
                    let shown = plan.cards.iter().filter(|card| card.picture.is_some());
                    let areas: Vec<Rect> = shown.map(|card| card.area).collect();
                    for pair in areas.windows(2) {
                        assert!(pair[0].right() < pair[1].x, "{count} {turn} {pair:?}");
                    }
                    for area in areas {
                        assert!(area.x >= 0.0 && area.right() <= space.width, "{turn}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_small_turn_moves_the_pictures_a_little() {
        for count in 2..=9 {
            let ratios = vec![1.6; count];
            for step in 0_i8..100 {
                let turn = f32::from(step) / 100.0;
                let before = show(&ratios, LANDSCAPE, (0, turn));
                let after = show(&ratios, LANDSCAPE, (0, turn + 0.01));
                for card in before.cards.iter().filter(|card| card.opacity > 0.1) {
                    let old = card.picture.map(middle);
                    let new = picture(&after, card.window).map(middle);
                    let moved = old.zip(new).map(|(old, new)| (old - new).abs());
                    assert!(moved.is_some_and(|moved| moved < 20.0), "{count} {turn}");
                }
            }
        }
    }

    #[test]
    fn every_window_shows_when_there_are_few() {
        for count in 1..=4 {
            let ratios = vec![1.0; count];
            let plan = show(&ratios, LANDSCAPE, (0, 0.0));
            assert_eq!(plan.cards.len(), count);
        }
    }
}
