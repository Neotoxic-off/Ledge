//! The shares of a layout that the user changed.

use super::{strip::Strip, tree::Node};

/// Windows or groups of windows that follow each other between two sides of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Line {
    /// The groups of the layout: its columns, its rows, or the main window and the stacks.
    Groups,
    /// The windows of one group.
    Stack(usize),
    /// The windows of every row of a grid that holds this many: their borders are in line.
    Row(usize),
}

/// How long each part of a line is. A line that nobody changed has the shares of its layout.
///
/// The lengths are those on the screen when the user let go. Only their proportions count, so they still
/// hold on another screen, with another gap or without a window that closed. They belong to the places:
/// windows that swap take each other's size.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Splits {
    lines: Vec<(Line, Vec<i32>)>,
    pub(super) tree: Node,
    pub(super) strip: Strip,
}

impl Splits {
    /// The weights of `count` parts, or `None` when the layout decides. A new part gets an average share.
    pub(super) fn weights(&self, line: Line, count: usize) -> Option<Vec<i32>> {
        let (_, known) = self.lines.iter().find(|(other, _)| *other == line)?;
        let parts = i32::try_from(known.len()).unwrap_or(i32::MAX);
        let average = known.iter().sum::<i32>().checked_div(parts).unwrap_or(1);
        let weight = |index| known.get(index).copied().unwrap_or(average).max(1);
        Some((0..count).map(weight).collect())
    }

    pub(super) fn set(&mut self, line: Line, lengths: Vec<i32>) {
        self.lines.retain(|(other, _)| *other != line);
        self.lines.push((line, lengths));
    }

    /// Forgets one part: the others share its room in proportion.
    pub(super) fn remove(&mut self, line: Line, part: usize) {
        let known = self.lines.iter_mut().find(|(other, _)| *other == line);
        if let Some((_, lengths)) = known
            && part < lengths.len()
        {
            lengths.remove(part);
        }
    }

    /// Gives an average share to a new part between two others.
    pub(super) fn insert(&mut self, line: Line, part: usize) {
        let known = self.lines.iter_mut().find(|(other, _)| *other == line);
        if let Some((_, lengths)) = known
            && part < lengths.len()
        {
            let parts = i32::try_from(lengths.len()).unwrap_or(i32::MAX);
            lengths.insert(part, lengths.iter().sum::<i32>() / parts);
        }
    }
}
