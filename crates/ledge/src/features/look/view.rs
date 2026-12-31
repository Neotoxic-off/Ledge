//! The look panel: every choice shows at once on the bar and on this panel.

use std::rc::Rc;

use ledge_core::{
    accent::Accent,
    settings::{Look, Opacity, Panel},
    spring::Motion,
    style::Style,
};
use ledge_win::{
    Result,
    canvas::{Align, Rect},
    surface::{Key, KeyPress},
};

use super::{
    Gallery, Looks,
    draw::{
        GAP, STYLE_ROW, draw_accents, draw_gallery, draw_motions, draw_opacity, draw_picture,
        draw_styles, draw_target, halves,
    },
};
use crate::{
    panel::{PanelSize, Response, View},
    preferences::Preferences,
    ui::{Gesture, Rows, Scroll, Slot, TextRole, Ui},
};

const WIDTH: f32 = 400.0;
const PADDING: f32 = 16.0;
const TITLE: f32 = 28.0;
const STYLES_HEIGHT: f32 = 7.0 * (STYLE_ROW + GAP);
const CAPTION: f32 = 24.0;
const SWATCH: f32 = 32.0;
const CHOICE_ROW: f32 = 40.0;
const SECTION: f32 = 10.0;
const MAIN_BUTTON: f32 = 44.0;
/// One notch of the wheel, in percent of opacity.
const OPACITY_STEP: f32 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookAction {
    PreviousTarget,
    NextTarget,
    Style(Style),
    Accent(Accent),
    Motion(Motion),
    Opacity,
    ChoosePicture,
    RemovePicture,
    OpenGallery,
    CloseGallery,
    /// The position of a style in the gallery.
    Gallery(usize),
    Keep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Look,
    Gallery,
}

pub struct LookView {
    preferences: Rc<Preferences>,
    looks: Rc<Looks>,
    /// The look before the panel opened, which Escape brings back.
    original: Look,
    /// The panel that gets the style; `None` for all of them and the bar.
    target: Option<Panel>,
    page: Page,
    scroll: Scroll,
    seen: u64,
}

impl LookView {
    pub fn new(preferences: Rc<Preferences>, looks: Rc<Looks>) -> Self {
        let original = preferences.get().look.clone();
        Self {
            preferences,
            seen: looks.revision.get(),
            looks,
            original,
            target: None,
            page: Page::Look,
            scroll: Scroll::default(),
        }
    }

    fn change(&self, change: impl FnOnce(&mut Look)) -> Response {
        self.preferences
            .change(|settings| change(&mut settings.look));
        Response::Redraw
    }

    fn change_opacity(&self, gesture: Gesture) -> Response {
        let current = opacity_fraction(self.preferences.get().look.panel_opacity);
        let fraction = match gesture {
            Gesture::Slide(fraction) => fraction,
            Gesture::Step(steps) => current + steps * OPACITY_STEP / opacity_range(),
            _ => return Response::Ignored,
        };
        self.change(|look| look.panel_opacity = opacity_at(fraction))
    }

    fn click(&mut self, action: LookAction) -> Response {
        match action {
            LookAction::Style(style) => self.change(|look| look.choose(self.target, style)),
            LookAction::Accent(accent) => self.change(|look| look.accent = accent),
            LookAction::Motion(motion) => self.change(|look| look.motion = motion),
            LookAction::RemovePicture => self.change(|look| look.picture = None),
            LookAction::Gallery(index) => self.use_gallery_style(index),
            LookAction::ChoosePicture => {
                self.looks.choose_picture();
                Response::Ignored
            }
            LookAction::PreviousTarget => self.aim(previous_target(self.target)),
            LookAction::NextTarget => self.aim(next_target(self.target)),
            LookAction::OpenGallery => {
                self.looks.open_gallery();
                self.turn_to(Page::Gallery)
            }
            LookAction::CloseGallery => self.turn_to(Page::Look),
            LookAction::Keep => Response::Close,
            LookAction::Opacity => Response::Ignored,
        }
    }

    const fn aim(&mut self, target: Option<Panel>) -> Response {
        self.target = target;
        Response::Redraw
    }

    const fn turn_to(&mut self, page: Page) -> Response {
        self.page = page;
        Response::Redraw
    }

    fn use_gallery_style(&self, index: usize) -> Response {
        let Gallery::Ready(styles) = self.looks.gallery() else {
            return Response::Ignored;
        };
        let Some(style) = styles.get(index) else {
            return Response::Ignored;
        };
        self.change(|look| look.gallery_style = Some(style.clone()))
    }

    fn draw_look(&self, ui: &mut Ui<'_, '_, LookAction>, rows: &mut Rows) -> Result<()> {
        let look = self.preferences.get().look.clone();
        draw_target(ui, rows.row(CHOICE_ROW), self.target)?;
        draw_styles(ui, rows.row(STYLES_HEIGHT), &look, self.target)?;
        rows.row(SECTION);
        let colour = format!("Colour: {}", look.accent.label());
        ui.note(&colour, rows.row(CAPTION), Align::Left)?;
        draw_accents(ui, rows.row(SWATCH), &look);
        rows.row(SECTION);
        ui.note("Animations", rows.row(CAPTION), Align::Left)?;
        draw_motions(ui, rows.row(CHOICE_ROW), look.motion)?;
        rows.row(SECTION);
        draw_opacity(ui, rows.row(CHOICE_ROW), look.panel_opacity)?;
        rows.row(SECTION);
        draw_picture(ui, rows.row(CHOICE_ROW), look.picture.is_some())
    }

