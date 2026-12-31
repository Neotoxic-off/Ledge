//! Speeds, short enough for a pill.

const KIBIBYTE: u64 = 1 << 10;
const MEBIBYTE: u64 = 1 << 20;
const GIBIBYTE: u64 = 1 << 30;
/// A number has three digits at most: the next unit takes over from here.
const FULL: u64 = 1000;

pub fn speed_in_words(bytes: u64) -> String {
    if bytes < FULL * KIBIBYTE {
        format!("{} KB/s", bytes / KIBIBYTE)
    } else if bytes < FULL * MEBIBYTE {
        format!("{} MB/s", short(bytes, MEBIBYTE))
    } else {
        format!("{} GB/s", short(bytes, GIBIBYTE))
    }
}

/// With one decimal below ten.
fn short(bytes: u64, unit: u64) -> String {
    let tenths = bytes.saturating_mul(10) / unit;
    if tenths < 100 {
        format!("{}.{}", tenths / 10, tenths % 10)
    } else {
        (tenths / 10).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_speed_never_has_more_than_three_digits() {
        let cases = [
            (0, "0 KB/s"),
            (40 * KIBIBYTE, "40 KB/s"),
            (FULL * KIBIBYTE - 1, "999 KB/s"),
            (FULL * KIBIBYTE, "0.9 MB/s"),
            (MEBIBYTE * 6 / 5, "1.1 MB/s"),
            (12 * MEBIBYTE, "12 MB/s"),
            (FULL * MEBIBYTE - 1, "999 MB/s"),
            (2 * GIBIBYTE, "2.0 GB/s"),
        ];
        for (bytes, words) in cases {
            assert_eq!(speed_in_words(bytes), words);
        }
    }
}
