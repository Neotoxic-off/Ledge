//! Asks the index of Windows Search, through OLE DB.

use std::{ffi::c_void, mem::offset_of, path::PathBuf, ptr};

use windows::{
    Win32::System::{
        Com::CLSCTX_INPROC_SERVER,
        Search::{
            DBACCESSOR_ROWDATA, DBBINDING, DBPART_STATUS, DBPART_VALUE, DBSTATUS_S_OK, DBTYPE_WSTR,
            HACCESSOR, IAccessor, ICommandText, IDBCreateCommand, IDBCreateSession, IDBInitialize,
            IDataInitialize, IRowset, MSDAINITIALIZE,
        },
    },
    core::{GUID, HSTRING, IUnknown, Interface, w},
};

use crate::{
    Error, Result,
    interop::{create_object, text_until_zero},
};

/// `DBGUID_DEFAULT`: the command is in the usual language of the provider.
const DEFAULT_DIALECT: GUID = GUID::from_u128(0xc8b5_21fb_5cf3_11ce_ade5_00aa_0044_773d);
/// Longer addresses are left out.
const ADDRESS_CAPACITY: usize = 2048;
const ADDRESS_PREFIX: &str = "file:";

/// Finds the most recently changed files whose name has a word starting with each of `words`.
/// The words hold letters and digits only.
pub(super) fn search(words: &[String], max_results: usize) -> Result<Vec<PathBuf>> {
    let rows = Rows::query(&build_query(words, max_results))?;
    let mut paths = Vec::new();
    while let Some(row) = rows.next()? {
        paths.extend(row.path());
    }
    Ok(paths)
}

fn build_query(words: &[String], max_results: usize) -> String {
    let prefixes: Vec<String> = words.iter().map(|word| format!("\"{word}*\"")).collect();
    format!(
        "SELECT TOP {max_results} System.ItemUrl FROM SystemIndex WHERE SCOPE='file:' \
         AND CONTAINS(System.FileName, '{}') ORDER BY System.DateModified DESC",
        prefixes.join(" AND ")
    )
}

/// Where the provider writes the only column of a row.
#[repr(C)]
struct Row {
    status: u32,
    address: [u16; ADDRESS_CAPACITY],
}

