//! Tests of the downloads.

use std::slice;

use super::*;
use crate::testing::close;

const MB: u64 = 1024 * 1024;

fn download(total: Option<u64>, received: u64, now: Instant) -> Download {
    let id = DownloadId("id".into());
    let total = total.map(ByteCount);
    Download::new(id, "file.zip".into(), total, ByteCount(received), now)
}

fn has_progress(file: &Download, expected: f64) -> bool {
    file.progress()
        .is_some_and(|progress| close(progress.get(), expected))
}

#[test]
fn speed_gives_the_remaining_time() {
    let start = Instant::now();
    let mut file = download(Some(100 * MB), 0, start);
    assert_eq!((file.speed(), file.eta()), (BytesPerSecond::ZERO, None));
    file.update(ByteCount(10 * MB), start + Duration::from_secs(1));
    assert_eq!(file.speed().to_string(), "10.0 MB/s");
    assert_eq!(file.eta(), Some(Duration::from_secs(9)));
    assert!(has_progress(&file, 0.1));
}

#[test]
fn speed_is_smoothed() {
    let start = Instant::now();
    let after = |millis| start + Duration::from_millis(millis);
    let mut file = download(Some(100 * MB), 0, start);
    file.update(ByteCount(10 * MB), after(1000));
    let steady = file.speed();
    file.update(ByteCount(11 * MB), after(1100));
    assert_eq!(file.received(), ByteCount(11 * MB));
    assert_eq!(file.speed(), steady, "the interval is too short");
    file.update(ByteCount(11 * MB), after(3000));
    assert!(file.speed() < steady && file.speed().0 > steady.0 / 3.0);
    file.update(ByteCount(11 * MB), after(120_000));
    assert_eq!(file.eta(), None);
}

#[test]
fn speed_starts_again_with_the_download_and_stops_with_it() {
    let start = Instant::now();
    let mut file = download(None, 5 * MB, start);
    file.update(ByteCount(6 * MB), start + Duration::from_secs(1));
    assert!(file.speed() > BytesPerSecond::ZERO);
    assert_eq!((file.progress(), file.eta()), (None, None));
    file.state = State::Paused;
    assert_eq!(file.speed(), BytesPerSecond::ZERO);
    file.state = State::Active;
    file.update(ByteCount(0), start + Duration::from_secs(2));
    assert_eq!(file.speed(), BytesPerSecond::ZERO);
}

#[test]
fn progress_is_bounded() {
    let now = Instant::now();
    let mut done = download(None, 0, now);
    done.state = State::Done;
    assert!(has_progress(&done, 1.0));
    assert!(has_progress(&download(Some(1), 9, now), 1.0));
    assert_eq!(download(Some(0), 0, now).progress(), None);
}

#[test]
fn ring_combines_unfinished_downloads_by_size() {
    let now = Instant::now();
    let mut done = download(Some(MB), MB, now);
    done.state = State::Done;
    assert_eq!(ring(slice::from_ref(&done)), None);
    let unknown = download(None, MB, now);
    let large = download(Some(3 * MB), 0, now);
    let small = download(Some(MB), MB, now);
    let expected = |count, progress| {
        Some(Ring {
            count,
            progress,
            speed: BytesPerSecond::ZERO,
        })
    };
    assert_eq!(ring(slice::from_ref(&unknown)), expected(1, None));
    let combined = ring(&[large, small, unknown, done]);
    assert_eq!(combined, expected(3, Some(Fraction::clamped(0.25))));
}

#[test]
fn sizes_and_times_are_readable() {
    let sizes = [
        (0, "0 B"),
        (1023, "1023 B"),
        (1024, "1.0 KB"),
        (1536 * 1024, "1.5 MB"),
        (150 * MB, "150 MB"),
        (1024 * MB - 1, "1.0 GB"),
        (u64::MAX, "16384 PB"),
    ];
    for (bytes, expected) in sizes {
        assert_eq!(ByteCount(bytes).to_string(), expected);
    }
    let times = [
        (45, "45 s"),
        (61, "2 min"),
        (3540, "59 min"),
        (7500, "2 h 05 min"),
    ];
    for (seconds, expected) in times {
        assert_eq!(format_eta(Duration::from_secs(seconds)), expected);
    }
}
