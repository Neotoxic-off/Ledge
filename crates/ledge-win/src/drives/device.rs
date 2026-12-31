//! The device under a drive letter, and how to talk to it.

use std::{ffi::c_void, fs::File, fs::OpenOptions, os::windows::fs::OpenOptionsExt};

use windows::{
    Win32::{
        Devices::{
            DeviceAndDriverInstallation::{
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_List_SizeW,
                CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_PropertyW, CM_Get_Parent,
                CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CONFIGRET, CR_SUCCESS,
            },
            Properties::{DEVPKEY_Device_InstanceId, DEVPROPTYPE},
        },
        Storage::FileSystem::STORAGE_BUS_TYPE,
        System::{
            IO::DeviceIoControl,
            Ioctl::{
                GUID_DEVINTERFACE_DISK, IOCTL_STORAGE_GET_DEVICE_NUMBER,
                IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_DEVICE_DESCRIPTOR, STORAGE_DEVICE_NUMBER,
                STORAGE_PROPERTY_QUERY,
            },
        },
    },
    core::{HSTRING, PCWSTR},
};

use super::DriveLetter;
use crate::{
    Error, Result,
    interop::{raw, struct_size, text_until_zero},
};

/// Enough to ask what a device is. It needs no right on its content, and wakes nothing.
const NO_ACCESS: u32 = 0;
/// `MAX_DEVICE_ID_LEN`, with its terminating zero.
const ID_CAPACITY: usize = 201;

/// Two volumes with the same number are on the same disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DeviceNumber {
    kind: u32,
    number: u32,
}

/// A device in the tree that Windows keeps of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct DeviceNode(pub u32);

pub(super) fn open_volume(letter: DriveLetter, access: u32) -> Result<File> {
    open(&format!(r"\\.\{letter}"), access)
}

fn open(path: &str, access: u32) -> Result<File> {
    let opened = OpenOptions::new().access_mode(access).open(path);
    Ok(opened.map_err(windows::core::Error::from)?)
}

/// Sends a request with its input. `O` is the structure of plain numbers that it answers, `()` for none.
pub(super) fn ask<I: Copy, O: Copy + Default>(device: &File, request: u32, input: &I) -> Result<O> {
    let (mut answer, mut length) = (O::default(), 0);
    let (source, target) = (&raw const *input, &raw mut answer);
    // SAFETY: the handle is live, and both structures outlive the call, which receives their sizes.
    unsafe {
        DeviceIoControl(
            raw(device),
            request,
            Some(source.cast::<c_void>()),
            struct_size::<I>(),
            Some(target.cast::<c_void>()),
            struct_size::<O>(),
            Some(&raw mut length),
            None,
        )
    }?;
    Ok(answer)
}

pub(super) fn number_of(letter: DriveLetter) -> Result<DeviceNumber> {
    read_number(&open_volume(letter, NO_ACCESS)?)
}

fn read_number(device: &File) -> Result<DeviceNumber> {
    let answer: STORAGE_DEVICE_NUMBER = ask(device, IOCTL_STORAGE_GET_DEVICE_NUMBER, &())?;
    Ok(DeviceNumber {
        kind: answer.DeviceType,
        number: answer.DeviceNumber,
    })
}

/// How the disk of a drive is connected.
pub(super) fn bus_of(letter: DriveLetter) -> Result<STORAGE_BUS_TYPE> {
    let volume = open_volume(letter, NO_ACCESS)?;
    // The default query is the one for the description of the device.
    let query = STORAGE_PROPERTY_QUERY::default();
    let answer: STORAGE_DEVICE_DESCRIPTOR = ask(&volume, IOCTL_STORAGE_QUERY_PROPERTY, &query)?;
    Ok(answer.BusType)
}

/// What carries the disk with this number: the box of an external disk, or a stick.
pub(super) fn carrier_of(number: DeviceNumber) -> Result<DeviceNode> {
    let disks = disk_paths()?;
    let is_wanted = |path: &&String| {
        let found = open(path, NO_ACCESS).and_then(|disk| read_number(&disk));
        found.is_ok_and(|other| other == number)
    };
    let path = disks.iter().find(is_wanted).ok_or(Error::DriveGone)?;
    let disk = node_of(path)?;
    let mut parent = 0;
    // SAFETY: `parent` outlives the call, which only writes to it.
    check(unsafe { CM_Get_Parent(&raw mut parent, disk.0, 0) })?;
    Ok(DeviceNode(parent))
}

fn disk_paths() -> Result<Vec<String>> {
    let (class, every, flags) = (
        GUID_DEVINTERFACE_DISK,
        PCWSTR::null(),
        CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
    );
    let mut length = 0;
    // SAFETY: both structures outlive the call, and no name stands for every device.
    check(unsafe {
        CM_Get_Device_Interface_List_SizeW(&raw mut length, &raw const class, every, flags)
    })?;
    let mut list = vec![0_u16; usize::try_from(length).unwrap_or(0)];
    // SAFETY: the class and the buffer outlive the call, which receives the length of the buffer.
    check(unsafe { CM_Get_Device_Interface_ListW(&raw const class, every, &mut list, flags) })?;
    Ok(texts(&list))
}

/// Each text ends with a zero, and an empty one ends the list.
fn texts(list: &[u16]) -> Vec<String> {
    list.split(|&unit| unit == 0)
        .take_while(|text| !text.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

fn node_of(path: &str) -> Result<DeviceNode> {
    let mut id = [0_u16; ID_CAPACITY];
    let mut size = u32::try_from(size_of_val(&id)).unwrap_or(0);
    let (name, key, mut kind) = (
        HSTRING::from(path),
        DEVPKEY_Device_InstanceId,
        DEVPROPTYPE::default(),
    );
    let buffer = Some(id.as_mut_ptr().cast::<u8>());
    // SAFETY: the name is null-terminated; the buffer, whose size in bytes is given, and the rest outlive the call.
    check(unsafe {
        CM_Get_Device_Interface_PropertyW(
            &name,
            &raw const key,
            &raw mut kind,
            buffer,
            &raw mut size,
            0,
        )
    })?;
    let (instance, mut node) = (HSTRING::from(text_until_zero(&id)), 0);
    // SAFETY: the identifier is null-terminated and `node` outlives the call.
    check(unsafe { CM_Locate_DevNodeW(&raw mut node, &instance, CM_LOCATE_DEVNODE_NORMAL) })?;
    Ok(DeviceNode(node))
}

pub(super) fn check(outcome: CONFIGRET) -> Result<()> {
    if outcome == CR_SUCCESS {
        Ok(())
    } else {
        Err(Error::DeviceRefused(outcome.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drives::letters;

    #[test]
    fn a_list_of_texts_ends_with_an_empty_one() {
        let list: Vec<u16> = "one\0two\0\0rest".encode_utf16().collect();
        assert_eq!(texts(&list), ["one", "two"]);
        assert_eq!(texts(&[0]), [""; 0]);
        assert_eq!(texts(&[]), [""; 0]);
    }

    /// Only reads: nothing is asked of the device that is found.
    #[test]
    fn the_device_under_a_drive_is_found() {
        let disks = letters().filter_map(|letter| number_of(letter).ok());
        let carriers: Vec<bool> = disks.map(|disk| carrier_of(disk).is_ok()).collect();
        assert!(carriers.contains(&true));
    }
}
