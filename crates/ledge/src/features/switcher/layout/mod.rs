//! Where each style of Alt+Tab puts the windows. Lengths are in the units of a view.

mod atlas;
mod carousel;
mod lists;

use std::ops::Range;

use ledge_core::settings::AltTabStyle;
use ledge_win::canvas::Rect;

pub use carousel::MAT;

const PADDING: f32 = 16.0;
const GAP: f32 = 16.0;
const LINE: f32 = 24.0;
/// Between the switcher and the edges of the screen.
const MARGIN: f32 = 32.0;

/// Shelf.
const SHELF_WIDTH: f32 = 1600.0;
const SHELF_WIDTH_PORTRAIT: f32 = 1000.0;
const SHELF_PICTURE: f32 = 150.0;
const SHELF_SELECTED: f32 = 190.0;
const SHELF_CARD_MIN: f32 = 120.0;
const SHELF_CARD_MAX: f32 = 340.0;
const SHELF_ROWS: usize = 2;
const FLOOR_GAP: f32 = 8.0;

/// What the layouts need to know.
pub struct Scene<'a> {
    /// Width for one unit of height, for each window from front to back.
    pub ratios: &'a [f32],
    pub selected: usize,
    /// The screen that shows the switcher.
    pub space: Extent,
    /// The screens and the windows at their place, all in the same units.
    pub screens: &'a [Rect],
    pub places: &'a [Rect],
    /// How far the carousel is past the selected window, in windows.
    pub turn: f32,
    /// How much of the carousel has arrived, from 0 to 1.
    pub arrival: f32,
    /// The width of the names of the selected window.
    pub caption: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Extent {
    pub width: f32,
    pub height: f32,
}

/// How a window shows that it is selected, besides its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// The card is filled.
    Fill,
    /// The picture has an outline, and the others are dimmed.
    Outline,
    /// The line that the picture stands on.
    Floor,
    /// The picture is a card of its own, with an outline.
    Frame,
}

/// One window in the switcher.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    /// The position of the window in the list.
    pub window: usize,
    /// A click there goes to the window.
    pub area: Rect,
    pub picture: Option<Rect>,
    pub icon: Option<Rect>,
    pub title: Option<Rect>,
    /// The name of the app, under the title.
    pub app: Option<Rect>,
    pub mark: Mark,
    /// Of the picture and its frame.
    pub opacity: f32,
    pub icon_opacity: f32,
}

