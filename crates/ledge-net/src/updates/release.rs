//! A release as GitHub describes it.

use serde::Deserialize;

use super::{digest::Sha256, version::Version};
use crate::{Bytes, Error, PlainText, Result};

/// The program for this kind of computer.
pub(super) const ASSET_NAME: &str = "ledge-x86_64-pc-windows-msvc.exe";
const MAX_ASSET: Bytes = Bytes(200 * 1024 * 1024);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    pub title: PlainText,
    pub notes: PlainText,
    asset: Option<Asset>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Asset {
    id: AssetId,
    size: Bytes,
    digest: Option<Sha256>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(super) struct AssetId(pub(super) u64);

/// An asset with everything needed to verify it.
#[derive(Debug, Clone, Copy)]
pub(super) struct VerifiableAsset {
    pub(super) id: AssetId,
    pub(super) size: Bytes,
    pub(super) digest: Sha256,
}

#[derive(Deserialize)]
pub(super) struct Answer {
    tag_name: String,
    name: Option<String>,
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<AssetAnswer>,
}

#[derive(Deserialize)]
struct AssetAnswer {
    id: AssetId,
    name: String,
    size: Bytes,
    digest: Option<String>,
}

impl Answer {
    /// `None` for a draft or a pre-release.
    pub(super) fn into_release(self) -> Result<Option<Release>> {
        if self.draft || self.prerelease {
            return Ok(None);
        }
        let version = Version::parse(&self.tag_name)
            .map_err(|_| Error::Protocol("the release tag is not a version"))?;
        if version.is_pre_release() {
            return Ok(None);
        }
        let asset = self
            .assets
            .into_iter()
            .find(|asset| asset.name == ASSET_NAME);
        Ok(Some(Release {
            version,
            title: PlainText::line(&self.name.unwrap_or_default()),
            notes: PlainText::body(&self.body.unwrap_or_default()),
            asset: asset.map(|asset| Asset {
                id: asset.id,
                size: asset.size,
                digest: asset.digest.as_deref().and_then(Sha256::parse),
            }),
        }))
    }
}

impl Release {
    pub(super) fn verifiable_asset(&self) -> Result<VerifiableAsset> {
        let asset = self
            .asset
            .as_ref()
            .ok_or(Error::NotInstallable("it has no file for this computer"))?;
        let digest = asset
            .digest
            .ok_or(Error::NotInstallable("its file has no SHA-256 digest"))?;
        if asset.size > MAX_ASSET {
            return Err(Error::TooLarge("the update"));
        }
        Ok(VerifiableAsset {
            id: asset.id,
            size: asset.size,
            digest,
        })
    }
}
