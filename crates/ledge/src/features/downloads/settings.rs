//! Where the downloads come from. The browsers are not here: Windows knows which are registered.

use ledge_core::switch::Switch;
use ledge_net::{LoopbackUrl, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DownloadSettings {
    pub steam: Switch,
    pub torrents: Option<TorrentSource>,
}

impl Default for DownloadSettings {
    fn default() -> Self {
        Self {
            steam: Switch::On,
            torrents: None,
        }
    }
}

/// A torrent program on this computer. Its password is in the Credential Manager.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TorrentSource {
    pub program: TorrentProgram,
    pub port: Port,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TorrentProgram {
    QBittorrent,
    Transmission,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Port(pub u16);

impl TorrentProgram {
    pub const fn name(self) -> &'static str {
        match self {
            Self::QBittorrent => "qBittorrent",
            Self::Transmission => "Transmission",
        }
    }

    /// The port used when the user did not change it.
    pub const fn usual_port(self) -> Port {
        match self {
            Self::QBittorrent => Port(8080),
            Self::Transmission => Port(9091),
        }
    }
}

impl TorrentSource {
    pub fn address(self) -> Result<LoopbackUrl> {
        LoopbackUrl::parse(&format!("http://127.0.0.1:{}", self.port.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_come_back_from_their_file() -> serde_json::Result<()> {
        let settings = DownloadSettings {
            steam: Switch::Off,
            torrents: Some(TorrentSource {
                program: TorrentProgram::Transmission,
                port: Port(9091),
            }),
        };
        let text = serde_json::to_string(&settings)?;
        assert_eq!(serde_json::from_str::<DownloadSettings>(&text)?, settings);
        let empty: DownloadSettings = serde_json::from_str("{}")?;
        assert_eq!(empty, DownloadSettings::default());
        Ok(())
    }
}
