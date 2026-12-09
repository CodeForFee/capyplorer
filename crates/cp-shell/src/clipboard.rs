//! Files on the Windows clipboard (CF_HDROP + "Preferred DropEffect"), so
//! copy/cut/paste works both ways with Explorer and every other app.

use crate::wide;
use cp_core::{Error, Result};
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HANDLE, HGLOBAL, POINT};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::CF_HDROP;
use windows::Win32::UI::Shell::{DragQueryFileW, DROPFILES, HDROP};

const DROPEFFECT_COPY: u32 = 1;
const DROPEFFECT_MOVE: u32 = 2;

fn open() -> Result<()> {
    // Another app may hold the clipboard for a moment; retry briefly.
    for _ in 0..10 {
        if unsafe { OpenClipboard(None) }.is_ok() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    Err(Error::Other("clipboard is busy".into()))
}

struct Close;
impl Drop for Close {
    fn drop(&mut self) {
        unsafe { let _ = CloseClipboard(); }
    }
}

fn effect_format() -> u32 {
    let name = wide("Preferred DropEffect");
    unsafe { RegisterClipboardFormatW(PCWSTR(name.as_ptr())) }
}

pub fn set_files(paths: &[String], cut: bool) -> Result<()> {
    // DROPFILES header followed by double-NUL-terminated UTF-16 list.
    let mut list: Vec<u16> = vec![];
    for p in paths {
        list.extend(p.encode_utf16());
        list.push(0);
    }
    list.push(0);
    let header = std::mem::size_of::<DROPFILES>();
    let bytes = header + list.len() * 2;
    unsafe {
        let h = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes).map_err(crate::win_err)?;
        let p = GlobalLock(h) as *mut u8;
        let df = DROPFILES { pFiles: header as u32, pt: POINT::default(), fNC: false.into(), fWide: true.into() };
        std::ptr::write_unaligned(p as *mut DROPFILES, df);
        std::ptr::copy_nonoverlapping(list.as_ptr() as *const u8, p.add(header), list.len() * 2);
        let _ = GlobalUnlock(h);

        let e = GlobalAlloc(GMEM_MOVEABLE, 4).map_err(crate::win_err)?;
        *(GlobalLock(e) as *mut u32) = if cut { DROPEFFECT_MOVE } else { DROPEFFECT_COPY | 4 };
        let _ = GlobalUnlock(e);

        open()?;
        let _c = Close;
        EmptyClipboard().map_err(crate::win_err)?;
        SetClipboardData(CF_HDROP.0 as u32, Some(HANDLE(h.0))).map_err(crate::win_err)?;
        SetClipboardData(effect_format(), Some(HANDLE(e.0))).map_err(crate::win_err)?;
    }
    Ok(())
}

/// Files currently on the clipboard and whether they were cut.
pub fn get_files() -> Result<Option<(Vec<String>, bool)>> {
    unsafe {
        if IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_err() {
            return Ok(None);
        }
        open()?;
        let _c = Close;
        let Ok(h) = GetClipboardData(CF_HDROP.0 as u32) else { return Ok(None) };
        let drop = HDROP(h.0);
        let n = DragQueryFileW(drop, u32::MAX, None);
        let mut out = Vec::with_capacity(n as usize);
        for i in 0..n {
            let len = DragQueryFileW(drop, i, None) as usize;
            let mut buf = vec![0u16; len + 1];
            DragQueryFileW(drop, i, Some(&mut buf));
            out.push(String::from_utf16_lossy(&buf[..len]));
        }
        let mut cut = false;
        if let Ok(e) = GetClipboardData(effect_format()) {
            let g = HGLOBAL(e.0);
            let p = GlobalLock(g) as *const u32;
            if !p.is_null() {
                cut = *p & DROPEFFECT_MOVE != 0 && *p & DROPEFFECT_COPY == 0;
                let _ = GlobalUnlock(g);
            }
        }
        Ok(Some((out, cut)))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[ignore = "touches the real clipboard; run with --ignored"]
    fn roundtrip() {
        let paths = vec![r"C:\Windows\notepad.exe".to_string(), r"C:\Windows\Thư mục.txt".to_string()];
        super::set_files(&paths, true).unwrap();
        assert_eq!(super::get_files().unwrap(), Some((paths, true)));
    }
}
