//! Owns one index per fixed drive: loads snapshots at startup, rebuilds in the
//! background from the best source (MFT direct → elevated service → walker),
//! keeps up with changes through a recursive watcher overlay, answers queries.

use crate::query::{Post, Query, SortKey};
use crate::{build, mft, pipe, snapshot, Index};
use cp_core::{Cancel, Entry};
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::{Mutex, RwLock};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct IndexStatus {
    /// "idle" | "loading" | "building" | "ready"
    pub state: String,
    pub files: u64,
    pub volumes: Vec<String>,
    /// How the last build read the disk: "mft" | "service" | "walk" | "snapshot".
    pub source: String,
    pub building: Option<String>,
    pub service_available: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    pub path: String,
    #[serde(flatten)]
    pub entry: Entry,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResult {
    pub hits: Vec<Hit>,
    /// Matches found (approximate when metadata filters hit their cap).
    pub total: u64,
    pub elapsed_ms: f64,
    pub error: Option<String>,
}

struct Vol {
    root: String,
    ix: Index,
}

#[derive(Default)]
struct Overlay {
    added: Vec<(String, String, bool)>,
    removed: HashSet<String>,
}

struct Inner {
    vols: RwLock<Vec<Vol>>,
    overlay: Mutex<Overlay>,
    status: Mutex<IndexStatus>,
    dir: PathBuf,
    watcher: Mutex<Option<RecommendedWatcher>>,
    on_status: Box<dyn Fn(IndexStatus) + Send + Sync>,
    rebuild: Mutex<Option<Cancel>>,
}

#[derive(Clone)]
pub struct Searcher(Arc<Inner>);

/// Candidates checked against size:/dm: filters before giving up on an exact total.
const POST_CAP: usize = 50_000;
const OVERLAY_REBUILD: usize = 200_000;

impl Searcher {
    /// `dir` holds the snapshots. Call [`start`](Self::start) to load and build.
    pub fn new(dir: PathBuf, on_status: impl Fn(IndexStatus) + Send + Sync + 'static) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        Searcher(Arc::new(Inner {
            vols: Default::default(),
            overlay: Default::default(),
            status: Mutex::new(IndexStatus { state: "idle".into(), ..Default::default() }),
            dir,
            watcher: Default::default(),
            on_status: Box::new(on_status),
            rebuild: Default::default(),
        }))
    }

    pub fn status(&self) -> IndexStatus {
        let mut s = self.0.status.lock().clone();
        s.service_available = pipe::available();
        s
    }

    fn set_status(&self, f: impl FnOnce(&mut IndexStatus)) {
        let s = {
            let mut g = self.0.status.lock();
            f(&mut g);
            g.files = self.0.vols.read().iter().map(|v| v.ix.nodes.len() as u64).sum::<u64>()
                + self.0.overlay.lock().added.len() as u64;
            g.volumes = self.0.vols.read().iter().map(|v| v.root.clone()).collect();
            g.clone()
        };
        (self.0.on_status)(s);
    }

    /// Load snapshots (instant), start the watcher, then rebuild in the background.
    pub fn start(&self) {
        let me = self.clone();
        std::thread::Builder::new()
            .name("cp-index".into())
            .spawn(move || {
                me.set_status(|s| s.state = "loading".into());
                let roots: Vec<String> = cp_fs::drives()
                    .into_iter()
                    .filter(|d| d.kind == cp_fs::DriveType::Fixed && d.total > 0)
                    .map(|d| d.path.trim_end_matches('\\').to_string())
                    .collect();
                let mut loaded = vec![];
                for r in &roots {
                    if let Ok(ix) = snapshot::load(&me.snap_path(r)) {
                        loaded.push(Vol { root: r.clone(), ix });
                    }
                }
                let had_snapshots = !loaded.is_empty();
                *me.0.vols.write() = loaded;
                me.set_status(|s| {
                    s.state = if had_snapshots { "ready" } else { "building" }.into();
                    s.source = "snapshot".into();
                });
                me.watch(&roots);
                me.rebuild_all(roots);
            })
            .expect("spawn indexer");
    }

    /// Re-read every volume and swap the fresh index in.
    pub fn rebuild_all(&self, roots: Vec<String>) {
        let cancel = Cancel::new();
        if let Some(old) = self.0.rebuild.lock().replace(cancel.clone()) {
            old.cancel();
        }
        for root in roots {
            if cancel.is_cancelled() {
                return;
            }
            self.set_status(|s| {
                s.building = Some(root.clone());
                if s.state != "ready" {
                    s.state = "building".into();
                }
            });
            let started = Instant::now();
            let (ix, source) = match build_volume(&root, &cancel) {
                Some(x) => x,
                None => continue,
            };
            let _ = snapshot::save(&ix, &self.snap_path(&root));
            {
                let mut vols = self.0.vols.write();
                match vols.iter_mut().find(|v| v.root.eq_ignore_ascii_case(&root)) {
                    Some(v) => v.ix = ix,
                    None => vols.push(Vol { root: root.clone(), ix }),
                }
            }
            // The fresh index already contains what the overlay tracked for this volume.
            let prefix = format!("{}\\", root.to_lowercase());
            {
                let mut o = self.0.overlay.lock();
                o.added.retain(|(p, _, _)| !p.to_lowercase().starts_with(&prefix));
                o.removed.retain(|p| !p.starts_with(&prefix));
            }
            let ms = started.elapsed().as_millis();
            self.set_status(|s| {
                s.source = source.into();
                s.building = None;
                s.state = "ready".into();
            });
            eprintln!("[index] {root}: built from {source} in {ms} ms");
        }
        self.set_status(|s| {
            s.building = None;
            s.state = "ready".into();
        });
    }

    fn snap_path(&self, root: &str) -> PathBuf {
        self.0.dir.join(format!("{}.cpix", root.trim_end_matches([':', '\\'])))
    }

    fn watch(&self, roots: &[String]) {
        let me = Arc::downgrade(&self.0);
        let w = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
            let Some(inner) = me.upgrade() else { return };
            let s = Searcher(inner);
            // Errors (buffer overflow) are corrected by the next rebuild.
            if let Ok(ev) = res {
                s.apply(ev);
            }
        });
        let Ok(mut w) = w else { return };
        for r in roots {
            let _ = w.watch(&PathBuf::from(format!("{r}\\")), RecursiveMode::Recursive);
        }
        *self.0.watcher.lock() = Some(w);
    }

    fn apply(&self, ev: notify::Event) {
        use notify::event::{ModifyKind, RenameMode};
        let (adds, removes): (bool, bool) = match ev.kind {
            EventKind::Create(_) => (true, false),
            EventKind::Remove(_) => (false, true),
            EventKind::Modify(ModifyKind::Name(RenameMode::From)) => (false, true),
            EventKind::Modify(ModifyKind::Name(RenameMode::To)) => (true, false),
            EventKind::Modify(ModifyKind::Name(RenameMode::Both)) => {
                if let [from, to] = &ev.paths[..] {
                    self.removed(from);
                    self.added(to);
                }
                return;
            }
            _ => return,
        };
        for p in &ev.paths {
            if adds {
                self.added(p);
            } else if removes {
                self.removed(p);
            }
        }
        if self.0.overlay.lock().added.len() > OVERLAY_REBUILD {
            let roots = self.0.vols.read().iter().map(|v| v.root.clone()).collect();
            let me = self.clone();
            std::thread::spawn(move || me.rebuild_all(roots));
        }
    }

    fn added(&self, p: &std::path::Path) {
        let path = p.to_string_lossy().into_owned();
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let dir = p.is_dir();
        let mut o = self.0.overlay.lock();
        o.removed.remove(&path.to_lowercase());
        o.added.push((path, name, dir));
    }

    fn removed(&self, p: &std::path::Path) {
        let path = p.to_string_lossy().to_lowercase();
        let mut o = self.0.overlay.lock();
        o.added.retain(|(a, _, _)| a.to_lowercase() != path);
        o.removed.insert(path);
    }

    /// Run a query. `scope` restricts to a folder; `offset`/`limit` page the hits.
    pub fn search(&self, input: &str, scope: Option<&str>, sort: SortKey, offset: usize, limit: usize) -> SearchResult {
        let t0 = Instant::now();
        let (now, tz) = now_and_tz();
        let q = match Query::parse(input, now, tz) {
            Ok(q) if !q.is_empty() => q,
            Ok(_) => return SearchResult { hits: vec![], total: 0, elapsed_ms: 0.0, error: None },
            Err(e) => return SearchResult { hits: vec![], total: 0, elapsed_ms: 0.0, error: Some(e) },
        };
        let vols = self.0.vols.read();
        let scope_l = scope.map(|s| s.trim_end_matches('\\').to_lowercase());

        // 1. Name/path match across all volumes in parallel. (vol, node, score)
        let mut cands: Vec<(u16, u32, u32)> = vec![];
        for (vi, v) in vols.iter().enumerate() {
            let scope_node = match &scope_l {
                None => None,
                Some(s) if s.starts_with(&v.root.to_lowercase()) => match v.ix.find(s) {
                    Some(n) => Some(n),
                    None => continue,
                },
                Some(_) => continue,
            };
            let ix = &v.ix;
            let mut found: Vec<(u16, u32, u32)> = (1..ix.nodes.len() as u32)
                .into_par_iter()
                .filter(|&i| q.matches(ix, i) && scope_node.is_none_or(|s| i != s && ix.is_under(i, s)))
                .map(|i| (vi as u16, i, q.score(ix.lname(i))))
                .collect();
            cands.append(&mut found);
        }
        // Overlay entries (created since the last build) use vol = u16::MAX and index into `extra`.
        let o = self.0.overlay.lock();
        let extra: Vec<&(String, String, bool)> = o
            .added
            .iter()
            .filter(|(p, n, d)| {
                q.matches_raw(n, p, *d)
                    && scope_l.as_ref().is_none_or(|s| p.to_lowercase().starts_with(&format!("{s}\\")))
            })
            .collect();
        for (k, (_, n, _)) in extra.iter().enumerate() {
            cands.push((u16::MAX, k as u32, q.score(n.to_lowercase().as_bytes())));
        }

        let path_of = |c: &(u16, u32, u32)| -> String {
            if c.0 == u16::MAX { extra[c.1 as usize].0.clone() } else { vols[c.0 as usize].ix.path(c.1) }
        };
        let gone = |p: &str| -> bool {
            if o.removed.is_empty() {
                return false;
            }
            let l = p.to_lowercase();
            // removed itself, or under a removed folder
            l.match_indices('\\').map(|(i, _)| &l[..i]).chain(std::iter::once(l.as_str())).any(|a| o.removed.contains(a))
        };

        // 2. Order. Relevance/name/path come from the index; size/date sort happens in the UI on the page.
        match sort {
            SortKey::Name => cands.par_sort_unstable_by(|a, b| name_l(&vols, &extra, a).cmp(&name_l(&vols, &extra, b))),
            SortKey::Path => {
                let mut keyed: Vec<(String, (u16, u32, u32))> = cands.par_iter().map(|c| (path_of(c).to_lowercase(), *c)).collect();
                keyed.par_sort_unstable_by(|a, b| a.0.cmp(&b.0));
                cands = keyed.into_iter().map(|k| k.1).collect();
            }
            _ => cands.par_sort_unstable_by_key(|c| (c.2, c.0, c.1)),
        }

        // 3. Metadata filters and paging.
        let total;
        let page: Vec<Hit>;
        if q.post.is_empty() {
            total = cands.len() as u64;
            page = cands
                .iter()
                .skip(offset)
                .take(limit * 2)
                .collect::<Vec<_>>()
                .par_iter()
                .filter_map(|c| {
                    let p = path_of(c);
                    if gone(&p) {
                        return None;
                    }
                    cp_fs::stat(&p).ok().map(|entry| Hit { path: p, entry })
                })
                .collect::<Vec<_>>()
                .into_iter()
                .take(limit)
                .collect();
        } else {
            let checked: Vec<Hit> = cands
                .iter()
                .take(POST_CAP)
                .collect::<Vec<_>>()
                .par_iter()
                .filter_map(|c| {
                    let p = path_of(c);
                    if gone(&p) {
                        return None;
                    }
                    let entry = cp_fs::stat(&p).ok()?;
                    let ok = q.post.iter().all(|f| match *f {
                        Post::Size(c, x) => !entry.is_dir && c.test(entry.size as i64, x),
                        Post::Modified(c, x) => c.test(entry.modified, x),
                    });
                    ok.then_some(Hit { path: p, entry })
                })
                .collect();
            total = checked.len() as u64;
            page = checked.into_iter().skip(offset).take(limit).collect();
        }
        SearchResult { hits: page, total, elapsed_ms: t0.elapsed().as_secs_f64() * 1000.0, error: None }
    }
}

