//! "Open with" inside our own menu: the apps Windows recommends for a file
//! type, listed with names and icons, launched without the system dialog.

use crate::{sta, win_err};
use cp_core::{Error, Result};
use serde::Serialize;
use windows::core::{HSTRING, PWSTR};
use windows::Win32::System::Com::{CoTaskMemFree, IDataObject};
use windows::Win32::UI::Shell::*;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppHandler {
    /// Stable id (usually the program path) used to launch it.
    pub id: String,
    pub name: String,
    /// File whose icon represents the app (for the thumb protocol), if any.
    pub icon: Option<String>,
}

unsafe fn take(p: PWSTR) -> String {
    let s = p.to_string().unwrap_or_default();
    CoTaskMemFree(Some(p.0 as *const _));
    s
}

unsafe fn handlers(ext: &str) -> Result<Vec<IAssocHandler>> {
    let en = SHAssocEnumHandlers(&HSTRING::from(ext), ASSOC_FILTER_RECOMMENDED).map_err(win_err)?;
    let mut out = vec![];
    loop {
        let mut buf = [None];
        let mut got = 0u32;
        if en.Next(&mut buf, Some(&mut got)).is_err() || got == 0 {
            break;
        }
        if let Some(h) = buf[0].take() {
            out.push(h);
        }
    }
    Ok(out)
}

fn ext_of(path: &str) -> String {
    let e = cp_core::split_ext(path).1;
    format!(".{}", e.to_ascii_lowercase())
}

/// Recommended apps for `path`'s type, the default first.
pub fn open_with_apps(path: &str) -> Result<Vec<AppHandler>> {
    let ext = ext_of(path);
    sta::ui().run(move || unsafe {
        let mut out = vec![];
        for h in handlers(&ext)? {
            let (Ok(id), Ok(name)) = (h.GetName(), h.GetUIName()) else { continue };
            let (id, name) = (take(id), take(name));
            let mut icon_path = PWSTR::null();
            let mut idx = 0;
            let icon = if h.GetIconLocation(&mut icon_path, &mut idx).is_ok() && !icon_path.is_null() {
                Some(take(icon_path)).filter(|p| std::path::Path::new(p).is_file())
            } else {
                None
            };
            if !out.iter().any(|a: &AppHandler| a.id == id) {
                out.push(AppHandler { id, name, icon });
            }
        }
        Ok(out)
    })
}

/// Open `path` with the handler whose id was returned by [`open_with_apps`].
pub fn open_with_app(path: &str, app_id: &str) -> Result<()> {
    let (path, app_id, ext) = (path.to_string(), app_id.to_string(), ext_of(path));
    sta::ui().run(move || unsafe {
        let h = handlers(&ext)?
            .into_iter()
            .find(|h| h.GetName().map(|n| take(n) == app_id).unwrap_or(false))
            .ok_or_else(|| Error::NotFound("that app is no longer available".into()))?;
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).map_err(win_err)?;
        let data: IDataObject = item.BindToHandler(None, &BHID_DataObject).map_err(win_err)?;
        h.Invoke(&data).map_err(win_err)
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn txt_has_handlers() {
        let apps = super::open_with_apps(r"C:\x\readme.txt").unwrap();
        assert!(!apps.is_empty(), "Windows always recommends at least Notepad for .txt");
        assert!(apps.iter().all(|a| !a.name.is_empty()));
    }
}