    fn draw_gallery(&mut self, ui: &mut Ui<'_, '_, LookAction>, area: Rect) -> Result<()> {
        let styles = match self.looks.gallery() {
            Gallery::Ready(styles) if !styles.is_empty() => styles,
            Gallery::Ready(_) => return ui.paragraph("The gallery is empty.", area),
            Gallery::Closed | Gallery::Loading => {
                return ui.paragraph("Looking for new styles...", area);
            }
            Gallery::Unreachable => {
                let reason = "The gallery cannot be read now. The styles you already use still work. Close this page and open it again to retry.";
                return ui.paragraph(reason, area);
            }
        };
        let look = self.preferences.get().look.clone();
        let height = styles.iter().map(|_| STYLE_ROW + GAP).sum();
        ui.scrolled(area, height, &mut self.scroll, |ui, area| {
            draw_gallery(ui, area, &styles, &look)
        })
    }
}

impl View for LookView {
    type Action = LookAction;

    fn name(&self) -> &'static str {
        "Ledge look"
    }

    fn size(&self) -> PanelSize {
        let choices = 2.0 * CAPTION + SWATCH + 4.0 * CHOICE_ROW + 5.0 * SECTION;
        PanelSize {
            width: WIDTH,
            height: 2.0 * PADDING + TITLE + STYLES_HEIGHT + choices + MAIN_BUTTON,
        }
    }

    fn draw(&mut self, ui: &mut Ui<'_, '_, LookAction>) -> Result<()> {
        let area = self.size().area().inset(PADDING);
        let mut rows = Rows::new(area, 0.0);
        let (title, other, action) = match self.page {
            Page::Look => ("Look", "More styles", LookAction::OpenGallery),
            Page::Gallery => ("More styles", "Back", LookAction::CloseGallery),
        };
        ui.text(title, rows.row(TITLE), TextRole::BodyStrong)?;
        match self.page {
            Page::Look => self.draw_look(ui, &mut rows)?,
            Page::Gallery => {
                let height = area.height - TITLE - SECTION - MAIN_BUTTON;
                self.draw_gallery(ui, rows.row(height))?;
            }
        }
        rows.row(SECTION);
        let [left, right] = halves(rows.row(MAIN_BUTTON));
        ui.button(Slot {
            area: left,
            name: other,
            action,
        })?;
        ui.main_button(Slot {
            area: right,
            name: "Keep this look",
            action: LookAction::Keep,
        })
    }

    fn act(&mut self, action: LookAction, gesture: Gesture) -> Response {
        match (action, gesture) {
            (LookAction::Opacity, _) => self.change_opacity(gesture),
            (_, Gesture::Click) => self.click(action),
            _ => Response::Ignored,
        }
    }

    fn press_key(&mut self, press: KeyPress) -> Response {
        if press.key != Key::Escape {
            return Response::Ignored;
        }
        let original = self.original.clone();
        self.change(|look| *look = original);
        Response::Close
    }

    fn refresh(&mut self) -> bool {
        let latest = self.looks.revision.get();
        std::mem::replace(&mut self.seen, latest) != latest
    }
}

/// Everywhere comes first, then the panels, in a circle.
fn next_target(target: Option<Panel>) -> Option<Panel> {
    let Some(current) = target else {
        return Panel::ALL.first().copied();
    };
    let mut others = Panel::ALL.iter().skip_while(|&&panel| panel != current);
    others.nth(1).copied()
}

fn previous_target(target: Option<Panel>) -> Option<Panel> {
    let Some(current) = target else {
        return Panel::ALL.last().copied();
    };
    let before = Panel::ALL.iter().take_while(|&&panel| panel != current);
    before.last().copied()
}

fn opacity_range() -> f32 {
    f32::from(Opacity::OPAQUE.percent() - Opacity::MIN.percent())
}

/// The place of an opacity between the lowest and the highest one.
pub fn opacity_fraction(opacity: Opacity) -> f32 {
    f32::from(opacity.percent() - Opacity::MIN.percent()) / opacity_range()
}

/// The nearest whole percentage.
fn opacity_at(fraction: f32) -> Opacity {
    (Opacity::MIN.percent()..=Opacity::OPAQUE.percent())
        .map(Opacity::clamped)
        .min_by(|a, b| {
            let distance = |opacity: Opacity| (opacity_fraction(opacity) - fraction).abs();
            distance(*a).total_cmp(&distance(*b))
        })
        .unwrap_or(Opacity::OPAQUE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_targets_go_round() {
        let mut target = None;
        for _ in 0..=Panel::ALL.len() {
            let next = next_target(target);
            assert_eq!(previous_target(next), target);
            target = next;
        }
        assert_eq!(target, None);
    }

    #[test]
    fn opacity_survives_the_slider() {
        for percent in Opacity::MIN.percent()..=Opacity::OPAQUE.percent() {
            let opacity = Opacity::clamped(percent);
            assert_eq!(opacity_at(opacity_fraction(opacity)), opacity);
        }
        assert_eq!(opacity_at(-3.0), Opacity::MIN);
        assert_eq!(opacity_at(9.0), Opacity::OPAQUE);
    }
}
