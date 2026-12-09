//! Small OS helpers: open, known folders, terminals,
//! accent color, and the opt-in "default file manager" registry switch.

use crate::{sta, wide, win_err};
use cp_core::{Error, Result};
use serde::Serialize;
use std::os::windows::process::CommandExt;
use std::process::Command;
use windows::core::{GUID, HSTRING, PCWSTR};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Open with the default app (ShellExecute "open"). Async: never blocks the caller.
pub fn open(path: &str) -> Result<()> {
    let p = path.to_string();
    sta::ui().spawn(move || unsafe {
        let _ = ShellExecuteW(None, &HSTRING::from("open"), &HSTRING::from(p), None, None, SW_SHOWNORMAL);
    });
    Ok(())
}

/// Run a program elevated (UAC prompt), waiting for it to finish. Returns false if the user declined.
pub fn run_elevated(exe: &str, args: &str) -> Result<bool> {
    let (exe, args) = (exe.to_string(), args.to_string());
    sta::ui().run(move || unsafe {
        use windows::Win32::System::Threading::{WaitForSingleObject, INFINITE};
        let verb = HSTRING::from("runas");
        let (e, a) = (HSTRING::from(exe), HSTRING::from(args));
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: PCWSTR(verb.as_ptr()),
            lpFile: PCWSTR(e.as_ptr()),
            lpParameters: PCWSTR(a.as_ptr()),
            nShow: 0,
            ..Default::default()
        };
        if ShellExecuteExW(&mut info).is_err() {
            return Ok(false);
        }
        if !info.hProcess.is_invalid() {
            WaitForSingleObject(info.hProcess, INFINITE);
            let _ = windows::Win32::Foundation::CloseHandle(info.hProcess);
        }
        Ok(true)
    })
}

/// Windows Terminal if installed, else PowerShell, opened in `dir`.
pub fn open_terminal(dir: &str) -> Result<()> {
    if Command::new("wt.exe").args(["-d", dir]).spawn().is_ok() {
        return Ok(());
    }
    Command::new("powershell.exe")
        .args(["-NoExit", "-Command", "Set-Location -LiteralPath $args[0]", dir])
        .creation_flags(0x0000_0010) // CREATE_NEW_CONSOLE
        .spawn()
        .map(|_| ())
        .map_err(Error::from)
}

pub fn open_in_vscode(path: &str) -> Result<()> {
    Command::new("cmd")
        .args(["/C", "code", path])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|_| Error::Other("VS Code (code) not found on PATH".into()))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KnownFolder {
    pub id: &'static str,
    pub path: String,
}

/// Home, Desktop, Downloads, Documents, Pictures, Music, Videos (resolved, so redirected folders work).
pub fn known_folders() -> Vec<KnownFolder> {
    let ids: [(&str, GUID); 7] = [
        ("home", FOLDERID_Profile),
        ("desktop", FOLDERID_Desktop),
        ("downloads", FOLDERID_Downloads),
        ("documents", FOLDERID_Documents),
        ("pictures", FOLDERID_Pictures),
        ("music", FOLDERID_Music),
        ("videos", FOLDERID_Videos),
    ];
    ids.iter()
        .filter_map(|(id, g)| unsafe {
            let p = SHGetKnownFolderPath(g, KF_FLAG_DEFAULT, None).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            Some(KnownFolder { id, path: s? })
        })
        .collect()
}

fn reg_dword(root: HKEY, key: &str, value: &str) -> Option<u32> {
    let (k, v) = (wide(key), wide(value));
    let mut data = 0u32;
    let mut len = 4u32;
    unsafe {
        RegGetValueW(root, PCWSTR(k.as_ptr()), PCWSTR(v.as_ptr()), RRF_RT_REG_DWORD, None, Some(&mut data as *mut _ as *mut _), Some(&mut len))
            .ok()
            .ok()?;
    }
    Some(data)
}

/// Windows build number (22000+ is Windows 11, which has Mica).
pub fn windows_build() -> u32 {
    let (k, v) = (wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"), wide("CurrentBuildNumber"));
    let mut buf = [0u16; 32];
    let mut len = (buf.len() * 2) as u32;
    let ok = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, PCWSTR(k.as_ptr()), PCWSTR(v.as_ptr()), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len)).is_ok()
    };
    if !ok {
        return 0;
    }
    String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]).parse().unwrap_or(0)
}

/// The user's Windows accent color as "#rrggbb".
pub fn accent_color() -> Option<String> {
    let abgr = reg_dword(HKEY_CURRENT_USER, r"Software\Microsoft\Windows\DWM", "AccentColor")?;
    Some(format!("#{:02x}{:02x}{:02x}", abgr & 0xff, (abgr >> 8) & 0xff, (abgr >> 16) & 0xff))
}

const FOLDER_OPEN: &str = r"Software\Classes\Folder\shell\open\command";
const FOLDER_EXPLORE: &str = r"Software\Classes\Folder\shell\explore\command";
const WIN_E: &str = r"Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command";

fn reg_set_command(key: &str, command: &str) -> Result<()> {
    let k = wide(key);
    let mut h = HKEY::default();
    unsafe {
        RegCreateKeyExW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), None, None, REG_OPTION_NON_VOLATILE, KEY_SET_VALUE, None, &mut h, None)
            .ok()
            .map_err(win_err)?;
        let set = |name: PCWSTR, val: &str| {
            let v = wide(val);
            RegSetValueExW(h, name, None, REG_SZ, Some(std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2)))
        };
        let delegate = wide("DelegateExecute");
        let r1 = set(PCWSTR::null(), command);
        // An empty DelegateExecute makes Windows use our command instead of Explorer's COM handler.
        let r2 = set(PCWSTR(delegate.as_ptr()), "");
        let _ = RegCloseKey(h);
        r1.ok().and(r2.ok()).map_err(win_err)
    }
}

fn reg_delete_tree(key: &str) {
    // Delete the "command" key and its parent verb key we created.
    let parent = key.trim_end_matches(r"\command");
    let p = wide(parent);
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(p.as_ptr()));
    }
}

/// Opt-in: make folders (double-click, Win+E, "open folder" from other apps)
/// open in Capyplorer. Per-user (HKCU), fully reversed by `false`.
pub fn set_default_file_manager(exe: &str, enable: bool) -> Result<()> {
    if enable {
        let cmd = format!("\"{exe}\" \"%1\"");
        reg_set_command(FOLDER_OPEN, &cmd)?;
        reg_set_command(FOLDER_EXPLORE, &cmd)?;
        reg_set_command(WIN_E, &format!("\"{exe}\""))?;
    } else {
        for k in [FOLDER_OPEN, FOLDER_EXPLORE, WIN_E] {
            reg_delete_tree(k);
        }
    }
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    Ok(())
}

pub fn is_default_file_manager(exe: &str) -> bool {
    let k = wide(FOLDER_OPEN);
    let mut buf = [0u16; 1024];
    let mut len = (buf.len() * 2) as u32;
    let ok = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, PCWSTR(k.as_ptr()), PCWSTR::null(), RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as *mut _), Some(&mut len))
            .is_ok()
    };
    ok && String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)]).to_lowercase().contains(&exe.to_lowercase())
}

#[cfg(test)]
mod tests {
    #[test]
    fn folders_and_accent() {
        let f = super::known_folders();
        assert!(f.iter().any(|k| k.id == "home" && std::path::Path::new(&k.path).is_dir()));
        let _ = super::accent_color(); // may be None on some SKUs; must not panic
        assert!(super::windows_build() >= 10240);
    }
}
