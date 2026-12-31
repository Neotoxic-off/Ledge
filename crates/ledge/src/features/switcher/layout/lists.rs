//! The styles that line the windows up: Index, Pair, Column and Glyph.

use ledge_win::canvas::Rect;

use super::{Card, Extent, GAP, LINE, MARGIN, Names, PADDING, Plan, Scene, fit, fitting, visible};

const INNER: f32 = 8.0;
const ICON: f32 = 20.0;

const INDEX_LIST: f32 = 360.0;
const INDEX_ROW: f32 = 40.0;
const PREVIEW: Extent = Extent {
    width: 720.0,
    height: 450.0,
};
const INDEX_ROWS_PORTRAIT: usize = 10;

const PAIR_WIDTH: f32 = 560.0;
const PAIR_HEIGHT: f32 = 315.0;
const PAIR_ICON: f32 = 32.0;
const PAIR_CELL: f32 = 48.0;

const COLUMN_WIDTH: f32 = 480.0;
const COLUMN_PICTURE: Extent = Extent {
    width: 160.0,
    height: 90.0,
};

const GLYPH_ICON: f32 = 48.0;
const GLYPH_CELL: f32 = 64.0;
const GLYPH_MIN: f32 = 480.0;
const GLYPH_LINE: f32 = 32.0;

/// A list of titles and one large picture: beside it, or above it on a portrait screen.
pub(super) fn index(scene: &Scene<'_>) -> Plan {
    let count = scene.ratios.len();
    let (preview, list, size) = if scene.is_portrait() {
        let rows = count.min(INDEX_ROWS_PORTRAIT);
        let height = span(rows, INDEX_ROW);
        let top = PADDING + PREVIEW.height + GAP;
        (
            Rect::new(PADDING, PADDING, PREVIEW.width, PREVIEW.height),
            Rect::new(PADDING, top, PREVIEW.width, height),
            Extent {
                width: PREVIEW.width + 2.0 * PADDING,
                height: top + height + PADDING,
            },
        )
    } else {
        let left = PADDING + INDEX_LIST + GAP;
        (
            Rect::new(left, PADDING, PREVIEW.width, PREVIEW.height),
            Rect::new(PADDING, PADDING, INDEX_LIST, PREVIEW.height),
            Extent {
                width: left + PREVIEW.width + PADDING,
                height: PREVIEW.height + 2.0 * PADDING,
            },
        )
    };
    let room = fitting(count, INDEX_ROW, list.height);
    let mut top = list.y;
    let cards = visible(count, room, scene.selected).map(|window| {
        let row = Rect::new(list.x, top, list.width, INDEX_ROW);
        top += INDEX_ROW;
        let is_selected = window == scene.selected;
        Card {
            picture: is_selected.then(|| fit(scene.ratio(window), preview)),
            ..titled(window, row)
        }
    });
    Plan {
        size,
        cards: cards.collect(),
        names: Names::OnCards,
    }
}

/// The current window and the one to go to, with the others as icons.
pub(super) fn pair(scene: &Scene<'_>) -> Plan {
    let other = if scene.selected == 0 {
        1
    } else {
        scene.selected
    };
    let step = if scene.is_portrait() {
        (0.0, PAIR_HEIGHT + INNER + LINE + GAP)
    } else {
        (PAIR_WIDTH + INNER, 0.0)
    };
    let pictured = [(0, (0.0, 0.0)), (other, step)];
    let mut cards: Vec<Card> = pictured
        .into_iter()
        .filter(|(window, _)| *window < scene.ratios.len())
        .map(|(window, (across, down))| {
            let room = Rect::new(PADDING + across, PADDING + down, PAIR_WIDTH, PAIR_HEIGHT);
            let title = Rect::new(room.x, room.bottom() + INNER, room.width, LINE);
            let area = Rect::new(room.x, room.y, room.width, PAIR_HEIGHT + INNER + LINE);
            Card {
                picture: Some(fit(scene.ratio(window), room)),
                title: Some(title),
                ..Card::new(window, area)
            }
        })
        .collect();
    let width = step.0 + PAIR_WIDTH;
    let top = PADDING + step.1 + PAIR_HEIGHT + INNER + LINE + INNER;
    cards.extend(other_icons(
        scene,
        other,
        Rect::new(PADDING, top, width, PAIR_CELL),
    ));
    Plan {
        size: Extent {
            width: width + 2.0 * PADDING,
            height: top + PAIR_CELL + PADDING,
        },
        cards,
        names: Names::OnCards,
    }
}

