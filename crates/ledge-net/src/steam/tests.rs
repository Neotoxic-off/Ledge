//! Polls of a fake library folder.

use std::{
    fs, io,
    time::{Duration, Instant},
};

use super::SteamDownloads;
use crate::{Bytes, BytesPerSecond, TransferState, test_folder::TestFolder, test_http::TestResult};

const INSTALLED: u32 = 1 << 2;
const UPDATING: u32 = 1 << 10;
const PAUSED: u32 = UPDATING | 1 << 9;

/// A fake `steamapps` folder.
struct Library(TestFolder);

impl Library {
    fn new(name: &str) -> io::Result<Self> {
        TestFolder::new(name).map(Self)
    }

    fn add_app(&self, app_id: u32, flags: u32, on_disk: usize) -> io::Result<()> {
        let manifest = format!(
            r#""AppState"
{{
    "appid" "{app_id}"
    "name" "Game \"{app_id}\""
    "StateFlags" "{flags}"
    "BytesToDownload" "600"
    "BytesToStage" "1000"
    "UserConfig" {{ "name" "inner" }}
}}"#
        );
        fs::write(
            self.0.path().join(format!("appmanifest_{app_id}.acf")),
            manifest,
        )?;
        let folder = self.0.path().join(format!("downloading/{app_id}/data"));
        fs::create_dir_all(&folder)?;
        fs::write(folder.join("file.bin"), vec![0; on_disk])
    }
}

#[test]
fn poll_measures_active_downloads_and_their_speed() -> TestResult {
    let library = Library::new("steam-active")?;
    library.add_app(10, UPDATING, 200)?;
    library.add_app(20, INSTALLED, 50)?;
    fs::write(library.0.path().join("appmanifest_x.acf"), "")?;
    let mut downloads = SteamDownloads::new(library.0.path());
    let start = Instant::now();
    assert_eq!(downloads.poll(start)?.len(), 1);
    library.add_app(10, UPDATING, 700)?;
    let transfers = downloads.poll(start + Duration::from_millis(500))?;
    let transfer = &transfers[0];
    assert_eq!(transfer.name.as_str(), "Game \"10\"");
    assert_eq!(transfer.received, Bytes(700));
    assert_eq!(transfer.total, Some(Bytes(1_000)));
    assert_eq!(transfer.speed, BytesPerSecond(1_000));
    assert_eq!(transfer.state, TransferState::Downloading);
    Ok(())
}

#[test]
fn poll_caps_the_size_and_reports_a_pause() -> TestResult {
    let library = Library::new("steam-paused")?;
    library.add_app(10, PAUSED, 2_000)?;
    let transfers = SteamDownloads::new(library.0.path()).poll(Instant::now())?;
    assert_eq!(transfers[0].received, Bytes(1_000));
    assert_eq!(transfers[0].state, TransferState::Paused);
    Ok(())
}

#[test]
fn poll_with_a_missing_folder_fails() {
    let missing = std::env::temp_dir().join("ledge-net-no-such-library");
    assert!(SteamDownloads::new(missing).poll(Instant::now()).is_err());
}
