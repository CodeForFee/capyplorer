//! Drag files out to Explorer, the desktop, mail clients... using the shell's
//! own data object, so targets see exactly what Explorer would give them
//! (and the drag image is the real one).

use crate::{wide, win_err};
use cp_core::Result;
use windows::core::PCWSTR;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::{DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;

/// Run a modal OLE drag of `paths`. Must be called on the window's UI thread
/// while the mouse button is down. Returns the effect the drop target chose
/// (0 = cancelled, 1 = copy, 2 = move, 4 = link).
pub fn drag_files(paths: &[String]) -> Result<u32> {
    unsafe {
        let mut pidls: Vec<*mut ITEMIDLIST> = Vec::with_capacity(paths.len());
        for p in paths {
            let w = wide(p);
            let mut pidl = std::ptr::null_mut();
            if SHParseDisplayName(PCWSTR(w.as_ptr()), None, &mut pidl, 0, None).is_ok() {
                pidls.push(pidl);
            }
        }
        let res = (|| -> Result<u32> {
            let list: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| *p as *const _).collect();
            let items = SHCreateShellItemArrayFromIDLists(&list).map_err(win_err)?;
            let data: IDataObject = items.BindToHandler(None, &BHID_DataObject).map_err(win_err)?;
            let effect = SHDoDragDrop(None, &data, None, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK).map_err(win_err)?;
            Ok(DROPEFFECT::from(effect).0)
        })();
        for p in pidls {
            CoTaskMemFree(Some(p as *const _));
        }
        res
    }
}
