use crate::state::App;
use cp_core::Result;
use cp_store::Bookmark;
use tauri::State;

#[tauri::command]
pub fn store_get(app: State<'_, App>, key: String) -> Result<Option<String>> {
    app.store.get(&key)
}

#[tauri::command]
pub fn store_set(app: State<'_, App>, key: String, value: String) -> Result<()> {
    app.store.set(&key, &value)
}

#[tauri::command]
pub fn bookmarks(app: State<'_, App>) -> Result<Vec<Bookmark>> {
    app.store.bookmarks()
}

#[tauri::command]
pub fn bookmark_add(app: State<'_, App>, path: String, name: String) -> Result<()> {
    app.store.add_bookmark(&path, &name)
}

#[tauri::command]
pub fn bookmark_remove(app: State<'_, App>, path: String) -> Result<()> {
    app.store.remove_bookmark(&path)
}

#[tauri::command]
pub fn bookmark_reorder(app: State<'_, App>, paths: Vec<String>) -> Result<()> {
    app.store.reorder_bookmarks(&paths)
}

#[tauri::command]
pub fn recent(app: State<'_, App>) -> Result<Vec<String>> {
    app.store.recent(12)
}
