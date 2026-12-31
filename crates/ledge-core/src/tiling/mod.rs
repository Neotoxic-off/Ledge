//! Window rectangles for tiling, and moves between them with the keyboard.

mod layout;
mod neighbour;
mod segment;
#[cfg(test)]
mod tests;

pub use layout::{Gap, Layout};
pub use neighbour::{Direction, neighbour};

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
