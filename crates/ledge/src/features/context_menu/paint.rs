//! Draws the rows of a menu and measures them.

use ledge_win::{
    Result,
    canvas::{Align, Canvas, Color, Image, Painter, Rect},
    explorer::EntryState,
};

use super::{
    level::{LINE, PADDING},
    rows::{Act, Entry, Picture, Row},
};
use crate::ui::{Slot, TextRole, Theme, Ui, draw_icon};

const MIN_WIDTH: f32 = 260.0;
const MAX_WIDTH: f32 = 340.0;
const ROW_HEIGHT: f32 = 32.0;
const SEPARATOR_HEIGHT: f32 = 9.0;
const PICTURE_LEFT: f32 = 10.0;
const PICTURE_SIZE: f32 = 16.0;
const TEXT_LEFT: f32 = 36.0;
const TEXT_RIGHT: f32 = 12.0;
const CHECK: char = '\u{E73E}';
const CHEVRON: char = '\u{E76C}';

/// Every row records one region, so that the index of a region is the one of its row.
pub fn draw_row(
    ui: &mut Ui<'_, '_, usize>,
    row: &Row,
    image: Option<&Image>,
    (index, area): (usize, Rect),
) -> Result<()> {
    let slot = |name| Slot {
        area,
        name,
        action: index,
    };
    match row {
        Row::Separator => {
            let line = Rect::new(
                area.x + PICTURE_LEFT,
                area.y + (area.height - LINE) / 2.0,
                area.width - 2.0 * PICTURE_LEFT,
                LINE,
            );
            ui.canvas.fill(line, 0.0, ui.theme.border);
            ui.region(slot("Separator"));
            Ok(())
        }
        Row::Entry(entry) => {
            draw_entry(ui.canvas, ui.theme, entry, area)?;
            draw_picture(ui.canvas, ui.theme, entry, (image, area))?;
            ui.region(slot(&entry.label.text));
            Ok(())
        }
    }
}

fn draw_entry(canvas: &Canvas, theme: Theme, entry: &Entry, area: Rect) -> Result<()> {
    let color = match entry.state {
        EntryState::Disabled => theme.faint,
        EntryState::Enabled | EntryState::Checked => theme.text,
    };
    let text = Rect::new(
        area.x + TEXT_LEFT,
        area.y,
        area.width - TEXT_LEFT - TEXT_RIGHT,
        area.height,
    );
    if matches!(entry.act, Act::Open(_)) {
        let chevron = Rect::new(
            text.right() - PICTURE_SIZE + PADDING,
            area.y,
            PICTURE_SIZE,
            area.height,
        );
        draw_icon(canvas, CHEVRON, chevron, theme.muted)?;
    }
    let mut room = text.width;
    if let Some(shortcut) = &entry.label.shortcut {
        let style = TextRole::Caption.style(theme.faint, Align::Right);
        canvas.text(shortcut, text, &style)?;
        room -= canvas.measure(shortcut, &style, text.width)?.width + TEXT_RIGHT;
    } else if matches!(entry.act, Act::Open(_)) {
        room -= PICTURE_SIZE;
    }
    let text = Rect::new(text.x, text.y, room.max(0.0), text.height);
    canvas.text(
        &entry.label.text,
        text,
        &TextRole::Label.style(color, Align::Left),
    )
}

fn draw_picture(
    canvas: &Canvas,
    theme: Theme,
    entry: &Entry,
    (image, area): (Option<&Image>, Rect),
) -> Result<()> {
    let place = Rect::new(
        area.x + PICTURE_LEFT,
        area.y + (area.height - PICTURE_SIZE) / 2.0,
        PICTURE_SIZE,
        PICTURE_SIZE,
    );
    if entry.state == EntryState::Checked {
        return draw_icon(canvas, CHECK, place, theme.text);
    }
    match (&entry.picture, image) {
        (Picture::Glyph(glyph), _) => draw_icon(canvas, *glyph, place, theme.text),
        (Picture::Danger(glyph), _) => draw_icon(canvas, *glyph, place, theme.danger),
        (Picture::Icon(_), Some(image)) => {
            canvas.image(image, place, 1.0);
            Ok(())
        }
        (Picture::Icon(_), None) | (Picture::None, _) => Ok(()),
    }
}

/// An icon that cannot be read leaves its place empty.
pub fn images_of(rows: &[Row], painter: &Painter) -> Vec<Option<Image>> {
    rows.iter()
        .map(|row| match row {
            Row::Entry(Entry {
                picture: Picture::Icon(icon),
                ..
            }) => painter.image(&icon.pixels, icon.width, icon.height).ok(),
            Row::Entry(_) | Row::Separator => None,
        })
        .collect()
}

pub fn areas_from(rows: &[Row], list: Rect) -> impl Iterator<Item = Rect> + '_ {
    rows.iter().scan(list.y, move |top, row| {
        let area = Rect::new(list.x, *top, list.width, row_height(row));
        *top = area.bottom();
        Some(area)
    })
}

const fn row_height(row: &Row) -> f32 {
    match row {
        Row::Entry(_) => ROW_HEIGHT,
        Row::Separator => SEPARATOR_HEIGHT,
    }
}

pub fn height_of(rows: &[Row]) -> f32 {
    rows.iter().map(row_height).sum()
}

pub fn width_of(rows: &[Row], painter: &Painter) -> Result<f32> {
    let style = TextRole::Label.style(Color::WHITE, Align::Left);
    let mut widest = MIN_WIDTH;
    for row in rows {
        let Row::Entry(entry) = row else {
            continue;
        };
        let measure = |text: &str| painter.measure(text, &style, MAX_WIDTH);
        let mut width = measure(&entry.label.text)?.width;
        if let Some(shortcut) = &entry.label.shortcut {
            width += measure(shortcut)?.width + TEXT_RIGHT;
        }
        widest = widest.max(width + TEXT_LEFT + TEXT_RIGHT + PICTURE_SIZE + 2.0 * PADDING);
    }
    Ok(widest.min(MAX_WIDTH))
}
