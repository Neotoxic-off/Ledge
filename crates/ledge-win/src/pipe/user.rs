//! Who runs Ledge, and how to keep the others out.

use std::ffi::c_void;

use windows::{
    Win32::{
        Foundation::{HANDLE, HLOCAL, LocalFree},
        Security::{
            Authorization::{
                ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
                SDDL_REVISION_1,
            },
            GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
            TOKEN_USER, TokenUser,
        },
        System::Threading::{GetCurrentProcess, OpenProcessToken},
    },
    core::{HSTRING, Owned, PWSTR},
};

use crate::{Result, interop::struct_size};

/// Larger than the structure and the longest identifier together; words keep it aligned.
const USER_WORDS: usize = 32;

/// The security identifier of the user, as text.
pub(super) fn current_user() -> Result<String> {
    let mut token = HANDLE::default();
    // SAFETY: takes no argument and returns a handle that needs no closing.
    let process = unsafe { GetCurrentProcess() };
    // SAFETY: `token` outlives the call, which only writes to it.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &raw mut token) }?;
    // SAFETY: the token was just opened and nothing else owns it.
    let owned_token = unsafe { Owned::new(token) };
    let mut buffer = [0_u64; USER_WORDS];
    let mut written = 0;
    // SAFETY: the buffer holds the size given to the call.
    unsafe {
        GetTokenInformation(
            *owned_token,
            TokenUser,
            Some(buffer.as_mut_ptr().cast::<c_void>()),
            struct_size::<[u64; USER_WORDS]>(),
            &raw mut written,
        )
    }?;
    // SAFETY: the call above wrote this structure at the start of the aligned buffer.
    let user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
    let mut text = PWSTR::null();
    // SAFETY: the identifier lies in the buffer, and `text` receives memory freed below.
    unsafe { ConvertSidToStringSidW(user.User.Sid, &raw mut text) }?;
    // SAFETY: a successful call returns a null-terminated string.
    let copy = String::from_utf16_lossy(unsafe { text.as_wide() });
    free(text.as_ptr().cast());
    Ok(copy)
}

/// Rights that let only the current user open an object.
pub(super) struct OnlyUser(PSECURITY_DESCRIPTOR);

// SAFETY: the memory belongs to this value only, is never written again, and `LocalFree` accepts
// it from any thread.
unsafe impl Send for OnlyUser {}

impl OnlyUser {
    pub(super) fn new() -> Result<Self> {
        // Protected from inheritance, with one entry: every right for the user.
        let rules = HSTRING::from(format!("D:P(A;;GA;;;{})", current_user()?));
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // SAFETY: the rules are null-terminated and `descriptor` receives memory freed on drop.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &rules,
                SDDL_REVISION_1,
                &raw mut descriptor,
                None,
            )
        }?;
        Ok(Self(descriptor))
    }

    /// Valid as long as `self`.
    pub(super) fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: struct_size::<SECURITY_ATTRIBUTES>(),
            lpSecurityDescriptor: self.0.0,
            bInheritHandle: false.into(),
        }
    }
}

impl Drop for OnlyUser {
    fn drop(&mut self) {
        free(self.0.0);
    }
}

fn free(memory: *mut c_void) {
    // SAFETY: both callers give memory that Windows allocated for them, once.
    let _freed = unsafe { LocalFree(Some(HLOCAL(memory))) };
}
