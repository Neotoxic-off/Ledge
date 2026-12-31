//! Headings and checkboxes in the text of a note.

const BYTE_ORDER_MARK: char = '\u{feff}';
/// Length of the mark and of the bracket that closes it, as in `x]`.
const MARK_LENGTH: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadingLevel {
    One,
    Two,
    Three,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    Open,
    Done,
}

/// Position of a line in a note, from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct LineNumber(pub usize);

/// One line of a note, as it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line<'a> {
    Heading { level: HeadingLevel, text: &'a str },
    Checkbox { check: Check, text: &'a str },
    Text(&'a str),
}

/// The lines of a note, in the order of their [`LineNumber`].
pub fn parse_lines(text: &str) -> impl Iterator<Item = Line<'_>> {
    text.trim_start_matches(BYTE_ORDER_MARK)
        .lines()
        .map(|line| {
            heading(line)
                .or_else(|| checkbox(line))
                .unwrap_or(Line::Text(line))
        })
}

fn heading(line: &str) -> Option<Line<'_>> {
    let marks = [
        ("# ", HeadingLevel::One),
        ("## ", HeadingLevel::Two),
        ("### ", HeadingLevel::Three),
    ];
    marks.into_iter().find_map(|(mark, level)| {
        let text = line.strip_prefix(mark)?.trim();
        Some(Line::Heading { level, text })
    })
}

fn checkbox(line: &str) -> Option<Line<'_>> {
    let (mark, check) = find_mark(line)?;
    let text = line[mark + MARK_LENGTH..].trim();
    Some(Line::Checkbox { check, text })
}

/// Position of the mark in `- [ ] text`, and what it says.
fn find_mark(line: &str) -> Option<(usize, Check)> {
    let content = line.trim_start_matches(|c: char| c.is_whitespace() || c == BYTE_ORDER_MARK);
    let after = content
        .strip_prefix("- [")
        .or_else(|| content.strip_prefix("* ["))?;
    let (mark, text) = after.split_at_checked(MARK_LENGTH)?;
    let check = match mark {
        " ]" => Check::Open,
        "x]" | "X]" => Check::Done,
        _ => return None,
    };
    let is_complete = text.is_empty() || text.starts_with(' ');
    is_complete.then_some((line.len() - after.len(), check))
}

/// The text with the checkbox of a line ticked or cleared; `None` when that line has no checkbox.
#[must_use]
pub fn toggle_checkbox(text: &str, line: LineNumber) -> Option<String> {
    let start: usize = text.split_inclusive('\n').take(line.0).map(str::len).sum();
    let (mark, check) = find_mark(text[start..].lines().next()?)?;
    let position = start + mark;
    let new_mark = match check {
        Check::Open => "x",
        Check::Done => " ",
    };
    let mut toggled = text.to_owned();
    toggled.replace_range(position..=position, new_mark);
    Some(toggled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn parse_lines_finds_headings_and_checkboxes() {
        let note = "\u{feff}# Title\r\n### Small\n- [ ] milk\n  * [X] eggs\n- [y] no\n#tag\n- [ ]";
        let heading = |level, text| Line::Heading { level, text };
        let checkbox = |check, text| Line::Checkbox { check, text };
        let expected = [
            heading(HeadingLevel::One, "Title"),
            heading(HeadingLevel::Three, "Small"),
            checkbox(Check::Open, "milk"),
            checkbox(Check::Done, "eggs"),
            Line::Text("- [y] no"),
            Line::Text("#tag"),
            checkbox(Check::Open, ""),
        ];
        assert_eq!(parse_lines(note).collect::<Vec<_>>(), expected);
    }

    #[test]
    fn toggle_checkbox_changes_one_character() {
        let open = "a\r\n- [ ] é [ ]\r\n";
        let done = "a\r\n- [x] é [ ]\r\n";
        let toggle = |text, line| toggle_checkbox(text, LineNumber(line));
        assert_eq!(toggle(open, 1).as_deref(), Some(done));
        assert_eq!(toggle(done, 1).as_deref(), Some(open));
        assert_eq!(
            toggle("\u{feff}- [ ] a", 0).as_deref(),
            Some("\u{feff}- [x] a")
        );
        assert_eq!(toggle(open, 0), None);
        assert_eq!(toggle(open, 9), None);
    }

    proptest! {
        #[test]
        fn any_text_is_safe(text in any::<String>(), line in 0_usize..5) {
            parse_lines(&text).count();
            if let Some(toggled) = toggle_checkbox(&text, LineNumber(line)) {
                prop_assert_eq!(toggled.len(), text.len());
            }
        }
    }
}
