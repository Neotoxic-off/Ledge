//! Removal of the characters that hide or reorder text, and limits on its length.

const ELLIPSIS: char = '…';

/// Longest accepted text, in characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharLimit(pub usize);

#[derive(Clone, Copy, PartialEq, Eq)]
enum LineBreaks {
    Keep,
    Join,
}

enum CharKind {
    Visible,
    Space,
    LineBreak,
    Hidden,
}

/// White space seen since the last visible character, from the smallest to the largest.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Gap {
    #[default]
    None,
    Space,
    Line,
    Paragraph,
}

impl Gap {
    fn after_line_break(self) -> Self {
        if self >= Self::Line {
            Self::Paragraph
        } else {
            Self::Line
        }
    }

    const fn text(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Space => " ",
            Self::Line => "\n",
            Self::Paragraph => "\n\n",
        }
    }
}

/// Makes untrusted text safe to show on one line.
#[must_use]
pub fn sanitize(input: &str, limit: CharLimit) -> String {
    clean(input, limit, LineBreaks::Join)
}

/// Same as [`sanitize`], keeping line breaks and at most one empty line in a row.
#[must_use]
pub fn sanitize_multiline(input: &str, limit: CharLimit) -> String {
    clean(input, limit, LineBreaks::Keep)
}

fn clean(input: &str, limit: CharLimit, line_breaks: LineBreaks) -> String {
    let mut output = String::new();
    let mut length = 0;
    let mut gap = Gap::None;
    for c in input.replace("\r\n", "\n").chars() {
        match classify(c, line_breaks) {
            CharKind::Hidden => {}
            CharKind::Space => gap = gap.max(Gap::Space),
            CharKind::LineBreak => gap = gap.after_line_break(),
            CharKind::Visible => {
                let pending = std::mem::take(&mut gap);
                let separator = if length == 0 { "" } else { pending.text() };
                length += separator.len() + 1;
                if length > limit.0 {
                    return shorten(&output, limit);
                }
                output.push_str(separator);
                output.push(c);
            }
        }
    }
    output
}

fn classify(c: char, line_breaks: LineBreaks) -> CharKind {
    let is_line_break = matches!(c, '\n' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}');
    if is_line_break && line_breaks == LineBreaks::Keep {
        CharKind::LineBreak
    } else if c.is_whitespace() {
        CharKind::Space
    } else if c.is_control() || is_deceptive(c) {
        CharKind::Hidden
    } else {
        CharKind::Visible
    }
}

/// Characters that show nothing, or that reorder the text around them.
pub(super) const fn is_deceptive(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{34f}'
            | '\u{61c}'
            | '\u{180e}'
            | '\u{200b}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{feff}'
            | '\u{fff9}'..='\u{fffb}'
            | '\u{e0000}'..='\u{e007f}'
    )
}

/// Makes room for an ellipsis at the end of a text that was cut.
fn shorten(text: &str, limit: CharLimit) -> String {
    let Some(kept) = limit.0.checked_sub(1) else {
        return String::new();
    };
    let mut shorter: String = text.chars().take(kept).collect();
    shorter.truncate(shorter.trim_end().len());
    shorter.push(ELLIPSIS);
    shorter
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn sanitize_cleans_and_caps() {
        let cases = [
            ("  a \t b\r\nc ", 20, "a b c"),
            ("invoice\u{202e}fdp.exe", 20, "invoicefdp.exe"),
            ("a\u{0}\u{7}\u{200b}\u{feff}b", 20, "ab"),
            ("abcdef", 6, "abcdef"),
            ("abcdefg", 6, "abcde…"),
            ("abcd efg", 6, "abcd…"),
            ("abc", 0, ""),
            ("é👩‍💻", 5, "é👩‍💻"),
        ];
        for (input, limit, expected) in cases {
            assert_eq!(sanitize(input, CharLimit(limit)), expected, "{input:?}");
        }
    }

    #[test]
    fn sanitize_multiline_keeps_at_most_one_empty_line() {
        let text = "\n a \r\n\r\n\n\n b\nc\n";
        assert_eq!(sanitize_multiline(text, CharLimit(50)), "a\n\nb\nc");
    }

    proptest! {
        #[test]
        fn sanitize_is_bounded_clean_and_stable(input in any::<String>(), max in 0_usize..40) {
            let limit = CharLimit(max);
            for clean in [sanitize(&input, limit), sanitize_multiline(&input, limit)] {
                prop_assert!(clean.chars().count() <= max);
                prop_assert!(!clean.chars().any(|c| is_deceptive(c) || (c.is_control() && c != '\n')));
                prop_assert_eq!(sanitize_multiline(&clean, limit), clean);
            }
        }
    }
}
