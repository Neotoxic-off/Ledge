//! Steam downloads, read from a `steamapps` folder.

mod folder_size;
mod libraries;
mod manifest;
#[cfg(test)]
mod tests;

use std::{collections::HashMap, ffi::OsStr, fs, io, path::PathBuf, time::Instant};

use crate::{Bytes, BytesPerSecond, Transfer, TransferId};
use folder_size::folder_size;
pub use libraries::library_folders;
use manifest::Manifest;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct AppId(u32);

#[derive(Debug, Clone, Copy)]
struct Measure {
    received: Bytes,
    at: Instant,
}

/// Follows one library folder. Keep it between polls: the speed is measured from the previous one.
pub struct SteamDownloads {
    steamapps: PathBuf,
    previous: HashMap<AppId, Measure>,
}

impl SteamDownloads {
    #[must_use]
    pub fn new(steamapps: impl Into<PathBuf>) -> Self {
        Self {
            steamapps: steamapps.into(),
            previous: HashMap::new(),
        }
    }

    /// The downloads in progress at `now`.
    ///
    /// # Errors
    /// When the folder or a manifest cannot be read.
    pub fn poll(&mut self, now: Instant) -> io::Result<Vec<Transfer>> {
        let mut transfers = Vec::new();
        let mut measures = HashMap::new();
        for (app, manifest) in self.manifests()? {
            if let Some(transfer) = self.transfer(app, manifest, now)? {
                let received = transfer.received;
                measures.insert(app, Measure { received, at: now });
                transfers.push(transfer);
            }
        }
        self.previous = measures;
        Ok(transfers)
    }

    fn manifests(&self) -> io::Result<Vec<(AppId, Manifest)>> {
        let mut manifests = Vec::new();
        for entry in fs::read_dir(&self.steamapps)? {
            let entry = entry?;
            if let Some(app) = AppId::from_manifest_name(&entry.file_name())
                && let Some(manifest) = Manifest::read(&entry.path())?
            {
                manifests.push((app, manifest));
            }
        }
        Ok(manifests)
    }

    /// `None` when the app has no update in progress.
    fn transfer(
        &self,
        app: AppId,
        manifest: Manifest,
        now: Instant,
    ) -> io::Result<Option<Transfer>> {
        let Some(state) = manifest.state() else {
            return Ok(None);
        };
        let folder = self.steamapps.join("downloading").join(app.0.to_string());
        let on_disk = folder_size(&folder)?;
        let total = manifest.total();
        let received = total.map_or(on_disk, |total| on_disk.min(total));
        Ok(Some(Transfer {
            id: TransferId::new(&app.0.to_string()),
            name: manifest.name,
            received,
            total,
            speed: self.speed(app, received, now),
            state,
        }))
    }

    fn speed(&self, app: AppId, received: Bytes, now: Instant) -> BytesPerSecond {
        self.previous
            .get(&app)
            .map_or_else(BytesPerSecond::default, |previous| {
                let elapsed = now.saturating_duration_since(previous.at);
                BytesPerSecond::average(received.saturating_sub(previous.received), elapsed)
            })
    }
}

impl AppId {
    fn from_manifest_name(file_name: &OsStr) -> Option<Self> {
        let id = file_name
            .to_str()?
            .strip_prefix("appmanifest_")?
            .strip_suffix(".acf")?;
        id.parse().ok().map(Self)
    }
}
