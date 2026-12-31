//! One value for all the downloads, shown as a ring in the bar.

use super::{BytesPerSecond, Download, State};
use crate::fraction::Fraction;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ring {
    /// How many downloads run, wait or are paused.
    pub count: usize,
    /// Weighted by size, or `None` when no size is known.
    pub progress: Option<Fraction>,
    pub speed: BytesPerSecond,
}

/// The combined ring, or `None` when nothing is unfinished.
#[must_use]
pub fn ring<'a>(downloads: impl IntoIterator<Item = &'a Download>) -> Option<Ring> {
    let unfinished: Vec<&Download> = downloads
        .into_iter()
        .filter(|download| !matches!(download.state, State::Done | State::Failed))
        .collect();
    if unfinished.is_empty() {
        return None;
    }
    let speed = unfinished
        .iter()
        .fold(0.0, |sum, download| sum + download.speed().0);
    Some(Ring {
        count: unfinished.len(),
        progress: combined_progress(&unfinished),
        speed: BytesPerSecond(speed),
    })
}

fn combined_progress(downloads: &[&Download]) -> Option<Fraction> {
    let (mut received, mut total) = (0.0, 0.0);
    for download in downloads {
        if let (Some(progress), Some(size)) = (download.progress(), download.total) {
            received += progress.get() * size.to_f64();
            total += size.to_f64();
        }
    }
    (total > 0.0).then(|| Fraction::clamped(received / total))
}
