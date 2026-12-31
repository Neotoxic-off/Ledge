//! An icon hops while its app starts.

use std::time::{Duration, Instant};

use crate::desktop::AppKey;

const HOP: Duration = Duration::from_millis(480);
const HEIGHT: f32 = 14.0;
/// An app that shows no window stops hopping after this many hops.
const MOST_HOPS: u32 = 12;

struct Hop {
    app: AppKey,
    start: Instant,
    end: Instant,
}

#[derive(Default)]
pub struct Hops(Vec<Hop>);

impl Hops {
    pub fn start(&mut self, app: AppKey, start: Instant) {
        self.0.retain(|hop| hop.app != app);
        let end = start + HOP * MOST_HOPS;
        self.0.push(Hop { app, start, end });
    }

    /// The apps that have started finish their last hop. `has_started` tells which ones.
    pub fn update(&mut self, now: Instant, has_started: impl Fn(&AppKey) -> bool) {
        for hop in &mut self.0 {
            if has_started(&hop.app) {
                let landing = (1..=MOST_HOPS).map(|count| hop.start + HOP * count);
                let next = landing.into_iter().find(|landing| *landing >= now);
                hop.end = next.unwrap_or(now).min(hop.end);
            }
        }
        self.0.retain(|hop| now < hop.end);
    }

    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// How high the icon of an app is.
    pub fn height(&self, app: &AppKey, now: Instant) -> f32 {
        let hop = self.0.iter().find(|hop| hop.app == *app);
        hop.map_or(0.0, |hop| {
            let elapsed = now.saturating_duration_since(hop.start);
            let part = (elapsed.as_secs_f32() / HOP.as_secs_f32()).fract();
            // A thrown ball: highest in the middle.
            4.0 * HEIGHT * part * (1.0 - part)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn an_app_hops_until_it_has_started_and_then_lands() {
        let now = Instant::now();
        let app = AppKey::Program(PathBuf::from("a.exe"));
        let mut hops = Hops::default();
        hops.start(app.clone(), now);
        assert_eq!(hops.height(&app, now), 0.0);
        assert!((hops.height(&app, now + HOP / 2) - HEIGHT).abs() < 0.01);
        hops.update(now + HOP * 3 / 2, |_| true);
        assert!(!hops.is_empty());
        hops.update(now + HOP * 2, |_| true);
        assert!(hops.is_empty());
    }

    #[test]
    fn an_app_that_never_starts_stops_hopping() {
        let now = Instant::now();
        let mut hops = Hops::default();
        hops.start(AppKey::Program(PathBuf::from("a.exe")), now);
        hops.update(now + HOP * MOST_HOPS, |_| false);
        assert!(hops.is_empty());
    }
}
