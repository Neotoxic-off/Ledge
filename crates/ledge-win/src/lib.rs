//! Safe wrappers around the Win32 calls Ledge needs.

pub mod appbar;
pub mod canvas;
mod error;
pub mod instance;
pub mod monitors;
pub mod shell;
pub mod surface;
pub mod taskbar;

pub use error::{Error, Result};
