//! Downloads the program of a release and verifies it before giving it its name.

use std::{
    fs::{self, File},
    io::{Read, Write},
    ops::ControlFlow,
    path::{Path, PathBuf},
    time::Duration,
};

use ureq::{Body, RequestBuilder, http::Response, typestate::WithoutBody};

use super::{
    client::{UpdateClient, accept},
    digest::Hasher,
    release::{Release, VerifiableAsset},
};
use crate::{Bytes, Error, Result, http, url::parse_uri};

/// Differs from the name of the release: a Ledge that runs under that name cannot be replaced.
pub(super) const DOWNLOADED_NAME: &str = "ledge.new.exe";
const BINARY: &str = "application/octet-stream";
const MAX_REDIRECTS: usize = 3;
const READ_BYTES: usize = 64 * 1024;
const DOWNLOAD_TIMEOUT: Duration = Duration::from_hours(1);
const STALL_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    pub received: Bytes,
    pub total: Bytes,
}

impl UpdateClient {
    /// Downloads the program into `folder` and returns its path. `on_progress` stops the download with
    /// [`ControlFlow::Break`]. A failed or cancelled download leaves no file.
    ///
    /// # Errors
    /// [`Error::NotInstallable`] when the release has no verifiable file, [`Error::Corrupted`] when the bytes are not
    /// the announced ones, [`Error::Cancelled`], or when the network or the disk fails.
    pub fn download(
        &self,
        release: &Release,
        folder: &Path,
        on_progress: impl FnMut(Progress) -> ControlFlow<()>,
    ) -> Result<PathBuf> {
        let asset = release.verifiable_asset()?;
        let response = self.request_asset(asset)?;
        let partial = folder.join(format!("{DOWNLOADED_NAME}.part"));
        let program = folder.join(DOWNLOADED_NAME);
        let saved = save(response, asset, &partial, on_progress)
            .and_then(|()| Ok(fs::rename(&partial, &program)?));
        if saved.is_err() {
            // A file that cannot be removed now is overwritten by the next download, and never used.
            drop(fs::remove_file(&partial));
        }
        saved.map(|()| program)
    }

    /// The API sends the file itself or, more often, a redirect to a file host.
    fn request_asset(&self, asset: VerifiableAsset) -> Result<Response<Body>> {
        let path = format!("{}/releases/assets/{}", self.repository.path(), asset.id.0);
        let mut response = accept(with_timeouts(self.api_request(&path, BINARY)).call()?)?;
        for _ in 0..MAX_REDIRECTS {
            if !response.status().is_redirection() {
                break;
            }
            let target = self.redirect_target(&response)?;
            response = with_timeouts(self.anonymous_request(&target)).call()?;
        }
        if response.status().is_success() {
            Ok(response)
        } else {
            Err(Error::Status(response.status()))
        }
    }

    fn redirect_target(&self, response: &Response<Body>) -> Result<String> {
        let target = http::header(response, "Location").unwrap_or_default();
        if (self.is_trusted_redirect)(&parse_uri(target)?) {
            Ok(target.to_owned())
        } else {
            Err(Error::Protocol("the update comes from an unknown host"))
        }
    }
}

/// A program takes longer than the usual answers.
fn with_timeouts(request: RequestBuilder<WithoutBody>) -> RequestBuilder<WithoutBody> {
    request
        .config()
        .timeout_global(Some(DOWNLOAD_TIMEOUT))
        .timeout_per_read(Some(STALL_TIMEOUT))
        .build()
}

/// Writes the body to `path` and verifies its size and digest.
fn save(
    mut response: Response<Body>,
    asset: VerifiableAsset,
    path: &Path,
    mut on_progress: impl FnMut(Progress) -> ControlFlow<()>,
) -> Result<()> {
    let mut file = File::create(path)?;
    let mut body = response.body_mut().as_reader();
    let mut hasher = Hasher::new();
    let mut progress = Progress {
        received: Bytes(0),
        total: asset.size,
    };
    let mut chunk = vec![0; READ_BYTES];
    loop {
        let read = body.read(&mut chunk)?;
        if read == 0 {
            break;
        }
        progress.received.0 += read as u64;
        if progress.received > asset.size {
            return Err(Error::Corrupted("it is larger than announced"));
        }
        hasher.update(&chunk[..read]);
        file.write_all(&chunk[..read])?;
        if on_progress(progress).is_break() {
            return Err(Error::Cancelled);
        }
    }
    if progress.received < asset.size {
        return Err(Error::Corrupted("it is smaller than announced"));
    }
    if !hasher.matches(asset.digest) {
        return Err(Error::Corrupted("its SHA-256 digest is wrong"));
    }
    Ok(file.sync_all()?)
}
