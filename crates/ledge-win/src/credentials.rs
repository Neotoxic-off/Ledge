//! Ledge's passwords and tokens in the Windows Credential Manager.

use windows::{
    Win32::{
        Foundation::ERROR_NOT_FOUND,
        Security::Credentials::{
            CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW,
            CredEnumerateW, CredFree, CredReadW, CredWriteW,
        },
    },
    core::{HSTRING, PWSTR},
};

use crate::{Error, Result};

/// Keeps Ledge's entries apart from those of other programs.
const TARGET_PREFIX: &str = "Ledge/";

/// The name of one of Ledge's credentials, such as `mail/personal`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CredentialName(pub String);

impl CredentialName {
    fn target(&self) -> HSTRING {
        HSTRING::from(format!("{TARGET_PREFIX}{}", self.0))
    }
}

/// An account and its secret. It has no `Debug`, so that the secret cannot be logged.
#[derive(Clone, PartialEq, Eq)]
pub struct Credential {
    pub user: String,
    pub secret: String,
}

/// Reads a credential, or `None` when there is none with this name.
///
/// # Errors
/// Fails when Windows refuses the access or when the secret is not text.
pub fn read(name: &CredentialName) -> Result<Option<Credential>> {
    let mut stored: *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: the name is null-terminated and `stored` receives a pointer we free below.
    let outcome = unsafe { CredReadW(&name.target(), CRED_TYPE_GENERIC, None, &raw mut stored) };
    match outcome {
        Err(error) if error.code() == ERROR_NOT_FOUND.to_hresult() => return Ok(None),
        other => other?,
    }
    // SAFETY: a successful CredReadW returns a valid credential.
    let credential = copy(unsafe { &*stored });
    // SAFETY: Windows allocated the credential, which is not used afterwards.
    unsafe { CredFree(stored.cast()) };
    credential.map(Some)
}

/// Deletes every credential of Ledge.
///
/// # Errors
/// Fails when Windows refuses to list or to delete them.
pub fn delete_all() -> Result<()> {
    names()?.iter().try_for_each(delete)
}

fn names() -> Result<Vec<CredentialName>> {
    let filter = HSTRING::from(format!("{TARGET_PREFIX}*"));
    let mut count = 0;
    let mut stored: *mut *mut CREDENTIALW = std::ptr::null_mut();
    // SAFETY: the filter is null-terminated and both places outlive the call.
    let outcome = unsafe { CredEnumerateW(&filter, None, &raw mut count, &raw mut stored) };
    match outcome {
        Err(error) if error.code() == ERROR_NOT_FOUND.to_hresult() => return Ok(Vec::new()),
        other => other?,
    }
    let length = usize::try_from(count).unwrap_or(0);
    // SAFETY: a successful CredEnumerateW returns `count` pointers.
    let listed = unsafe { std::slice::from_raw_parts(stored, length) };
    let names = listed
        .iter()
        .filter_map(|credential| {
            // SAFETY: each pointer is a valid credential until the list is freed below.
            let target = unsafe { (**credential).TargetName };
            // SAFETY: Windows ends the name with a zero.
            let target = unsafe { target.to_string() }.ok()?;
            let name = target.strip_prefix(TARGET_PREFIX)?;
            Some(CredentialName(name.to_owned()))
        })
        .collect();
    // SAFETY: Windows allocated the list, which is not used afterwards.
    unsafe { CredFree(stored.cast()) };
    Ok(names)
}

/// Creates or replaces a credential. It stays on this computer.
///
/// # Errors
/// Fails when Windows refuses the secret, for example because it is longer than 2560 bytes.
pub fn write(name: &CredentialName, credential: &Credential) -> Result<()> {
    let target = name.target();
    let user = HSTRING::from(&credential.user);
    let secret = credential.secret.as_bytes();
    let entry = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_ptr().cast_mut()),
        CredentialBlobSize: u32::try_from(secret.len()).unwrap_or(u32::MAX),
        CredentialBlob: secret.as_ptr().cast_mut(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: PWSTR(user.as_ptr().cast_mut()),
        ..Default::default()
    };
    // SAFETY: every pointer in `entry` outlives the call, which only reads them.
    unsafe { CredWriteW(&raw const entry, 0) }?;
    Ok(())
}

/// Deletes a credential. Does nothing when there is none with this name.
///
/// # Errors
/// Fails when Windows refuses the access.
pub fn delete(name: &CredentialName) -> Result<()> {
    // SAFETY: the name is null-terminated and outlives the call.
    match unsafe { CredDeleteW(&name.target(), CRED_TYPE_GENERIC, None) } {
        Err(error) if error.code() == ERROR_NOT_FOUND.to_hresult() => Ok(()),
        other => Ok(other?),
    }
}

fn copy(stored: &CREDENTIALW) -> Result<Credential> {
    let user = if stored.UserName.is_null() {
        String::new()
    } else {
        // SAFETY: a non-null user name is null-terminated.
        String::from_utf16_lossy(unsafe { stored.UserName.as_wide() })
    };
    let size = usize::try_from(stored.CredentialBlobSize).unwrap_or(0);
    let secret = if size == 0 {
        Vec::new()
    } else {
        // SAFETY: Windows gives the size of the block it allocated.
        unsafe { std::slice::from_raw_parts(stored.CredentialBlob, size) }.to_vec()
    };
    let secret = String::from_utf8(secret).map_err(|_| Error::SecretNotText)?;
    Ok(Credential { user, secret })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(name: &CredentialName, secret: &str) -> Result<()> {
        let credential = Credential {
            user: "tester".into(),
            secret: secret.into(),
        };
        let stored = write(name, &credential).and_then(|()| read(name));
        delete(name)?;
        assert!(stored? == Some(credential));
        Ok(())
    }

    #[test]
    fn written_credential_is_read_back_then_deleted() -> Result<()> {
        let name = CredentialName(format!("test/{}", std::process::id()));
        round_trip(&name, "pässword \u{1F512}")?;
        round_trip(&name, "")?;
        assert!(read(&name)?.is_none());
        delete(&name)
    }

    #[test]
    fn oversized_secret_is_refused() {
        let name = CredentialName(format!("test/large/{}", std::process::id()));
        let credential = Credential {
            user: String::new(),
            secret: "x".repeat(2561),
        };
        assert!(write(&name, &credential).is_err());
    }
}
