//! Window rectangles for tiling, and moves between them with the keyboard.

mod dwindle;
mod fit;
mod gaps;
mod layout;
mod neighbour;
mod plan;
mod pull;
mod segment;
#[cfg(test)]
mod split_tests;
mod splits;
mod strip;
mod tabs;
#[cfg(test)]
mod tests;
mod tree;

pub use gaps::{Gap, Gaps};
pub use layout::Layout;
pub use neighbour::{Direction, centred, half};
pub use plan::Room;
pub use pull::{Pull, is_resize};
pub use splits::Splits;
pub use tabs::{Step, Tabs};

/// Whether [`swap`] found both windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Swapped {
    Yes,
    NoSuchWindow,
}

/// Exchanges two windows of the tiling order.
pub fn swap<T>(windows: &mut [T], first: usize, second: usize) -> Swapped {
    if first >= windows.len() || second >= windows.len() {
        return Swapped::NoSuchWindow;
    }
    windows.swap(first, second);
    Swapped::Yes
}
