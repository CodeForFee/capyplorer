use cp_core::Cancel;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

/// Everything the commands need. Cheap to clone (all Arcs).
#[derive(Clone)]
pub struct App {
    pub handle: AppHandle,
    pub ops: Arc<cp_ops::Engine>,
    pub search: cp_index::Searcher,
    pub store: Arc<cp_store::Store>,
    pub watcher: Arc<cp_fs::DirWatcher>,
    /// Current listing per pane; a new listing cancels the previous one.
    pub listings: Arc<Mutex<HashMap<u32, Cancel>>>,
    pub tasks: Arc<Mutex<HashMap<u64, Cancel>>>,
    pub next_task: Arc<AtomicU64>,
    pub data_dir: PathBuf,
}

impl App {
    pub fn new(handle: AppHandle, data_dir: PathBuf) -> Self {
        let h = handle.clone();
        let ops = cp_ops::Engine::new(move |ev| {
            let _ = h.emit("ops", ev);
        });
        let h = handle.clone();
        let search = cp_index::Searcher::new(data_dir.join("index"), move |s| {
            let _ = h.emit("index-status", s);
        });
        let h = handle.clone();
        let watcher = cp_fs::DirWatcher::new(move |dir| {
            let _ = h.emit("dir-changed", dir);
        })
        .expect("file watcher");
        let store = cp_store::Store::open(&data_dir.join("capyplorer.db")).unwrap_or_else(|e| {
            eprintln!("store: {e}; using memory");
            cp_store::Store::memory().expect("sqlite")
        });
        App {
            handle,
            ops: Arc::new(ops),
            search,
            store: Arc::new(store),
            watcher: Arc::new(watcher),
            listings: Default::default(),
            tasks: Default::default(),
            next_task: Arc::new(AtomicU64::new(1)),
            data_dir,
        }
    }

    pub fn bin_dir(&self) -> PathBuf {
        self.data_dir.join("bin")
    }

    pub fn task_id(&self) -> u64 {
        self.next_task.fetch_add(1, Ordering::Relaxed)
    }
}