fn name_l<'a>(vols: &'a [Vol], extra: &'a [&(String, String, bool)], c: &(u16, u32, u32)) -> std::borrow::Cow<'a, [u8]> {
    if c.0 == u16::MAX {
        std::borrow::Cow::Owned(extra[c.1 as usize].1.to_lowercase().into_bytes())
    } else {
        std::borrow::Cow::Borrowed(vols[c.0 as usize].ix.lname(c.1))
    }
}

/// Best available source for one volume; `None` if cancelled or unreadable.
fn build_volume(root: &str, cancel: &Cancel) -> Option<(Index, &'static str)> {
    let ntfs = cp_fs::drives().iter().any(|d| d.path.trim_end_matches('\\').eq_ignore_ascii_case(root) && d.fs == "NTFS");
    if ntfs {
        if let Ok(recs) = mft::enum_volume(root) {
            return Some((build::from_records(root, &recs), "mft"));
        }
        if pipe::available() {
            if let Ok(recs) = pipe::request_enum(root) {
                return Some((build::from_records(root, &recs), "service"));
            }
        }
    }
    // Walking is the slow path: be a good citizen while the user works.
    lower_priority();
    build::walk_volume(root, cancel).ok().map(|ix| (ix, "walk"))
}

fn lower_priority() {
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
    unsafe { let _ = SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN); }
}

