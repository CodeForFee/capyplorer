use super::blocking;
use crate::state::App;
use cp_core::{Cancel, Entry, Result};
use tauri::ipc::Channel;
use tauri::State;

/// Stream a folder's entries to the UI. A newer listing for the same pane
/// cancels this one, so fast back/forward never queues up stale work.
#[tauri::command]
pub async fn list_dir(app: State<'_, App>, path: String, pane: u32, on_batch: Channel<Vec<Entry>>) -> Result<usize> {
    let cancel = Cancel::new();
    if let Some(old) = app.listings.lock().insert(pane, cancel.clone()) {
        old.cancel();
    }
    let a = app.inner().clone();
    blocking(move || {
        let r = cp_fs::list_dir(&path, 512, &cancel, |batch| {
            let _ = on_batch.send(batch);
        });
        let _ = a.store.touch_recent(&path);
        r
    })
    .await
}

#[tauri::command]
pub async fn stat(path: String) -> Result<Entry> {
    blocking(move || cp_fs::stat(&path)).await
}

#[tauri::command]
pub async fn drives() -> Result<Vec<cp_fs::Drive>> {
    blocking(|| Ok(cp_fs::drives())).await
}

#[tauri::command]
pub fn known_folders() -> Vec<cp_shell::KnownFolder> {
    cp_shell::known_folders()
}

#[tauri::command]
pub fn watch(app: State<'_, App>, path: String) {
    app.watcher.watch(&path);
}

#[tauri::command]
pub fn unwatch(app: State<'_, App>, path: String) {
    app.watcher.unwatch(&path);
}

#[tauri::command]
pub async fn folder_size(path: String) -> Result<cp_fs::DirSize> {
    blocking(move || cp_fs::dir_size(&path, &Cancel::new())).await
}

#[tauri::command]
pub fn path_exists(path: String) -> bool {
    std::path::Path::new(&path).exists()
}

/// Directory names starting with `prefix`, for the address bar's autocomplete.
#[tauri::command]
pub async fn complete_path(input: String) -> Result<Vec<String>> {
    blocking(move || {
        let (dir, prefix) = match input.rfind('\\') {
            Some(i) => (input[..=i].to_string(), input[i + 1..].to_lowercase()),
            None => return Ok(vec![]),
        };
        let mut out = vec![];
        let _ = cp_fs::list_dir(&dir, 4096, &Cancel::new(), |batch| {
            for e in batch {
                if e.is_dir && e.name.to_lowercase().starts_with(&prefix) && out.len() < 12 {
                    out.push(format!("{dir}{}", e.name));
                }
            }
        });
        out.sort_by_key(|s| s.to_lowercase());
        Ok(out)
    })
    .await
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrashItem {
    id: String,
    name: String,
    original: String,
    deleted: i64,
}

#[tauri::command]
pub async fn trash_list() -> Result<Vec<TrashItem>> {
    blocking(|| {
        let items = trash::os_limited::list().map_err(cp_core::Error::other)?;
        Ok(items
            .into_iter()
            .map(|i| TrashItem {
                id: i.id.to_string_lossy().into_owned(),
                original: i.original_parent.join(&i.name).to_string_lossy().into_owned(),
                name: i.name.to_string_lossy().into_owned(),
                deleted: i.time_deleted * 1000,
            })
            .collect())
    })
    .await
}

fn trash_pick(ids: &[String]) -> Result<Vec<trash::TrashItem>> {
    let items = trash::os_limited::list().map_err(cp_core::Error::other)?;
    Ok(items.into_iter().filter(|i| ids.iter().any(|id| *id == i.id.to_string_lossy())).collect())
}

#[tauri::command]
pub async fn trash_restore(ids: Vec<String>) -> Result<()> {
    blocking(move || trash::os_limited::restore_all(trash_pick(&ids)?).map_err(cp_core::Error::other)).await
}

/// Permanently delete items from the Recycle Bin (UI confirms first).
#[tauri::command]
pub async fn trash_purge(ids: Vec<String>) -> Result<()> {
    blocking(move || trash::os_limited::purge_all(trash_pick(&ids)?).map_err(cp_core::Error::other)).await
}
