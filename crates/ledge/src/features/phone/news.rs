//! The pill of a phone notification that just came.

use std::time::{Duration, Instant};

use ledge_core::login_code;
use ledge_phone::{Alert, DeviceId, Event, EventKind, Notification};

use super::PHONE_ICON;
use crate::{
    bar::{LivePill, Picture},
    features::PanelKind,
};

const LIFETIME: Duration = Duration::from_secs(8);
const WIDTH: f32 = 240.0;

pub struct News {
    device: DeviceId,
    /// How the phone calls the notification. Never show it.
    id: String,
    /// Safe to show on one line: `ledge-phone` cleans what a phone sends.
    title: String,
    until: Instant,
}

impl News {
    /// Takes what an event brings to the pill, or takes away from it.
    pub fn follow(news: &mut Option<Self>, event: &Event, now: Instant) {
        let device = &event.device;
        match &event.kind {
            EventKind::Notification(latest) if latest.alert == Alert::New => {
                *news = Some(Self {
                    device: device.clone(),
                    id: latest.id.as_str().to_owned(),
                    title: title_of(latest),
                    until: now + LIFETIME,
                });
            }
            EventKind::NotificationRemoved(id) => {
                news.take_if(|news| news.device == *device && news.id == id.as_str());
            }
            EventKind::Disconnected => {
                news.take_if(|news| news.device == *device);
            }
            _ => {}
        }
    }

    /// `None` once its time is over.
    pub fn pill(&self, now: Instant) -> Option<(LivePill, Instant)> {
        (now < self.until).then(|| {
            let pill = LivePill {
                panel: PanelKind::Phone,
                subject: "New on the phone",
                picture: Picture::Glyph(PHONE_ICON),
                title: self.title.clone(),
                progress: None,
                width: WIDTH,
            };
            (pill, self.until)
        })
    }
}

/// The sender, or the app when the notification has no title. Screen readers say it, and any program
/// can read what they say: a login code is not shown there.
fn title_of(notification: &Notification) -> String {
    let title = &notification.title;
    if title.is_empty() || login_code::extract(title).is_some() {
        notification.application.clone()
    } else {
        title.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(digit: char) -> serde_json::Result<DeviceId> {
        serde_json::from_value(digit.to_string().repeat(32).into())
    }

    #[test]
    fn the_pill_leaves_after_a_while_or_with_its_phone() -> serde_json::Result<()> {
        let now = Instant::now();
        let mut news = Some(News {
            device: device('a')?,
            id: "1".to_owned(),
            title: "Ada".to_owned(),
            until: now + LIFETIME,
        });
        let title = |shown: &Option<News>, at| Some(shown.as_ref()?.pill(at)?.0.title);
        assert_eq!(title(&news, now).as_deref(), Some("Ada"));
        assert_eq!(title(&news, now + LIFETIME), None);
        let gone = |device| Event {
            device,
            kind: EventKind::Disconnected,
        };
        News::follow(&mut news, &gone(device('b')?), now);
        assert!(news.is_some());
        News::follow(&mut news, &gone(device('a')?), now);
        assert!(news.is_none());
        Ok(())
    }
}
