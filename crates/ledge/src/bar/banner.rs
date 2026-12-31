//! The banner of a new notification, next to the clock pill. It never takes the focus.
// shortcut: it appears at once, make it grow from the pill once the bar can ask for frames.

use ledge_core::login_code::LoginCode;
use ledge_win::{
    Result,
    appbar::Edge,
    automation::{Assist, Frame},
    canvas::{Align, Rect, TextStyle},
    monitors::Monitor,
    surface::{Bounds, Button, Compositor, Input, Surface, SurfaceId},
};

use super::layout::beside;
use crate::{
    features::{Banner as Shown, Notice, Notifications},
    ui::{
        Attention, Control, Place, Point, Rows, Slot, TextRole, Theme, Ui, control_at,
        control_with_id, tree,
    },
};

const WIDTH: f32 = 360.0;
const HEIGHT: f32 = 88.0;
const RADIUS: f32 = 20.0;
const PADDING: f32 = 16.0;
const LINE: f32 = 20.0;
const BUTTON: f32 = 32.0;
const COPY_WIDTH: f32 = 96.0;
const CODE_SIZE: f32 = 28.0;
const FLOOR: f32 = 2.0;
const CLOSE_ICON: char = '\u{E711}';

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BannerAction {
    Open,
    CopyCode,
    Close,
}

pub struct Banner {
    surface: Surface,
    shown: Option<(Shown, Theme)>,
    controls: Vec<Control<BannerAction>>,
    pointer: Option<Point>,
    /// The bar refreshes after every input: the click is applied then.
    clicked: Option<BannerAction>,
    is_stale: bool,
}

impl Banner {
    pub fn open(compositor: &Compositor, monitor: &Monitor) -> Result<Self> {
        let hidden = Bounds {
            width: 1,
            height: 1,
            ..monitor.bounds
        };
        Ok(Self {
            surface: compositor.surface("Ledge notification", hidden, monitor.scale)?,
            shown: None,
            controls: Vec::new(),
            pointer: None,
            clicked: None,
            is_stale: false,
        })
    }

    pub fn id(&self) -> SurfaceId {
        self.surface.id()
    }

    pub fn handle(&mut self, input: Input) {
        let point = |x, y| Point::from_pixels(x, y, self.surface.scale());
        match input {
            Input::Move { x, y } => {
                self.pointer = Some(point(x, y));
                self.is_stale = true;
            }
            Input::Leave => {
                self.pointer = None;
                self.is_stale = true;
            }
            Input::Release {
                x,
                y,
                button: Button::Left,
            } => {
                self.click(control_at(&self.controls, point(x, y)));
            }
            Input::Assist(Assist::Use(id)) => self.click(control_with_id(&self.controls, id)),
            Input::Assist(Assist::Listen) => self.is_stale = true,
            _ => {}
        }
    }

    fn click(&mut self, control: Option<usize>) {
        self.clicked = control
            .and_then(|index| self.controls.get(index))
            .map(|control| control.action);
    }

    /// Shows the banner that is due next to `pill`, or hides the old one.
    pub fn refresh(
        &mut self,
        notifications: &Notifications,
        (pill, edge): (Bounds, Edge),
        monitor: &Monitor,
        theme: Theme,
    ) -> Result<()> {
        self.apply_click(notifications);
        let wanted = notifications.banner().map(|banner| (banner, theme));
        if wanted.is_none() {
            self.hide();
            return Ok(());
        }
        let is_first = self.shown.is_none();
        let news = wanted.as_ref().map(|(banner, _)| &banner.notice);
        let is_new = news != self.shown.as_ref().map(|(banner, _)| &banner.notice);
        let words = news.filter(|_| is_new).map(spoken);
        let is_held = self.pointer.is_some();
        if self.shown != wanted || self.is_stale {
            notifications.hold_banner(is_held);
            self.shown = wanted;
            self.surface
                .place(beside(pill, (WIDTH, HEIGHT), edge, monitor), monitor.scale)?;
            self.draw()?;
            self.is_stale = false;
        }
        if is_first {
            self.surface.set_visible(true);
        }
        if let Some(words) = words {
            self.surface.announce(&words);
        }
        Ok(())
    }

    pub fn hide(&mut self) {
        if self.shown.take().is_some() {
            self.surface.set_visible(false);
            self.pointer = None;
        }
    }

    fn apply_click(&mut self, notifications: &Notifications) {
        let (Some(action), Some((banner, _))) = (self.clicked.take(), &self.shown) else {
            return;
        };
        match action {
            BannerAction::Open => notifications.open(&banner.notice),
            BannerAction::CopyCode => notifications.copy_code(&banner.notice),
            BannerAction::Close => {}
        }
        notifications.close_banner();
    }

