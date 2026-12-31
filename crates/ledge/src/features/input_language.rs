//! The language the keyboard types in, shown only when there is a choice.

use ledge_win::{
    Result,
    language::{self, InputLanguage},
    windows_list,
};

/// `None` when only one is installed.
pub fn current() -> Option<InputLanguage> {
    let has_choice = language::installed().len() > 1;
    has_choice.then(language::current).flatten()
}

/// Changes the language of the window in use.
pub fn use_next() -> Result<()> {
    let installed = language::installed();
    let (Some(current), Some(window)) = (language::current(), windows_list::foreground()) else {
        return Ok(());
    };
    match next(&installed, &current) {
        Some(following) => language::switch(window, following),
        None => Ok(()),
    }
}

/// The one after the last is the first.
fn next<'a, T: PartialEq>(all: &'a [T], current: &T) -> Option<&'a T> {
    let place = all.iter().position(|one| one == current);
    all.iter().cycle().nth(place.map_or(0, |index| index + 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_goes_around() {
        assert_eq!(next(&['a', 'b'], &'a'), Some(&'b'));
        assert_eq!(next(&['a', 'b'], &'b'), Some(&'a'));
        assert_eq!(next(&['a', 'b'], &'z'), Some(&'a'));
        assert_eq!(next(&[], &'a'), None);
    }
}
