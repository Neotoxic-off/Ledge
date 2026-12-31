//! Windows that share one place, of which one is shown.

/// One item or more, in the order of their tabs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tabs<T> {
    items: Vec<T>,
    shown: usize,
}

impl<T> Tabs<T> {
    #[must_use]
    pub fn one(item: T) -> Self {
        Self {
            items: vec![item],
            shown: 0,
        }
    }

    /// `None` without any item. The first one is shown.
    #[must_use]
    pub fn new(items: Vec<T>) -> Option<Self> {
        (!items.is_empty()).then_some(Self { items, shown: 0 })
    }

    #[must_use]
    pub fn items(&self) -> &[T] {
        &self.items
    }

    pub fn items_mut(&mut self) -> &mut [T] {
        &mut self.items
    }

    #[must_use]
    pub fn into_items(self) -> Vec<T> {
        self.items
    }

    #[must_use]
    pub const fn is_group(&self) -> bool {
        self.items.len() > 1
    }

    #[must_use]
    pub const fn position(&self) -> usize {
        self.shown
    }

    #[must_use]
    pub fn shown(&self) -> &T {
        &self.items[self.shown]
    }

    /// Shows the first item that fits, if any.
    pub fn show(&mut self, is_wanted: impl Fn(&T) -> bool) {
        if let Some(position) = self.items.iter().position(is_wanted) {
            self.shown = position;
        }
    }

    /// The item before or after the one shown, in a circle.
    #[must_use]
    pub fn beside(&self, step: Step) -> &T {
        &self.items[step.from(self.shown, self.items.len())]
    }

    /// Adds the items of another place after the one shown, and shows what that place showed.
    pub fn join(&mut self, other: Self) {
        let at = self.shown + 1;
        self.shown = at + other.shown;
        self.items.splice(at..at, other.items);
    }

    /// Takes items out. `None` when nothing is left.
    #[must_use]
    pub fn without(mut self, leaves: impl Fn(&T) -> bool) -> (Option<Self>, Vec<T>) {
        let before = self.items[..self.shown].iter().filter(|item| leaves(item));
        let shown = self.shown - before.count();
        let gone: Vec<T> = self.items.extract_if(.., |item| leaves(item)).collect();
        let left = Self::new(self.items).map(|tabs| Self {
            shown: shown.min(tabs.items.len() - 1),
            ..tabs
        });
        (left, gone)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Next,
    Previous,
}

impl Step {
    /// The position after or before another one, in a circle.
    #[must_use]
    pub const fn from(self, position: usize, count: usize) -> usize {
        let next = match self {
            Self::Next => position + 1,
            Self::Previous => position + count - 1,
        };
        next % count
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letters(text: &str) -> Tabs<char> {
        Tabs {
            items: text.chars().collect(),
            shown: 0,
        }
    }

    #[test]
    fn a_group_goes_round() {
        let mut tabs = letters("abc");
        assert_eq!(*tabs.beside(Step::Previous), 'c');
        tabs.show(|item| *item == 'c');
        assert_eq!(*tabs.beside(Step::Next), 'a');
        tabs.show(|item| *item == 'z');
        assert_eq!(*tabs.shown(), 'c');
    }

    #[test]
    fn a_place_that_joins_shows_its_own_window() {
        let mut tabs = letters("ab");
        let mut other = letters("yz");
        other.show(|item| *item == 'z');
        tabs.join(other);
        assert_eq!(tabs.items(), ['a', 'y', 'z', 'b']);
        assert_eq!(*tabs.shown(), 'z');
    }

    #[test]
    fn what_leaves_keeps_the_window_shown() {
        let mut tabs = letters("abcd");
        tabs.show(|item| *item == 'c');
        let (left, gone) = tabs.without(|item| *item == 'a');
        assert_eq!(gone, ['a']);
        assert_eq!(left.as_ref().map(|left| *left.shown()), Some('c'));
        let last = left.map(|left| left.without(|item| "cd".contains(*item)).0);
        assert_eq!(last.flatten().map(|last| *last.shown()), Some('b'));
        assert_eq!(letters("a").without(|_| true).0, None);
        assert_eq!(Tabs::<char>::new(Vec::new()), None);
    }
}