    fn draw(&mut self) -> Result<()> {
        let Some((banner, theme)) = &self.shown else {
            return Ok(());
        };
        let attention = Attention {
            pointer: self.pointer,
            ..Attention::default()
        };
        let controls = &mut self.controls;
        let mut heard = None;
        self.surface.draw(|canvas| {
            let area = Rect::new(0.0, 0.0, WIDTH, HEIGHT);
            canvas.fill(area, RADIUS, theme.background);
            canvas.stroke(area, RADIUS, 1.0, theme.border);
            let mut ui = Ui::new(canvas, *theme, attention);
            draw_banner(&mut ui, banner)?;
            *controls = ui.into_controls();
            heard = canvas.take_heard();
            Ok(())
        })?;
        let sheet = theme.glass(Rect::new(0.0, 0.0, WIDTH, HEIGHT));
        self.surface.set_glass(sheet, RADIUS)?;
        if let Some(heard) = heard {
            let place = Place::whole(self.surface.scale());
            let tree = tree(Frame::Notice, &self.controls, None, &heard, place);
            self.surface.publish(tree);
        }
        Ok(())
    }
}

/// What a screen reader says of a new notification.
fn spoken(notice: &Notice) -> String {
    let heading = notice.heading();
    match notice.body.lines().next() {
        Some(line) if notice.code.is_none() => format!("{heading}. {line}"),
        _ => heading,
    }
}

fn draw_banner(ui: &mut Ui<'_, '_, BannerAction>, banner: &Shown) -> Result<()> {
    let notice = &banner.notice;
    let inner = Rect::new(0.0, 0.0, WIDTH, HEIGHT).inset(PADDING);
    let reserved = PADDING + notice.code.as_ref().map_or(BUTTON, |_| COPY_WIDTH);
    ui.region(Slot {
        area: Rect::new(0.0, 0.0, WIDTH - reserved, HEIGHT),
        name: &notice.heading(),
        action: BannerAction::Open,
    });
    let text = Rect::new(inner.x, inner.y - 2.0, inner.width - reserved, LINE);
    ui.note(&notice.app_name, text, Align::Left)?;
    let below = Rect::new(
        text.x,
        text.bottom(),
        text.width,
        inner.bottom() - text.bottom(),
    );
    match &notice.code {
        Some(code) => draw_code(ui, code, below)?,
        None => draw_text(ui, notice, below)?,
    }
    let close = Slot {
        area: Rect::new(WIDTH - BUTTON - 8.0, 6.0, BUTTON, BUTTON),
        name: "Close",
        action: BannerAction::Close,
    };
    ui.icon_button(close, CLOSE_ICON)?;
    let left = (WIDTH - 2.0 * RADIUS) * banner.remaining;
    let floor = Rect::new(RADIUS, HEIGHT - FLOOR, left, FLOOR);
    ui.canvas.fill(floor, 0.0, ui.theme.accent);
    Ok(())
}

fn draw_text(ui: &Ui<'_, '_, BannerAction>, notice: &Notice, area: Rect) -> Result<()> {
    let mut lines = Rows::new(area, 0.0);
    ui.text(&notice.title, lines.row(LINE), TextRole::Strong)?;
    let first_line = notice.body.lines().next().unwrap_or_default();
    ui.text(first_line, lines.row(LINE), TextRole::Label)
}

fn draw_code(ui: &mut Ui<'_, '_, BannerAction>, code: &LoginCode, area: Rect) -> Result<()> {
    let style = TextStyle {
        size: CODE_SIZE,
        ..TextRole::Title.style(ui.theme.text, Align::Left)
    };
    // Not with `text`: other programs can read what a screen reader gets.
    let digits = ui.canvas.text_map(code.as_str(), area, &style)?;
    ui.canvas.draw_map(&digits, style.color);
    let left = WIDTH - PADDING - COPY_WIDTH;
    ui.main_button(Slot {
        area: Rect::new(left, HEIGHT - PADDING - BUTTON, COPY_WIDTH, BUTTON),
        name: "Copy code",
        action: BannerAction::CopyCode,
    })
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use ledge_win::notifications::{Toast, ToastId};

    use super::*;

    fn notice(title: &str, body: &str) -> Notice {
        Notice::from(Toast {
            id: ToastId(1),
            app_name: "Mail".to_owned(),
            app: None,
            title: title.to_owned(),
            body: body.to_owned(),
            time: SystemTime::UNIX_EPOCH,
        })
    }

    #[test]
    fn a_screen_reader_says_the_first_line() {
        let words = spoken(&notice("Ada", "Lunch?\nAt noon"));
        assert_eq!(words, "Mail: Ada. Lunch?");
    }

    #[test]
    fn a_login_code_is_not_said() {
        let words = spoken(&notice("482913", "Your verification code is 482913"));
        assert_eq!(words, "Mail: login code");
    }
}
