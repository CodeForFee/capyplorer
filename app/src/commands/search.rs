use super::blocking;
use crate::state::App;
use cp_core::{Error, Result};
use cp_index::{IndexStatus, SearchResult, SortKey};
use tauri::State;

#[tauri::command]
pub async fn search(app: State<'_, App>, query: String, scope: Option<String>, sort: Option<SortKey>, offset: Option<usize>, limit: Option<usize>) -> Result<SearchResult> {
    let s = app.search.clone();
    blocking(move || Ok(s.search(&query, scope.as_deref(), sort.unwrap_or_default(), offset.unwrap_or(0), limit.unwrap_or(300).min(5000)))).await
}

#[tauri::command]
pub fn index_status(app: State<'_, App>) -> IndexStatus {
    app.search.status()
}

#[tauri::command]
pub async fn index_rebuild(app: State<'_, App>) -> Result<()> {
    let s = app.search.clone();
    let roots: Vec<String> = s.status().volumes;
    std::thread::spawn(move || s.rebuild_all(roots));
    Ok(())
}

/// Install the elevated MFT reader (one UAC prompt), then rebuild from it.
#[tauri::command]
pub async fn install_indexer(app: State<'_, App>) -> Result<bool> {
    let exe = std::env::current_exe()?.with_file_name("capyplorer-indexer.exe");
    if !exe.is_file() {
        return Err(Error::NotFound(format!("{} (build cp-indexer-svc)", exe.display())));
    }
    let s = app.search.clone();
    blocking(move || {
        let ok = cp_shell::run_elevated(&exe.to_string_lossy(), "install")?;
        if ok {
            // Give the service a moment to open its pipe.
            for _ in 0..20 {
                if cp_index::pipe::available() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(150));
            }
            let roots = s.status().volumes;
            std::thread::spawn(move || s.rebuild_all(roots));
        }
        Ok(ok)
    })
    .await
}