/// Current UTC ms and the local offset (handles DST through the OS).
fn now_and_tz() -> (i64, i64) {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime};
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    let ft_now = ((now + 11_644_473_600_000) * 10_000) as u64;
    let ft = FILETIME { dwLowDateTime: ft_now as u32, dwHighDateTime: (ft_now >> 32) as u32 };
    let (mut utc, mut local, mut lft) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
    let tz = unsafe {
        if FileTimeToSystemTime(&ft, &mut utc).is_ok()
            && SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_ok()
            && SystemTimeToFileTime(&local, &mut lft).is_ok()
        {
            let l = ((lft.dwHighDateTime as u64) << 32) | lft.dwLowDateTime as u64;
            (l as i64 - ft_now as i64) / 10_000
        } else {
            0
        }
    };
    (now, tz)
}

/// Used by tests and benches: wrap a ready-made index.
impl Searcher {
    pub fn with_index(root: &str, ix: Index) -> Self {
        let s = Searcher::new(std::env::temp_dir().join("cp-index-test"), |_| {});
        s.0.vols.write().push(Vol { root: root.into(), ix });
        s
    }

    /// Index a folder as if it were a volume (tests, benches).
    pub fn walk_into(root_path: &str) -> Self {
        let ix = build::walk_volume(root_path, &Cancel::new()).expect("walk");
        Searcher::with_index(root_path, ix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_real_folder() {
        let d = std::env::temp_dir().join(format!("cpix-search-{}", std::process::id()));
        std::fs::create_dir_all(d.join("music/old")).unwrap();
        std::fs::write(d.join("music/song.mp3"), vec![0u8; 2048]).unwrap();
        std::fs::write(d.join("music/old/song-old.mp3"), b"x").unwrap();
        std::fs::write(d.join("notes.txt"), b"x").unwrap();
        let root = d.to_string_lossy().into_owned();
        let s = Searcher::walk_into(&root);

        let r = s.search("song", None, SortKey::Relevance, 0, 50);
        assert_eq!(r.total, 2);
        assert_eq!(r.hits[0].entry.name, "song.mp3", "exact stem ranks first");

        let r = s.search("*.mp3 size:>1kb", None, SortKey::Relevance, 0, 50);
        assert_eq!(r.hits.len(), 1);
        assert_eq!(r.hits[0].entry.size, 2048);

        let scope = format!("{root}\\music\\old");
        let r = s.search("mp3", Some(&scope), SortKey::Relevance, 0, 50);
        assert_eq!(r.hits.len(), 1);

        // live overlay: a removed file disappears, an added one appears
        s.removed(&d.join("notes.txt"));
        assert_eq!(s.search("notes", None, SortKey::Relevance, 0, 50).hits.len(), 0);
        std::fs::write(d.join("fresh.txt"), b"x").unwrap();
        s.added(&d.join("fresh.txt"));
        assert_eq!(s.search("fresh", None, SortKey::Relevance, 0, 50).hits.len(), 1);

        assert!(s.search("regex:(", None, SortKey::Relevance, 0, 50).error.is_some());
        std::fs::remove_dir_all(d).unwrap();
    }
}
