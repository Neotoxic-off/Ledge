//! Where Control+Left and Control+Right stop.

#[derive(PartialEq, Eq)]
enum Class {
    Space,
    Word,
    Sign,
}

fn class(character: char) -> Class {
    if character.is_whitespace() {
        Class::Space
    } else if character.is_alphanumeric() || character == '_' {
        Class::Word
    } else {
        Class::Sign
    }
}

/// The start of the word after `position`, or the end of the text.
pub fn next_word(text: &str, position: usize) -> usize {
    let rest = &text[position..];
    let Some(first) = rest.chars().next().map(class) else {
        return position;
    };
    let after_word = rest.trim_start_matches(|c| first != Class::Space && class(c) == first);
    text.len() - after_word.trim_start().len()
}

/// The start of the word before `position`, or of the text.
pub fn previous_word(text: &str, position: usize) -> usize {
    let before = text[..position].trim_end();
    let Some(last) = before.chars().next_back().map(class) else {
        return 0;
    };
    before.trim_end_matches(|c| class(c) == last).len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_and_signs_are_separate_stops() {
        let text = "né  a+b\nc";
        let stops = |step: fn(&str, usize) -> usize, start| {
            std::iter::successors(Some(start), |&at| Some(step(text, at)))
                .skip(1)
                .take(5)
                .collect::<Vec<usize>>()
        };
        assert_eq!(stops(next_word, 0), [5, 6, 7, 9, 10]);
        assert_eq!(stops(previous_word, 10), [9, 7, 6, 5, 0]);
    }
}