impl Card {
    const fn new(window: usize, area: Rect) -> Self {
        Self {
            window,
            area,
            picture: None,
            icon: None,
            title: None,
            app: None,
            mark: Mark::Fill,
            opacity: 1.0,
            icon_opacity: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Plan {
    pub size: Extent,
    /// The last one is in front.
    pub cards: Vec<Card>,
    pub names: Names,
}

/// Where the name of the selected window is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Names {
    OnCards,
    /// Its title, on a line of its own.
    Headline(Rect),
    /// On the only part that has a sheet under it.
    Sheet(Rect),
}

impl Plan {
    /// The part that has a sheet under it.
    pub fn ground(&self) -> Rect {
        match self.names {
            Names::Sheet(sheet) => sheet,
            Names::OnCards | Names::Headline(_) => {
                Rect::new(0.0, 0.0, self.size.width, self.size.height)
            }
        }
    }
}

/// `None` for the switcher of Windows.
pub fn plan(style: AltTabStyle, scene: &Scene<'_>) -> Option<Plan> {
    Some(match style {
        AltTabStyle::Carousel => carousel::carousel(scene),
        AltTabStyle::Shelf => shelf(scene),
        AltTabStyle::Index => lists::index(scene),
        AltTabStyle::Atlas => atlas::atlas(scene),
        AltTabStyle::Pair => lists::pair(scene),
        AltTabStyle::Column => lists::column(scene),
        AltTabStyle::Glyph => lists::glyph(scene),
        AltTabStyle::Windows => return None,
    })
}

impl Scene<'_> {
    fn is_portrait(&self) -> bool {
        self.space.height > self.space.width
    }

    fn ratio(&self, window: usize) -> f32 {
        self.ratios.get(window).copied().unwrap_or(1.0)
    }
}

/// Pictures that stand on a common line, the selected one taller.
fn shelf(scene: &Scene<'_>) -> Plan {
    let most = if scene.is_portrait() {
        SHELF_WIDTH_PORTRAIT
    } else {
        SHELF_WIDTH
    };
    let limit = most.min(scene.space.width - 2.0 * MARGIN) - 2.0 * PADDING;
    let widths: Vec<f32> = scene
        .ratios
        .iter()
        .map(|ratio| (ratio * SHELF_SELECTED).clamp(SHELF_CARD_MIN, SHELF_CARD_MAX))
        .collect();
    let rows = wrap(&widths, limit);
    let current = rows
        .iter()
        .position(|row| row.contains(&scene.selected))
        .unwrap_or(0);
    let shown = visible(rows.len(), SHELF_ROWS, current);
    let row_width = |row: &Range<usize>| -> f32 {
        let cards = widths[row.clone()].iter().map(|width| width + GAP);
        cards.sum::<f32>() - GAP
    };
    // The widest of all the rows, so that the switcher keeps its width.
    let width = rows.iter().map(row_width).fold(0.0, f32::max);
    let mut cards = Vec::new();
    let mut top = PADDING;
    for row in &rows[shown] {
        let mut left = PADDING + (width - row_width(row)) / 2.0;
        for window in row.clone() {
            cards.push(shelf_card(scene, window, (left, top), widths[window]));
            left += widths[window] + GAP;
        }
        top += SHELF_SELECTED + FLOOR_GAP + LINE + GAP;
    }
    Plan {
        size: Extent {
            width: width + 2.0 * PADDING,
            height: top - GAP + PADDING,
        },
        cards,
        names: Names::OnCards,
    }
}

fn shelf_card(scene: &Scene<'_>, window: usize, (left, top): (f32, f32), width: f32) -> Card {
    let height = if window == scene.selected {
        SHELF_SELECTED
    } else {
        SHELF_PICTURE
    };
    let room = Rect::new(left, top + SHELF_SELECTED - height, width, height);
    let picture = fit(scene.ratio(window), room);
    let area = Rect::new(left, top, width, SHELF_SELECTED + FLOOR_GAP + LINE);
    let title = Rect::new(left, top + SHELF_SELECTED + FLOOR_GAP, width, LINE);
    Card {
        // It stands on the line, whatever its shape.
        picture: Some(Rect::new(
            picture.x,
            room.bottom() - picture.height,
            picture.width,
            picture.height,
        )),
        title: Some(title),
        mark: Mark::Floor,
        ..Card::new(window, area)
    }
}

/// Cuts a list into rows no wider than `limit`. A row has at least one card.
fn wrap(widths: &[f32], limit: f32) -> Vec<Range<usize>> {
    let mut rows = Vec::new();
    let (mut start, mut used) = (0, 0.0);
    for (index, width) in widths.iter().enumerate() {
        if index > start && used + width > limit {
            rows.push(start..index);
            (start, used) = (index, 0.0);
        }
        used += width + GAP;
    }
    rows.push(start..widths.len());
    rows
}

/// The part of a list to show, so that the selected item is in it.
fn visible(count: usize, room: usize, selected: usize) -> Range<usize> {
    let start = (selected + 1).saturating_sub(room);
    start..(start + room).min(count)
}

/// How many items of a length fit in a row or a column: at least one.
fn fitting(count: usize, item: f32, space: f32) -> usize {
    let lengths = std::iter::successors(Some(item), |length| Some(length + item));
    let fits = lengths.take(count).take_while(|length| *length <= space);
    fits.count().max(1)
}

/// The largest rectangle of a shape in the middle of another one.
fn fit(ratio: f32, room: Rect) -> Rect {
    let width = room.width.min(room.height * ratio);
    let height = room.height.min(room.width / ratio.max(f32::EPSILON));
    Rect::new(
        room.x + (room.width - width) / 2.0,
        room.y + (room.height - height) / 2.0,
        width,
        height,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Extent = Extent {
        width: 1920.0,
        height: 1080.0,
    };

    const SCREENS: [Rect; 1] = [Rect::new(0.0, 0.0, 1920.0, 1080.0)];

    fn scene<'a>(ratios: &'a [f32], places: &'a [Rect], selected: usize) -> Scene<'a> {
        Scene {
            ratios,
            selected,
            space: SCREEN,
            screens: &SCREENS,
            places,
            turn: 0.0,
            arrival: 1.0,
            caption: 240.0,
        }
    }

    #[test]
    fn every_style_shows_the_selected_window_inside_its_bounds() {
        let ratios = [1.6; 40];
        let places = [Rect::new(100.0, 100.0, 800.0, 500.0); 40];
        for &style in AltTabStyle::ALL {
            for selected in [0, 1, 20, 39] {
                let Some(plan) = plan(style, &scene(&ratios, &places, selected)) else {
                    assert_eq!(style, AltTabStyle::Windows);
                    continue;
                };
                let is_shown = plan.cards.iter().any(|card| card.window == selected);
                assert!(is_shown, "{style:?} {selected}");
                assert!(plan.size.width <= SCREEN.width, "{style:?}");
                assert!(plan.size.height <= SCREEN.height, "{style:?}");
                for card in &plan.cards {
                    assert!(card.area.right() <= plan.size.width, "{style:?} {card:?}");
                    assert!(card.area.bottom() <= plan.size.height, "{style:?} {card:?}");
                }
            }
        }
    }

    #[test]
    fn a_row_ends_before_it_is_too_wide() {
        assert_eq!(wrap(&[100.0, 100.0, 100.0], 220.0), [0..2, 2..3]);
        assert_eq!(wrap(&[500.0, 10.0], 100.0), [0..1, 1..2]);
    }

    #[test]
    fn a_long_list_follows_the_selection() {
        assert_eq!(visible(3, 5, 2), 0..3);
        assert_eq!(visible(10, 4, 3), 0..4);
        assert_eq!(visible(10, 4, 9), 6..10);
    }

    #[test]
    fn a_picture_keeps_its_shape() {
        let room = Rect::new(0.0, 0.0, 200.0, 100.0);
        assert_eq!(fit(1.0, room), Rect::new(50.0, 0.0, 100.0, 100.0));
        assert_eq!(fit(4.0, room), Rect::new(0.0, 25.0, 200.0, 50.0));
    }
}
