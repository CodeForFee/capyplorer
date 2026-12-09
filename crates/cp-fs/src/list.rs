use crate::{filetime_ms, wide};
use cp_core::{Cancel, Entry, Error, FileKind, Result};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES, ERROR_PATH_NOT_FOUND};
use windows::Win32::Storage::FileSystem::*;

const ATTR_RECALL: u32 = 0x0040_0000; // FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS
const ATTR_OFFLINE: u32 = 0x1000;

/// Stream the entries of `dir` in batches of `batch` (first batch is small so
/// the first paint is instant). One syscall per ~64KB of entries thanks to
/// FIND_FIRST_EX_LARGE_FETCH; no per-file stat calls, no shell namespace.
pub fn list_dir(
    dir: &str,
    batch: usize,
    cancel: &Cancel,
    mut emit: impl FnMut(Vec<Entry>),
) -> Result<usize> {
    let pattern = wide(&format!("{}\\*", dir.trim_end_matches(['\\', '/'])));
    let mut data = WIN32_FIND_DATAW::default();
    let handle = unsafe {
        FindFirstFileExW(
            PCWSTR(pattern.as_ptr()),
            FindExInfoBasic,
            &mut data as *mut _ as *mut _,
            FindExSearchNameMatch,
            None,
            FIND_FIRST_EX_LARGE_FETCH,
        )
    };
    let handle = match handle {
        Ok(h) => h,
        Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => return Ok(0),
        Err(e) if e.code() == ERROR_PATH_NOT_FOUND.to_hresult() => {
            return Err(Error::NotFound(dir.into()))
        }
        Err(e) => return Err(Error::other(e.message())),
    };
    // Close the handle on every exit path.
    struct Guard(windows::Win32::Foundation::HANDLE);
    impl Drop for Guard {
        fn drop(&mut self) {
            unsafe { let _ = FindClose(self.0); }
        }
    }
    let _guard = Guard(handle);

    let first = 64.min(batch);
    let mut buf = Vec::with_capacity(first);
    let mut total = 0usize;
    let mut sent_first = false;
    loop {
        if let Some(e) = to_entry(&data) {
            buf.push(e);
            let limit = if sent_first { batch } else { first };
            if buf.len() >= limit {
                cancel.check()?;
                total += buf.len();
                emit(std::mem::replace(&mut buf, Vec::with_capacity(batch)));
                sent_first = true;
            }
        }
        if unsafe { FindNextFileW(handle, &mut data) }.is_err() {
            let err = windows::core::Error::from_win32();
            if err.code() != ERROR_NO_MORE_FILES.to_hresult() {
                return Err(Error::other(err.message()));
            }
            break;
        }
    }
    cancel.check()?;
    total += buf.len();
    if !buf.is_empty() || !sent_first {
        emit(buf);
    }
    Ok(total)
}

fn to_entry(d: &WIN32_FIND_DATAW) -> Option<Entry> {
    let len = d.cFileName.iter().position(|&c| c == 0).unwrap_or(d.cFileName.len());
    let name = String::from_utf16_lossy(&d.cFileName[..len]);
    if name == "." || name == ".." {
        return None;
    }
    let a = d.dwFileAttributes;
    let is_dir = a & FILE_ATTRIBUTE_DIRECTORY.0 != 0;
    let kind = FileKind::from_name(&name, is_dir);
    Some(Entry {
        is_dir,
        size: if is_dir { 0 } else { ((d.nFileSizeHigh as u64) << 32) | d.nFileSizeLow as u64 },
        modified: filetime_ms(d.ftLastWriteTime.dwLowDateTime, d.ftLastWriteTime.dwHighDateTime),
        created: filetime_ms(d.ftCreationTime.dwLowDateTime, d.ftCreationTime.dwHighDateTime),
        hidden: a & FILE_ATTRIBUTE_HIDDEN.0 != 0,
        system: a & FILE_ATTRIBUTE_SYSTEM.0 != 0,
        link: a & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0,
        offline: a & (ATTR_RECALL | ATTR_OFFLINE) != 0,
        kind,
        name,
    })
}

/// Metadata for one path (used for search results and after file ops).
pub fn stat(path: &str) -> Result<Entry> {
    let p = std::path::Path::new(path);
    let md = std::fs::symlink_metadata(p)?;
    use std::os::windows::fs::MetadataExt;
    let a = md.file_attributes();
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string());
    let ft = |t: u64| filetime_ms(t as u32, (t >> 32) as u32);
    let is_dir = md.is_dir();
    Ok(Entry {
        kind: FileKind::from_name(&name, is_dir),
        is_dir,
        size: if is_dir { 0 } else { md.file_size() },
        modified: ft(md.last_write_time()),
        created: ft(md.creation_time()),
        hidden: a & FILE_ATTRIBUTE_HIDDEN.0 != 0,
        system: a & FILE_ATTRIBUTE_SYSTEM.0 != 0,
        link: a & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0,
        offline: a & (ATTR_RECALL | ATTR_OFFLINE) != 0,
        name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_in_batches() {
        let dir = std::env::temp_dir().join(format!("cpfs-list-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        for i in 0..150 {
            std::fs::write(dir.join(format!("f{i}.txt")), b"hello").unwrap();
        }
        let mut batches = vec![];
        let n = list_dir(dir.to_str().unwrap(), 100, &Cancel::new(), |b| batches.push(b)).unwrap();
        assert_eq!(n, 151);
        assert_eq!(batches[0].len(), 64, "first batch is small for fast first paint");
        let all: Vec<_> = batches.concat();
        assert!(all.iter().any(|e| e.name == "sub" && e.is_dir));
        assert!(all.iter().all(|e| e.is_dir || e.size == 5));
        assert!(all.iter().all(|e| e.modified > 1_600_000_000_000));

        // empty dir still emits one (empty) batch so the UI can stop its spinner
        let empty = dir.join("sub");
        let mut calls = 0;
        assert_eq!(list_dir(empty.to_str().unwrap(), 100, &Cancel::new(), |_| calls += 1).unwrap(), 0);
        assert_eq!(calls, 1);

        assert!(matches!(
            list_dir(dir.join("nope").to_str().unwrap(), 10, &Cancel::new(), |_| {}),
            Err(Error::NotFound(_))
        ));
        let c = Cancel::new();
        c.cancel();
        assert!(matches!(list_dir(dir.to_str().unwrap(), 10, &c, |_| {}), Err(Error::Cancelled)));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
