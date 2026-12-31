//! Sizes and speeds, short enough for a pill.

const KIBIBYTE: u64 = 1 << 10;
const MEBIBYTE: u64 = 1 << 20;
const GIBIBYTE: u64 = 1 << 30;
const TEBIBYTE: u64 = 1 << 40;
/// A number has three digits at most: the next unit takes over from here.
const FULL: u64 = 1000;

/// The room on a drive, like Explorer tells it.
pub fn space_in_words(bytes: u64) -> String {
    if bytes < FULL * GIBIBYTE {
        format!("{} GB", bytes / GIBIBYTE)
    } else {
        format!("{} TB", short(bytes, TEBIBYTE))
    }
}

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

    #[test]
    fn room_is_told_in_gigabytes_then_in_terabytes() {
        assert_eq!(space_in_words(212 * GIBIBYTE), "212 GB");
        assert_eq!(space_in_words(FULL * GIBIBYTE - 1), "999 GB");
        assert_eq!(space_in_words(TEBIBYTE * 3 / 2), "1.5 TB");
    }
}
