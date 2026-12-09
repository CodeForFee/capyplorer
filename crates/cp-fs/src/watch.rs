use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Watches the folders open in panes (non-recursive, ReadDirectoryChangesW) and
/// calls `on_change(dir)` at most once per `DEBOUNCE` per folder, so a 10k-file
/// copy into an open folder means ~6 refreshes a second, not 10k.
pub struct DirWatcher {
    inner: Mutex<RecommendedWatcher>,
    refs: Mutex<HashMap<PathBuf, usize>>,
}

const DEBOUNCE: Duration = Duration::from_millis(150);

impl DirWatcher {
    pub fn new(on_change: impl Fn(String) + Send + Sync + 'static) -> notify::Result<Self> {
        let pending: Arc<Mutex<HashMap<PathBuf, Instant>>> = Default::default();
        let on_change = Arc::new(on_change);
        let p = pending.clone();
        let watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            let Ok(ev) = res else { return };
            for path in ev.paths {
                let Some(dir) = path.parent().map(Path::to_path_buf) else { continue };
                let mut map = p.lock();
                if map.contains_key(&dir) {
                    continue; // a flush is already scheduled
                }
                map.insert(dir.clone(), Instant::now());
                let (p2, cb) = (p.clone(), on_change.clone());
                std::thread::spawn(move || {
                    std::thread::sleep(DEBOUNCE);
                    p2.lock().remove(&dir);
                    cb(dir.to_string_lossy().into_owned());
                });
            }
        })?;
        Ok(Self { inner: Mutex::new(watcher), refs: Default::default() })
    }

    /// Ref-counted: two panes on the same folder share one OS watch.
    pub fn watch(&self, dir: &str) {
        let p = PathBuf::from(dir);
        let mut refs = self.refs.lock();
        let n = refs.entry(p.clone()).or_insert(0);
        *n += 1;
        if *n == 1 {
            let _ = self.inner.lock().watch(&p, RecursiveMode::NonRecursive);
        }
    }

    pub fn unwatch(&self, dir: &str) {
        let p = PathBuf::from(dir);
        let mut refs = self.refs.lock();
        if let Some(n) = refs.get_mut(&p) {
            *n -= 1;
            if *n == 0 {
                refs.remove(&p);
                let _ = self.inner.lock().unwatch(&p);
            }
        }
    }
}
