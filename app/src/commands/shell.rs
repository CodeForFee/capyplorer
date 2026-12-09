use super::blocking;
use cp_core::Result;
use tauri::Manager;

#[tauri::command]
pub fn open_path(path: String) -> Result<()> {
    cp_shell::open(&path)
}

/// Apps that can open this file type, for our own "Open with" submenu.
#[tauri::command]
pub async fn open_with_apps(path: String) -> Result<Vec<cp_shell::AppHandler>> {
    blocking(move || cp_shell::open_with_apps(&path)).await
}

#[tauri::command]
pub async fn open_with_app(path: String, app: String) -> Result<()> {
    blocking(move || cp_shell::open_with_app(&path, &app)).await
}

#[tauri::command]
pub fn open_terminal(dir: String) -> Result<()> {
    cp_shell::open_terminal(&dir)
}

#[tauri::command]
pub fn open_vscode(path: String) -> Result<()> {
    cp_shell::open_in_vscode(&path)
}

/// Start a native drag of `paths` (call on mouse-move with the button down).
#[tauri::command]
pub fn start_drag(app: tauri::AppHandle, paths: Vec<String>) -> Result<()> {
    // OLE drag must run on the window's thread while the button is held.
    app.run_on_main_thread(move || {
        let _ = cp_shell::drag_files(&paths);
    })
    .map_err(cp_core::Error::other)
}

#[derive(serde::Serialize)]
pub struct Modifiers {
    ctrl: bool,
    shift: bool,
    alt: bool,
}

/// Keyboard modifiers right now (drops arrive without key state).
#[tauri::command]
pub fn modifiers() -> Modifiers {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
    let down = |k: u16| unsafe { GetAsyncKeyState(k as i32) } as u16 & 0x8000 != 0;
    Modifiers { ctrl: down(VK_CONTROL.0), shift: down(VK_SHIFT.0), alt: down(VK_MENU.0) }
}

#[tauri::command]
pub fn accent_color() -> Option<String> {
    cp_shell::accent_color()
}

#[tauri::command]
pub fn default_manager_get() -> bool {
    std::env::current_exe().map(|e| cp_shell::is_default_file_manager(&e.to_string_lossy())).unwrap_or(false)
}

#[tauri::command]
pub fn default_manager_set(enable: bool) -> Result<()> {
    let exe = std::env::current_exe()?;
    cp_shell::set_default_file_manager(&exe.to_string_lossy(), enable)
}

/// Hide to tray or quit, depending on the setting the UI passes.
#[tauri::command]
pub fn close_window(app: tauri::AppHandle, to_tray: bool) {
    if to_tray {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.hide();
        }
    } else {
        app.exit(0);
    }
}
