//! Values of the registry that belong to the current user.

use std::ffi::c_void;

use windows::{
    Win32::{
        Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, WIN32_ERROR},
        System::Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_READ, REG_BINARY, REG_DWORD, REG_ROUTINE_FLAGS, REG_SZ,
            REG_VALUE_TYPE, RegDeleteKeyValueW, RegDeleteTreeW, RegEnumKeyExW, RegGetValueW,
            RegOpenKeyExW, RegSetKeyValueW,
        },
    },
    core::{HSTRING, Owned, PCWSTR, PWSTR},
};

use crate::{Result, interop::text_until_zero};

/// The longest name of a key, with its terminating zero.
const KEY_NAME_CAPACITY: usize = 256;

/// The bytes of a value, or `None` when it does not exist.
pub(crate) fn read(
    key: PCWSTR,
    name: &HSTRING,
    kind: REG_ROUTINE_FLAGS,
) -> Result<Option<Vec<u8>>> {
    let mut size = 0_u32;
    match query(key, name, kind, None, &mut size) {
        ERROR_FILE_NOT_FOUND => return Ok(None),
        status => status.ok()?,
    }
    let mut value = vec![0_u8; usize::try_from(size).unwrap_or(0)];
    query(key, name, kind, Some(value.as_mut_ptr().cast()), &mut size).ok()?;
    value.truncate(usize::try_from(size).unwrap_or(0));
    Ok(Some(value))
}

/// The text held by the bytes of a value.
pub(crate) fn text(bytes: &[u8]) -> String {
    let (pairs, _) = bytes.as_chunks();
    let units: Vec<u16> = pairs.iter().map(|pair| u16::from_ne_bytes(*pair)).collect();
    text_until_zero(&units)
}

/// Creates or replaces a text value, with its key. An empty name is the default value of the key.
pub(crate) fn write_text(key: PCWSTR, name: &HSTRING, text: &str) -> Result<()> {
    let units = text.encode_utf16().chain([0]);
    let bytes: Vec<u8> = units.flat_map(u16::to_ne_bytes).collect();
    write(key, name, REG_SZ, &bytes)
}

/// Creates or replaces a value made of bytes, with its key.
pub(crate) fn write_binary(key: PCWSTR, name: &HSTRING, bytes: &[u8]) -> Result<()> {
    write(key, name, REG_BINARY, bytes)
}

/// Creates or replaces a number, with its key.
pub(crate) fn write_number(key: PCWSTR, name: &HSTRING, number: u32) -> Result<()> {
    write(key, name, REG_DWORD, &number.to_ne_bytes())
}

fn write(key: PCWSTR, name: &HSTRING, kind: REG_VALUE_TYPE, bytes: &[u8]) -> Result<()> {
    let size = u32::try_from(bytes.len()).unwrap_or(u32::MAX);
    // SAFETY: both names are null-terminated; `bytes` outlives the call and holds `size` bytes.
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            kind.0,
            Some(bytes.as_ptr().cast::<c_void>()),
            size,
        )
    }
    .ok()?;
    Ok(())
}

/// The names of the keys directly under a key; none when it does not exist.
pub(crate) fn subkeys(key: PCWSTR) -> Result<Vec<String>> {
    let mut opened = HKEY::default();
    // SAFETY: the name is null-terminated and `opened` outlives the call.
    let status = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, key, None, KEY_READ, &raw mut opened) };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(Vec::new());
    }
    status.ok()?;
    // SAFETY: the key was just opened and nothing else closes it.
    let opened = unsafe { Owned::new(opened) };
    let mut names = Vec::new();
    for index in 0.. {
        let Some(name) = subkey(*opened, index)? else {
            break;
        };
        names.push(name);
    }
    Ok(names)
}

fn subkey(key: HKEY, index: u32) -> Result<Option<String>> {
    let mut name = [0_u16; KEY_NAME_CAPACITY];
    let mut length = u32::try_from(name.len()).unwrap_or(0);
    // SAFETY: the key is open, and `name` holds `length` units.
    let status = unsafe {
        RegEnumKeyExW(
            key,
            index,
            Some(PWSTR(name.as_mut_ptr())),
            &raw mut length,
            None,
            None,
            None,
            None,
        )
    };
    if status == ERROR_NO_MORE_ITEMS {
        return Ok(None);
    }
    status.ok()?;
    Ok(Some(text_until_zero(&name)))
}

/// Does nothing when the value does not exist.
pub(crate) fn delete_value(key: PCWSTR, name: &HSTRING) -> Result<()> {
    // SAFETY: both names are null-terminated and outlive the call.
    ignore_missing(unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name) })
}

/// Deletes a key and all it holds. Does nothing when it does not exist.
pub(crate) fn delete_key(key: &HSTRING) -> Result<()> {
    // SAFETY: the name is null-terminated and outlives the call.
    ignore_missing(unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, key) })
}

fn ignore_missing(status: WIN32_ERROR) -> Result<()> {
    match status {
        ERROR_FILE_NOT_FOUND => Ok(()),
        other => Ok(other.ok()?),
    }
}

/// `size` is the capacity of `target` in bytes, and becomes the size of the value.
fn query(
    key: PCWSTR,
    name: &HSTRING,
    kind: REG_ROUTINE_FLAGS,
    target: Option<*mut c_void>,
    size: &mut u32,
) -> WIN32_ERROR {
    // SAFETY: the names are null-terminated, and `target` holds `size` bytes when present.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            name,
            kind,
            None,
            target,
            Some(&raw mut *size),
        )
    }
}
