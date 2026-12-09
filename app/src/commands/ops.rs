use super::blocking;
use crate::state::App;
use cp_core::Result;
use cp_ops::{HistoryState, JobSpec, RenameRule, Resolution};
use tauri::State;

#[tauri::command]
pub fn job_submit(app: State<'_, App>, spec: JobSpec) -> u64 {
    app.ops.submit(spec)
}

#[tauri::command]
pub fn job_pause(app: State<'_, App>, id: u64, paused: bool) {
    app.ops.pause(id, paused)
}

#[tauri::command]
pub fn job_cancel(app: State<'_, App>, id: u64) {
    app.ops.cancel(id)
}

#[tauri::command]
pub fn job_resolve(app: State<'_, App>, id: u64, resolution: Resolution, apply_all: bool) {
    app.ops.resolve(id, resolution, apply_all)
}

#[tauri::command]
pub async fn undo(app: State<'_, App>) -> Result<HistoryState> {
    let a = app.inner().clone();
    blocking(move || a.ops.undo()).await
}

#[tauri::command]
pub async fn redo(app: State<'_, App>) -> Result<HistoryState> {
    let a = app.inner().clone();
    blocking(move || a.ops.redo()).await
}

#[tauri::command]
pub fn history_state(app: State<'_, App>) -> HistoryState {
    app.ops.history().state()
}

#[tauri::command]
pub async fn rename(app: State<'_, App>, path: String, new_name: String) -> Result<String> {
    let a = app.inner().clone();
    blocking(move || {
        let to = cp_ops::rename(a.ops.history(), &path, &new_name)?;
        let _ = a.store.path_moved(&path, &to);
        Ok(to)
    })
    .await
}

#[tauri::command]
pub fn rename_preview(names: Vec<String>, rule: RenameRule) -> Vec<std::result::Result<String, String>> {
    cp_ops::rename_preview(&names, &rule)
}

#[tauri::command]
pub async fn batch_rename(app: State<'_, App>, dir: String, pairs: Vec<(String, String)>) -> Result<()> {
    let a = app.inner().clone();
    blocking(move || cp_ops::batch_rename(a.ops.history(), &dir, &pairs)).await
}

#[tauri::command]
pub async fn create_new(app: State<'_, App>, dir: String, name: String, folder: bool) -> Result<String> {
    let a = app.inner().clone();
    blocking(move || cp_ops::create_new(a.ops.history(), &dir, &name, folder)).await
}

#[tauri::command]
pub async fn clipboard_set(paths: Vec<String>, cut: bool) -> Result<()> {
    blocking(move || cp_shell::clipboard_set_files(&paths, cut)).await
}

#[derive(serde::Serialize)]
pub struct ClipFiles {
    paths: Vec<String>,
    cut: bool,
}

#[tauri::command]
pub async fn clipboard_get() -> Result<Option<ClipFiles>> {
    blocking(|| Ok(cp_shell::clipboard_files()?.map(|(paths, cut)| ClipFiles { paths, cut }))).await
}

#[tauri::command]
pub fn same_volume(a: String, b: String) -> bool {
    cp_ops::same_volume(&a, &b)
}
