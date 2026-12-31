//! Finds and downloads new releases of Ledge on GitHub. Never runs or installs anything.

mod client;
mod digest;
mod download;
mod release;
mod repository;
#[cfg(test)]
mod tests;
mod version;

pub use client::{GITHUB_API_URL, UpdateClient, UpdateStatus};
pub use download::Progress;
pub use release::Release;
pub use repository::Repository;
pub use version::Version;
