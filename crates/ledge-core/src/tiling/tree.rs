//! The spiral as a tree: a cut shares its room between two sides, each one a window or another cut.

use std::{mem, ops::Range};

use super::plan::Axis;

/// The shares of a cut that nobody pulled.
pub(super) const HALVES: [i32; 2] = [1, 1];

/// The windows are the ends of the branches, in their order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) enum Node {
    #[default]
    Window,
    Cut(Box<Cut>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Cut {
    /// `None` for the long side of the room, whatever its shape becomes.
    pub(super) axis: Option<Axis>,
    pub(super) shares: Vec<i32>,
    pub(super) sides: [Node; 2],
}

impl Cut {
    /// The side of a window, and its position there.
    fn locate(&self, window: usize) -> (usize, usize) {
        match window.checked_sub(self.sides[0].count()) {
            Some(place) => (1, place),
            None => (0, window),
        }
    }
}

impl Node {
    pub(super) fn count(&self) -> usize {
        match self {
            Self::Window => 1,
            Self::Cut(cut) => cut.sides.iter().map(Self::count).sum(),
        }
    }

    /// Windows come and leave at the end. There is always one.
    pub(super) fn resize(&mut self, count: usize) {
        for last in self.count()..count {
            self.split(last - 1, None);
        }
        for last in (count.max(1)..self.count()).rev() {
            self.remove(last);
        }
    }

    /// Cuts the place of a window in two.
    pub(super) fn split(&mut self, window: usize, axis: Option<Axis>) {
        match self {
            Self::Window => {
                *self = Self::Cut(Box::new(Cut {
                    axis,
                    shares: HALVES.to_vec(),
                    sides: [Self::Window, Self::Window],
                }));
            }
            Self::Cut(cut) => {
                let (side, place) = cut.locate(window);
                cut.sides[side].split(place, axis);
            }
        }
    }

    /// The other side of its cut takes the place of a window that leaves.
    pub(super) fn remove(&mut self, window: usize) {
        let Self::Cut(cut) = self else { return };
        let (side, place) = cut.locate(window);
        if cut.sides[side] == Self::Window {
            *self = mem::take(&mut cut.sides[1 - side]);
        } else {
            cut.sides[side].remove(place);
        }
    }

    /// Changes the shares of the cut that holds exactly these windows.
    pub(super) fn share(&mut self, windows: &Range<usize>, lengths: &[i32]) {
        if let Some(cut) = self.cut(windows) {
            cut.shares = lengths.iter().map(|length| (*length).max(1)).collect();
        }
    }

    /// The cut that holds exactly these windows.
    pub(super) fn cut(&mut self, windows: &Range<usize>) -> Option<&mut Cut> {
        let count = self.count();
        let Self::Cut(cut) = self else { return None };
        if windows.len() == count {
            return Some(cut);
        }
        let first = cut.sides[0].count();
        if windows.end <= first {
            return cut.sides[0].cut(windows);
        }
        cut.sides[1].cut(&(windows.start.checked_sub(first)?..windows.end - first))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_come_and_leave_anywhere() {
        let mut tree = Node::default();
        tree.resize(3);
        assert_eq!(tree.count(), 3);
        tree.split(0, Some(Axis::Down));
        assert_eq!(tree.count(), 4);
        let first = tree.cut(&(0..2)).map(|cut| cut.axis);
        assert_eq!(first, Some(Some(Axis::Down)));
        assert!(tree.cut(&(1..3)).is_none());
        tree.remove(1);
        let mut usual = Node::default();
        usual.resize(3);
        assert_eq!(tree, usual);
        tree.resize(0);
        assert_eq!(tree, Node::Window);
    }
}
