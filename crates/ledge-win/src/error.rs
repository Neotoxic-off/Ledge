use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Explorer's taskbar window was not found")]
    TaskbarNotFound,
    #[error("Explorer refused to reserve space for the bar")]
    ReservationRefused,
    #[error("the image size does not match its pixels")]
    ImageSize,
    #[error("Windows call failed: {0}")]
    Windows(#[from] windows::core::Error),
    #[error("cannot access the restore journal {path}: {source}")]
    Journal {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("the restore journal {path} is not valid: {source}")]
    JournalFormat {
        path: PathBuf,
        source: serde_json::Error,
    },
}

pub type Result<T> = std::result::Result<T, Error>;
