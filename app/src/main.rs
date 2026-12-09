// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod protocol;
mod state;
mod tasks;

use commands::*;
use state::App;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, TrayIconBuilder, TrayIconEvent};
use tauri::window::{Effect, EffectsBuilder};
use tauri::{Emitter, Manager, WebviewWindow};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

/// Shell namespace targets ("::{GUID}", "shell:...") belong to Explorer:
/// when Capyplorer is the default folder handler, pass those straight through.
fn hand_off_shell_namespace() {
    if let Some(arg) = std::env::args().nth(1) {
        if arg.starts_with("::") || arg.to_lowercase().starts_with("shell:") {
            let _ = std::process::Command::new("explorer.exe").arg(arg).spawn();
            std::process::exit(0);
        }
    }
}

fn show(w: &WebviewWindow) {
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
}

#[tauri::command]
fn launch_path() -> Option<String> {
    std::env::args().nth(1).filter(|a| !a.starts_with('-'))
}

#[tauri::command]
fn set_backdrop(app: tauri::AppHandle, kind: String) {
    let Some(w) = app.get_webview_window("main") else { return };
    let effect = match kind.as_str() {
        "mica" => Some(Effect::Mica),
        "tabbed" => Some(Effect::Tabbed),
        "acrylic" => Some(Effect::Acrylic),
        _ => None,
    };
    let _ = match effect {
        Some(e) => w.set_effects(EffectsBuilder::new().effect(e).build()),
        None => w.set_effects(None),
    };
}

#[tauri::command]
fn windows_build() -> u32 {
    cp_shell::windows_build()
}

fn main() {
    hand_off_shell_namespace();

    let search_hotkey = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space);

    tauri::Builder::default()
        // A second launch (e.g. folder opened from another app) focuses this window instead.
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            if let Some(w) = app.get_webview_window("main") {
                show(&w);
            }
            if let Some(p) = argv.get(1).filter(|a| !a.starts_with('-')) {
                let _ = app.emit("open-path", p.clone());
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, sc, ev| {
                    if *sc == search_hotkey && ev.state() == ShortcutState::Pressed {
                        if let Some(w) = app.get_webview_window("main") {
                            show(&w);
                        }
                        let _ = app.emit("global-search", ());
                    }
                })
                .build(),
        )
        .register_asynchronous_uri_scheme_protocol("thumb", |_ctx, req, res| protocol::thumb(req, res))
        .register_asynchronous_uri_scheme_protocol("preview", |_ctx, req, res| protocol::preview(req, res))
        .setup(move |app| {
            let data_dir = app.path().app_local_data_dir()?;
            let state = App::new(app.handle().clone(), data_dir);
            if let Some(w) = app.get_webview_window("main") {
                // Mica on Windows 11, Acrylic on Windows 10.
                let effect = if cp_shell::windows_build() >= 22000 { Effect::Mica } else { Effect::Acrylic };
                let _ = w.set_effects(EffectsBuilder::new().effect(effect).build());
            }
            state.search.start();
            app.manage(state);

            let _ = app.global_shortcut().register(search_hotkey);

            let open = MenuItem::with_id(app, "open", "Open Capyplorer", true, None::<&str>)?;
            let find = MenuItem::with_id(app, "search", "Search everywhere  (Ctrl+Alt+Space)", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&open, &find, &quit])?;
            TrayIconBuilder::with_id("tray")
                .icon(app.default_window_icon().cloned().expect("icon"))
                .tooltip("Capyplorer")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, ev| match ev.id().as_ref() {
                    "quit" => app.exit(0),
                    id => {
                        if let Some(w) = app.get_webview_window("main") {
                            show(&w);
                        }
                        if id == "search" {
                            let _ = app.emit("global-search", ());
                        }
                    }
                })
                .on_tray_icon_event(|tray, ev| {
                    if let TrayIconEvent::Click { button: MouseButton::Left, .. } = ev {
                        if let Some(w) = tray.app_handle().get_webview_window("main") {
                            show(&w);
                        }
                    }
                })
                .build(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            launch_path,
            set_backdrop,
            windows_build,
            fs::list_dir,
            fs::stat,
            fs::drives,
            fs::known_folders,
            fs::watch,
            fs::unwatch,
            fs::folder_size,
            fs::path_exists,
            fs::complete_path,
            fs::trash_list,
            fs::trash_restore,
            fs::trash_purge,
            ops::job_submit,
            ops::job_pause,
            ops::job_cancel,
            ops::job_resolve,
            ops::undo,
            ops::redo,
            ops::history_state,
            ops::rename,
            ops::rename_preview,
            ops::batch_rename,
            ops::create_new,
            ops::clipboard_set,
            ops::clipboard_get,
            ops::same_volume,
            search::search,
            search::index_status,
            search::index_rebuild,
            search::install_indexer,
            shell::open_path,
            shell::open_with_apps,
            shell::open_with_app,
            shell::open_terminal,
            shell::open_vscode,
            shell::start_drag,
            shell::modifiers,
            shell::accent_color,
            shell::default_manager_get,
            shell::default_manager_set,
            shell::close_window,
            store::store_get,
            store::store_set,
            store::bookmarks,
            store::bookmark_add,
            store::bookmark_remove,
            store::bookmark_reorder,
            store::recent,
            tools::preview_text,
            tools::image_info,
            tools::archive_list,
            tools::task_cancel,
            tools::convert_images,
            tools::pdf_merge,
            tools::pdf_split,
            tools::images_to_pdf,
            tools::archive_extract,
            tools::archive_compress,
            tools::ffmpeg_status,
            tools::ffmpeg_install,
            tools::media_convert,
            tools::find_duplicates,
            tools::disk_usage,
            tools::checksums,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Capyplorer");
}