/// The windows that have no picture, on one line.
fn other_icons(scene: &Scene<'_>, pictured: usize, line: Rect) -> Vec<Card> {
    let others: Vec<usize> = (0..scene.ratios.len())
        .filter(|window| *window != 0 && *window != pictured)
        .collect();
    // shortcut: icons past the width are left out, scroll them when someone needs more than 20.
    let shown = fitting(others.len(), PAIR_CELL, line.width);
    let mut left = line.x;
    let icons = others.into_iter().take(shown).map(|window| {
        let cell = Rect::new(left, line.y, PAIR_CELL, PAIR_CELL);
        left += PAIR_CELL;
        icon_card(window, cell, PAIR_ICON)
    });
    icons.collect()
}

/// One list from top to bottom, each window with its picture.
pub(super) fn column(scene: &Scene<'_>) -> Plan {
    let row_height = COLUMN_PICTURE.height + 2.0 * INNER;
    let space = scene.space.height - 2.0 * (MARGIN + PADDING);
    let room = fitting(scene.ratios.len(), row_height, space);
    let mut top = PADDING;
    let cards: Vec<Card> = visible(scene.ratios.len(), room, scene.selected)
        .map(|window| {
            let row = Rect::new(PADDING, top, COLUMN_WIDTH - 2.0 * PADDING, row_height);
            top += row_height;
            let picture = Rect::new(
                row.x + INNER,
                row.y + INNER,
                COLUMN_PICTURE.width,
                COLUMN_PICTURE.height,
            );
            let left = picture.right() + GAP;
            let width = row.right() - INNER - left;
            let middle = row.y + row.height / 2.0;
            Card {
                picture: Some(fit(scene.ratio(window), picture)),
                title: Some(Rect::new(left, middle - LINE, width, LINE)),
                app: Some(Rect::new(left, middle, width, LINE)),
                ..Card::new(window, row)
            }
        })
        .collect();
    Plan {
        size: Extent {
            width: COLUMN_WIDTH,
            height: top + PADDING,
        },
        cards,
        names: Names::OnCards,
    }
}

/// One line of icons above the title of the selected window.
pub(super) fn glyph(scene: &Scene<'_>) -> Plan {
    let count = scene.ratios.len();
    let space = scene.space.width - 2.0 * (MARGIN + PADDING);
    let shown = visible(count, fitting(count, GLYPH_CELL, space), scene.selected);
    let icons = span(shown.len(), GLYPH_CELL);
    let width = icons.max(GLYPH_MIN.min(space));
    let mut left = PADDING + (width - icons) / 2.0;
    let cards = shown.map(|window| {
        let cell = Rect::new(left, PADDING, GLYPH_CELL, GLYPH_CELL);
        left += GLYPH_CELL;
        icon_card(window, cell, GLYPH_ICON)
    });
    let cards = cards.collect();
    let title = PADDING + GLYPH_CELL + INNER;
    Plan {
        size: Extent {
            width: width + 2.0 * PADDING,
            height: title + GLYPH_LINE + PADDING,
        },
        cards,
        names: Names::Headline(Rect::new(PADDING, title, width, GLYPH_LINE)),
    }
}

/// A row with an icon and a title.
fn titled(window: usize, row: Rect) -> Card {
    let icon = Rect::new(row.x + INNER, row.y + (row.height - ICON) / 2.0, ICON, ICON);
    let left = icon.right() + INNER;
    Card {
        icon: Some(icon),
        title: Some(Rect::new(
            left,
            row.y,
            row.right() - INNER - left,
            row.height,
        )),
        ..Card::new(window, row)
    }
}

fn icon_card(window: usize, cell: Rect, size: f32) -> Card {
    let inset = (cell.width - size) / 2.0;
    Card {
        icon: Some(cell.inset(inset)),
        ..Card::new(window, cell)
    }
}

fn span(count: usize, item: f32) -> f32 {
    std::iter::repeat_n(item, count).sum()
}
