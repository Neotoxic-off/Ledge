//! Makes text from the network safe to display.

/// Characters that reorder the text around them and can disguise a name or a link.
const fn is_bidi_control(character: char) -> bool {
    matches!(
        character,
        '\u{61C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

/// Removes control and bidirectional characters, except new lines and tabs, and keeps at most `max_chars`.
pub(crate) fn clean(raw: &str, max_chars: usize) -> String {
    raw.chars()
        .filter(|&character| {
            matches!(character, '\n' | '\t')
                || !(character.is_control() || is_bidi_control(character))
        })
        .take(max_chars)
        .collect()
}

/// Like [`clean`], on a single line.
pub(crate) fn clean_line(raw: &str, max_chars: usize) -> String {
    clean(raw, max_chars).replace(['\n', '\t'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clean_removes_control_and_bidi_characters_and_caps_length() {
        assert_eq!(
            clean("a\u{0}b\u{1b}\u{202E}c\r\nd\te\u{85}", 100),
            "abc\nd\te"
        );
        assert_eq!(clean("éééé", 3), "ééé");
        assert_eq!(clean_line("a\nb", 10), "a b");
    }
}