impl Row {
    /// The index names a file `file:C:/folder/name`.
    fn path(&self) -> Option<PathBuf> {
        if self.status != DBSTATUS_S_OK.0.cast_unsigned() {
            return None;
        }
        let address = text_until_zero(&self.address);
        let path = address.strip_prefix(ADDRESS_PREFIX)?;
        Some(PathBuf::from(path.replace('/', r"\")))
    }
}

/// The answer to a query, read row by row.
struct Rows {
    rowset: IRowset,
    accessor: IAccessor,
    layout: HACCESSOR,
}

impl Rows {
    fn query(query: &str) -> Result<Self> {
        let command = open_command()?;
        // SAFETY: the dialect and the text outlive the call.
        unsafe { command.SetCommandText(&DEFAULT_DIALECT, &HSTRING::from(query)) }?;
        let mut answer: Option<IUnknown> = None;
        // SAFETY: `answer` receives an owned interface of the requested type.
        unsafe { command.Execute(None, &IRowset::IID, None, None, Some(&raw mut answer)) }?;
        let rowset: IRowset = required(answer)?.cast()?;
        let accessor: IAccessor = rowset.cast()?;
        let layout = describe_row(&accessor)?;
        Ok(Self {
            rowset,
            accessor,
            layout,
        })
    }

    fn next(&self) -> Result<Option<Box<Row>>> {
        let (mut obtained, mut handle) = (0_usize, 0_usize);
        // The provider writes the handles where this pointer leads.
        let mut destination = [&raw mut handle];
        // SAFETY: there is room for the only row requested.
        unsafe {
            self.rowset
                .GetNextRows(0, 0, &raw mut obtained, &mut destination)
        }?;
        if obtained == 0 {
            return Ok(None);
        }
        let mut row = Box::new(Row {
            status: 0,
            address: [0; ADDRESS_CAPACITY],
        });
        let target = (&raw mut *row).cast::<c_void>();
        // SAFETY: `target` has the layout given to `describe_row`.
        let read = unsafe { self.rowset.GetData(handle, self.layout, target) };
        let (options, counts, statuses) = (ptr::null(), ptr::null_mut(), ptr::null_mut());
        // SAFETY: releases the row obtained above; the optional arguments are null.
        unsafe {
            self.rowset
                .ReleaseRows(1, &raw const handle, options, counts, statuses)
        }?;
        read?;
        Ok(Some(row))
    }
}

impl Drop for Rows {
    fn drop(&mut self) {
        // SAFETY: the layout was created by this accessor and is not used afterwards.
        let _released = unsafe { self.accessor.ReleaseAccessor(self.layout, None) };
    }
}

fn open_command() -> Result<ICommandText> {
    let initializer: IDataInitialize = create_object(&MSDAINITIALIZE)?;
    let mut source: Option<IUnknown> = None;
    // SAFETY: `source` receives an owned interface of the requested type.
    unsafe {
        initializer.GetDataSource(
            None,
            CLSCTX_INPROC_SERVER.0,
            w!("Provider=Search.CollatorDSO;Extended Properties='Application=Windows';"),
            &IDBInitialize::IID,
            &raw mut source,
        )
    }?;
    let source: IDBInitialize = required(source)?.cast()?;
    // SAFETY: takes no argument.
    unsafe { source.Initialize() }?;
    let sessions: IDBCreateSession = source.cast()?;
    // SAFETY: the interface id is a static value.
    let session = unsafe { sessions.CreateSession(None, &IDBCreateCommand::IID) }?;
    let session: IDBCreateCommand = session.cast()?;
    // SAFETY: the interface id is a static value.
    let command = unsafe { session.CreateCommand(None, &ICommandText::IID) }?;
    Ok(command.cast()?)
}

fn describe_row(accessor: &IAccessor) -> Result<HACCESSOR> {
    let flag = |value: i32| value.cast_unsigned();
    let binding = DBBINDING {
        iOrdinal: 1,
        obValue: offset_of!(Row, address),
        obStatus: offset_of!(Row, status),
        dwPart: flag(DBPART_VALUE.0 | DBPART_STATUS.0),
        cbMaxLen: size_of::<[u16; ADDRESS_CAPACITY]>(),
        wType: u16::try_from(DBTYPE_WSTR.0).unwrap_or(0),
        ..Default::default()
    };
    let mut layout = HACCESSOR::default();
    // SAFETY: the binding describes `Row`, and both values outlive the call.
    unsafe {
        accessor.CreateAccessor(
            flag(DBACCESSOR_ROWDATA.0),
            1,
            &raw const binding,
            size_of::<Row>(),
            &raw mut layout,
            None,
        )
    }?;
    Ok(layout)
}

fn required(interface: Option<IUnknown>) -> Result<IUnknown> {
    interface.ok_or_else(|| Error::Windows(windows::core::Error::empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_requires_every_word() {
        let query = build_query(&["annual".into(), "2024".into()], 7);
        assert!(query.starts_with("SELECT TOP 7 "));
        assert!(query.contains(r#"'"annual*" AND "2024*"'"#));
    }

    #[test]
    fn only_file_addresses_become_paths() {
        let row = |address: &str, status| {
            let mut row = Row {
                status,
                address: [0; ADDRESS_CAPACITY],
            };
            for (unit, character) in row.address.iter_mut().zip(address.encode_utf16()) {
                *unit = character;
            }
            row.path()
        };
        assert_eq!(
            row("file:C:/a/b #1.txt", 0),
            Some(PathBuf::from(r"C:\a\b #1.txt"))
        );
        assert_eq!(row("mapi:x", 0), None);
        assert_eq!(row("file:C:/a", 1), None);
    }

    #[test]
    fn index_answers_with_absolute_paths() -> Result<()> {
        let paths = search(&["a".into()], 5)?;
        assert!(paths.len() <= 5);
        assert!(paths.iter().all(|path| path.is_absolute()));
        Ok(())
    }
}
