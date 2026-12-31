//! The shares of a layout that the user changed.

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
pub struct Splits(Vec<(Line, Vec<i32>)>);

impl Splits {
    /// The weights of `count` parts, or `None` when the layout decides. A new part gets an average share.
    pub(super) fn weights(&self, line: Line, count: usize) -> Option<Vec<i32>> {
        let (_, known) = self.0.iter().find(|(other, _)| *other == line)?;
        let parts = i32::try_from(known.len()).unwrap_or(i32::MAX);
        let average = known.iter().sum::<i32>().checked_div(parts).unwrap_or(1);
        let weight = |index| known.get(index).copied().unwrap_or(average).max(1);
        Some((0..count).map(weight).collect())
    }

    pub(super) fn set(&mut self, line: Line, lengths: Vec<i32>) {
        self.0.retain(|(other, _)| *other != line);
        self.0.push((line, lengths));
    }

    /// Forgets the border of one cut of the spiral. The next ones take its place.
    pub(super) fn remove_cut(&mut self, cut: usize) {
        self.0.retain(|(line, _)| *line != Line::Stack(cut));
        for (line, _) in &mut self.0 {
            if let Line::Stack(level) = line
                && *level > cut
            {
                *level -= 1;
            }
        }
    }

    /// Forgets one part: the others share its room in proportion.
    pub(super) fn remove(&mut self, line: Line, part: usize) {
        let known = self.0.iter_mut().find(|(other, _)| *other == line);
        if let Some((_, lengths)) = known
            && part < lengths.len()
        {
            lengths.remove(part);
        }
    }
}
