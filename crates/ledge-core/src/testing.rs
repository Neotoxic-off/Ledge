//! Shared test helpers.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

pub type TestResult = Result<(), Box<dyn Error>>;

static NEXT: AtomicU32 = AtomicU32::new(0);

/// A folder of its own for one test, deleted at the end.
pub struct TempFolder(PathBuf);

impl TempFolder {
    pub fn new() -> std::io::Result<Self> {
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("ledge-core-test-{}-{unique}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path)?;
        Ok(Self(path))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempFolder {
    fn drop(&mut self) {
        if let Err(error) = std::fs::remove_dir_all(&self.0) {
            eprintln!("cannot delete {}: {error}", self.0.display());
        }
    }
}

pub fn close(left: f64, right: f64) -> bool {
    (left - right).abs() <= 1e-6 * left.abs().max(right.abs()).max(1.0)
}
