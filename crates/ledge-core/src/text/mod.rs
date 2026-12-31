//! Cleaning of text that comes from outside, links, and accent-insensitive comparison.

mod fold;
mod link;
mod sanitize;

pub use fold::fold;
pub(crate) use fold::fold_char;
pub use link::{LinkError, WebLink, find_links};
pub use sanitize::{CharLimit, sanitize, sanitize_multiline};
