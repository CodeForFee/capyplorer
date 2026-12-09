use crate::engine::{Conflict, ConflictPolicy, Ctl, Event, JobKind, JobProgress, JobSpec, JobState, Resolution, Sink};
use crate::history::History;
use crate::paths::same_volume;
use cp_core::{Error, Result};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const MAX_ERRORS: usize = 50;
const TICK: Duration = Duration::from_millis(100);

pub(crate) fn queued(id: u64, spec: &JobSpec) -> JobProgress {
    JobProgress {
        id,
        kind: spec.kind,
        state: JobState::Queued,
        bytes_done: 0,
        bytes_total: 0,
        files_done: 0,
        files_total: spec.sources.len() as u64,
        current: String::new(),
        speed: 0,
        dest: spec.dest.clone(),
        errors: vec![],
    }
}

/// Mutable state of one running job plus its reporting plumbing.
struct Run<'a> {
    p: JobProgress,
    ctl: &'a Ctl,
    sink: &'a Sink,
    policy: ConflictPolicy,
    verify: bool,
    last_emit: Instant,
    speed_mark: (Instant, u64),
    created: Vec<String>,
    moved: Vec<(String, String)>,
}

impl Run<'_> {
    fn emit(&mut self, force: bool) {
        let now = Instant::now();
        if !force && now - self.last_emit < TICK {
            return;
        }
        let dt = (now - self.speed_mark.0).as_secs_f64();
        if dt >= 0.5 {
            let inst = (self.p.bytes_done.saturating_sub(self.speed_mark.1)) as f64 / dt;
            self.p.speed = if self.p.speed == 0 { inst as u64 } else { (self.p.speed as f64 * 0.6 + inst * 0.4) as u64 };
            self.speed_mark = (now, self.p.bytes_done);
        }
        self.last_emit = now;
        (self.sink)(Event::Progress(self.p.clone()));
    }

    fn fail(&mut self, what: &Path, e: impl std::fmt::Display) {
        if self.p.errors.len() < MAX_ERRORS {
            self.p.errors.push(format!("{}: {e}", what.display()));
        }
    }

    /// Block while paused. Returns Err(Cancelled) if cancelled meanwhile.
    fn gate(&mut self) -> Result<()> {
        if self.ctl.paused.load(Ordering::Relaxed) {
            self.p.state = JobState::Paused;
            self.emit(true);
            while self.ctl.paused.load(Ordering::Relaxed) && !self.ctl.cancel.is_cancelled() {
                std::thread::sleep(Duration::from_millis(50));
            }
            self.p.state = JobState::Running;
            self.speed_mark = (Instant::now(), self.p.bytes_done);
            self.emit(true);
        }
        self.ctl.cancel.check()
    }

    /// Decide what to do when `dst` exists. `None` = skip.
    fn resolve(&mut self, src: &Path, dst: &Path) -> Result<Option<PathBuf>> {
        let pick = |r: Resolution, dst: &Path| -> Result<Option<PathBuf>> {
            Ok(match r {
                Resolution::Skip => None,
                Resolution::Replace => Some(dst.to_path_buf()),
                Resolution::KeepBoth => Some(keep_both(dst)),
                Resolution::Cancel => return Err(Error::Cancelled),
            })
        };
        match self.policy {
            ConflictPolicy::Skip => pick(Resolution::Skip, dst),
            ConflictPolicy::Replace => pick(Resolution::Replace, dst),
            ConflictPolicy::KeepBoth => pick(Resolution::KeepBoth, dst),
            ConflictPolicy::ReplaceOlder => {
                let newer = mtime(src) > mtime(dst);
                pick(if newer { Resolution::Replace } else { Resolution::Skip }, dst)
            }
            ConflictPolicy::Ask => {
                let (ss, ds) = (size(src), size(dst));
                self.p.state = JobState::Conflict;
                self.emit(true);
                (self.sink)(Event::Conflict(Conflict {
                    job_id: self.p.id,
                    src: src.to_string_lossy().into(),
                    dst: dst.to_string_lossy().into(),
                    src_size: ss,
                    dst_size: ds,
                    src_modified: mtime(src),
                    dst_modified: mtime(dst),
                }));
                let (r, all) = loop {
                    match self.ctl.resolve_rx.recv_timeout(Duration::from_millis(200)) {
                        Ok(x) => break x,
                        Err(_) if self.ctl.cancel.is_cancelled() => return Err(Error::Cancelled),
                        Err(_) => {}
                    }
                };
                if all {
                    self.policy = match r {
                        Resolution::Skip => ConflictPolicy::Skip,
                        Resolution::Replace => ConflictPolicy::Replace,
                        Resolution::KeepBoth => ConflictPolicy::KeepBoth,
                        Resolution::Cancel => ConflictPolicy::Ask,
                    };
                }
                self.p.state = JobState::Running;
                self.speed_mark = (Instant::now(), self.p.bytes_done);
                pick(r, dst)
            }
        }
    }
}

fn mtime(p: &Path) -> i64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}
fn size(p: &Path) -> u64 {
    std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}
fn keep_both(dst: &Path) -> PathBuf {
    let dir = dst.parent().unwrap_or(Path::new(""));
    let name = dst.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    dir.join(cp_core::unique_name(&name, |n| dir.join(n).exists()))
}

/// Run a copy or move job to completion (or cancellation).
pub(crate) fn run(id: u64, spec: &JobSpec, ctl: &Ctl, sink: &Sink, history: &History) {
    let mut r = Run {
        p: queued(id, spec),
        ctl,
        sink,
        policy: spec.policy,
        verify: spec.verify,
        last_emit: Instant::now(),
        speed_mark: (Instant::now(), 0),
        created: vec![],
        moved: vec![],
    };
    r.p.state = JobState::Running;
    r.emit(true);
    let result = execute(&mut r, spec);
    r.p.state = match &result {
        Ok(()) if r.p.errors.is_empty() => JobState::Done,
        Ok(()) => JobState::Failed,
        Err(Error::Cancelled) => JobState::Cancelled,
        Err(e) => {
            r.p.errors.push(e.to_string());
            JobState::Failed
        }
    };
    r.p.current.clear();
    r.emit(true);
    // Whatever completed (even if cancelled midway) stays undoable.
    history.push_created(std::mem::take(&mut r.created));
    history.push_move(std::mem::take(&mut r.moved));
}

fn execute(r: &mut Run, spec: &JobSpec) -> Result<()> {
    let dest = PathBuf::from(spec.dest.as_deref().ok_or_else(|| Error::Invalid("no destination".into()))?);
    if !dest.is_dir() {
        return Err(Error::NotFound(dest.display().to_string()));
    }
    // Plan: totals first so the bar is honest.
    let mut plan = vec![];
    for s in &spec.sources {
        let src = PathBuf::from(s);
        let name = src.file_name().ok_or_else(|| Error::Invalid(format!("cannot copy {s}")))?;
        let mut dst = dest.join(name);
        if src.is_dir() && dest.starts_with(&src) {
            return Err(Error::Invalid(format!("Cannot put \"{}\" inside itself", src.display())));
        }
        let same = dst.as_os_str().eq_ignore_ascii_case(src.as_os_str());
        if same {
            if spec.kind == JobKind::Move {
                continue; // moving onto itself is a no-op
            }
            dst = keep_both(&dst); // paste in the same folder → "name (2)"
        }
        plan.push((src, dst));
    }
    let fast_move = spec.kind == JobKind::Move && spec.dest.as_deref().is_some_and(|d| {
        spec.sources.first().is_some_and(|s| same_volume(s, d))
    });
    if !fast_move {
        r.p.files_total = 0;
        for (src, _) in &plan {
            r.ctl.cancel.check()?;
            let (b, f) = measure(src, &r.ctl.cancel)?;
            r.p.bytes_total += b;
            r.p.files_total += f;
        }
        if r.p.files_total == 0 {
            r.p.files_total = plan.len() as u64;
        }
    }
    r.emit(true);

    for (src, dst) in plan {
        r.gate()?;
        let existed = dst.exists();
        if fast_move {
            move_same_volume(r, &src, &dst)?;
        } else {
            copy_any(r, &src, &dst, spec.kind == JobKind::Move)?;
            if !existed && dst.exists() {
                if spec.kind == JobKind::Move {
                    r.moved.push((src.to_string_lossy().into(), dst.to_string_lossy().into()));
                } else {
                    r.created.push(dst.to_string_lossy().into());
                }
            }
        }
    }
    Ok(())
}

/// Same-volume move: a rename, merging into existing folders.
fn move_same_volume(r: &mut Run, src: &Path, dst: &Path) -> Result<()> {
    r.gate()?;
    r.p.current = src.to_string_lossy().into();
    r.emit(false);
    if !dst.exists() || dst.as_os_str().eq_ignore_ascii_case(src.as_os_str()) {
        match std::fs::rename(src, dst) {
            Ok(()) => {
                r.moved.push((src.to_string_lossy().into(), dst.to_string_lossy().into()));
                r.p.files_done += 1;
            }
            Err(e) => r.fail(src, e),
        }
        return Ok(());
    }
    if src.is_dir() && dst.is_dir() {
        for child in std::fs::read_dir(src)? {
            let child = child?.path();
            let target = dst.join(child.file_name().unwrap_or_default());
            move_same_volume(r, &child, &target)?;
        }
        let _ = std::fs::remove_dir(src); // only if now empty
        return Ok(());
    }
    if let Some(target) = r.resolve(src, dst)? {
        if target == dst {
            if let Err(e) = remove_any(dst) {
                r.fail(dst, e);
                return Ok(());
            }
        }
        match std::fs::rename(src, &target) {
            Ok(()) => r.moved.push((src.to_string_lossy().into(), target.to_string_lossy().into())),
            Err(e) => r.fail(src, e),
        }
    }
    r.p.files_done += 1;
    Ok(())
}

/// Copy a file or tree; with `delete_source`, it is a cross-volume move.
fn copy_any(r: &mut Run, src: &Path, dst: &Path, delete_source: bool) -> Result<()> {
    r.gate()?;
    let md = match std::fs::symlink_metadata(src) {
        Ok(m) => m,
        Err(e) => {
            r.fail(src, e);
            return Ok(());
        }
    };
    if md.is_dir() {
        if let Err(e) = std::fs::create_dir_all(dst) {
            r.fail(dst, e);
            return Ok(());
        }
        let children = match std::fs::read_dir(src) {
            Ok(c) => c,
            Err(e) => {
                r.fail(src, e);
                return Ok(());
            }
        };
        for c in children.flatten() {
            let path = c.path();
            copy_any(r, &path, &dst.join(c.file_name()), delete_source)?;
        }
        if delete_source {
            let _ = std::fs::remove_dir(src);
        }
        return Ok(());
    }
    let len = md.len();
    let target = if dst.exists() {
        match r.resolve(src, dst)? {
            Some(t) => t,
            None => {
                r.p.bytes_done += len;
                r.p.files_done += 1;
                return Ok(());
            }
        }
    } else {
        dst.to_path_buf()
    };
    r.p.current = src.to_string_lossy().into();
    let base = r.p.bytes_done;
    let res = copy_file(src, &target, len, |done| {
        r.p.bytes_done = base + done;
        r.emit(false);
        if r.ctl.paused.load(Ordering::Relaxed) {
            let _ = r.gate();
        }
        !r.ctl.cancel.is_cancelled()
    });
    r.p.bytes_done = base + len;
    r.p.files_done += 1;
    match res {
        Ok(()) => {
            if r.verify {
                match (hash_file(src), hash_file(&target)) {
                    (Ok(a), Ok(b)) if a == b => {}
                    _ => {
                        r.fail(&target, "verification failed: copy differs from source");
                        return Ok(());
                    }
                }
            }
            if delete_source {
                if let Err(e) = std::fs::remove_file(src) {
                    r.fail(src, e);
                }
            }
        }
        Err(Error::Cancelled) => {
            let _ = std::fs::remove_file(&target); // no half-copied files left behind
            return Err(Error::Cancelled);
        }
        Err(e) => r.fail(src, e),
    }
    r.emit(false);
    Ok(())
}

fn measure(p: &Path, cancel: &cp_core::Cancel) -> Result<(u64, u64)> {
    let md = std::fs::symlink_metadata(p)?;
    if !md.is_dir() {
        return Ok((md.len(), 1));
    }
    let (mut b, mut f) = (0, 0);
    let mut stack = vec![p.to_path_buf()];
    while let Some(d) = stack.pop() {
        cancel.check()?;
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() {
                stack.push(e.path());
            } else {
                f += 1;
                b += e.metadata().map(|m| m.len()).unwrap_or(0);
            }
        }
    }
    Ok((b, f))
}

fn remove_any(p: &Path) -> std::io::Result<()> {
    if p.is_dir() {
        std::fs::remove_dir_all(p)
    } else {
        std::fs::remove_file(p)
    }
}

pub(crate) fn hash_file(p: &Path) -> std::io::Result<u64> {
    use std::io::Read;
    let mut f = std::fs::File::open(p)?;
    let mut h = xxhash_rust::xxh3::Xxh3::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            return Ok(h.digest());
        }
        h.update(&buf[..n]);
    }
}

/// Plain recursive copy without progress (used by undo across volumes).
pub(crate) fn copy_tree_simple(from: &Path, to: &Path) -> Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)?.flatten() {
            copy_tree_simple(&e.path(), &to.join(e.file_name()))?;
        }
    } else {
        std::fs::copy(from, to)?;
    }
    Ok(())
}

/// CopyFileExW: the same kernel path Explorer uses (keeps attributes, ADS,
/// sparse files), unbuffered for big files, with a progress callback that we
/// use for pause and cancel.
fn copy_file(src: &Path, dst: &Path, len: u64, mut on: impl FnMut(u64) -> bool) -> Result<()> {
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::{HANDLE, ERROR_REQUEST_ABORTED};
    use windows::Win32::Storage::FileSystem::*;

    type Cb<'a> = &'a mut dyn FnMut(u64) -> bool;
    unsafe extern "system" fn progress(
        _total: i64,
        transferred: i64,
        _ss: i64,
        _sbt: i64,
        _stream: u32,
        _reason: LPPROGRESS_ROUTINE_CALLBACK_REASON,
        _h1: HANDLE,
        _h2: HANDLE,
        data: *const core::ffi::c_void,
    ) -> COPYPROGRESSROUTINE_PROGRESS {
        let cb = &mut *(data as *mut Cb);
        if cb(transferred as u64) {
            PROGRESS_CONTINUE
        } else {
            PROGRESS_CANCEL
        }
    }

    let mut cb: Cb = &mut on;
    let flags = if len > 256 << 20 { COPY_FILE_NO_BUFFERING } else { COPYFILE_FLAGS(0) };
    let (s, d) = (HSTRING::from(src.as_os_str()), HSTRING::from(dst.as_os_str()));
    // Replacing a read-only/hidden target would fail; clear its attributes first.
    if dst.exists() {
        unsafe { let _ = SetFileAttributesW(PCWSTR(d.as_ptr()), FILE_ATTRIBUTE_NORMAL); }
    }
    let res = unsafe {
        CopyFileExW(
            PCWSTR(s.as_ptr()),
            PCWSTR(d.as_ptr()),
            Some(progress),
            Some(&mut cb as *mut Cb as *const core::ffi::c_void),
            None,
            flags,
        )
    };
    match res {
        Ok(()) => Ok(()),
        Err(e) if e.code() == ERROR_REQUEST_ABORTED.to_hresult() => Err(Error::Cancelled),
        Err(e) => Err(Error::Other(e.message())),
    }
}

/// Delete lane: Recycle Bin (undoable) or permanent.
pub(crate) fn delete(id: u64, spec: &JobSpec, ctl: &Ctl, sink: &Sink, history: &History) {
    let mut p = queued(id, spec);
    p.state = JobState::Running;
    sink(Event::Progress(p.clone()));
    let res: Result<()> = (|| {
        if spec.kind == JobKind::Delete {
            trash::delete_all(&spec.sources).map_err(Error::other)?;
            history.push_trashed(spec.sources.clone());
            p.files_done = spec.sources.len() as u64;
            return Ok(());
        }
        let mut last = Instant::now();
        for s in &spec.sources {
            ctl.cancel.check()?;
            p.current = s.clone();
            if let Err(e) = remove_any(Path::new(s)) {
                p.errors.push(format!("{s}: {e}"));
            }
            p.files_done += 1;
            if last.elapsed() > TICK {
                last = Instant::now();
                sink(Event::Progress(p.clone()));
            }
        }
        Ok(())
    })();
    p.state = match res {
        Ok(()) if p.errors.is_empty() => JobState::Done,
        Ok(()) => JobState::Failed,
        Err(Error::Cancelled) => JobState::Cancelled,
        Err(e) => {
            p.errors.push(e.to_string());
            JobState::Failed
        }
    };
    p.current.clear();
    sink(Event::Progress(p));
}

#[cfg(test)]
mod tests {
    use crate::*;
    use std::sync::mpsc;

    fn tmp(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("cpops-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn wait_done(rx: &mpsc::Receiver<Event>, id: u64) -> JobProgress {
        loop {
            if let Event::Progress(p) = rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap() {
                if p.id == id && matches!(p.state, JobState::Done | JobState::Failed | JobState::Cancelled) {
                    return p;
                }
            }
        }
    }

    #[test]
    fn copy_tree_keep_both_and_undo() {
        let d = tmp("copy");
        let (src, dst) = (d.join("src"), d.join("dst"));
        std::fs::create_dir_all(src.join("inner")).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        std::fs::write(src.join("a.txt"), "aaaa").unwrap();
        std::fs::write(src.join("inner/b.bin"), vec![7u8; 300_000]).unwrap();
        let (tx, rx) = mpsc::channel();
        let tx = parking_lot::Mutex::new(tx);
        let eng = Engine::new(move |e| { let _ = tx.lock().send(e); });

        let spec = |policy| JobSpec {
            kind: JobKind::Copy,
            sources: vec![src.to_string_lossy().into()],
            dest: Some(dst.to_string_lossy().into()),
            policy,
            verify: true,
        };
        let p = wait_done(&rx, eng.submit(spec(ConflictPolicy::Ask)));
        assert_eq!(p.state, JobState::Done, "{:?}", p.errors);
        assert_eq!((p.files_total, p.bytes_total), (2, 300_004));
        assert_eq!(std::fs::read(dst.join("src/inner/b.bin")).unwrap().len(), 300_000);

        // second copy merges into dst/src: KeepBoth on the files
        let p = wait_done(&rx, eng.submit(spec(ConflictPolicy::KeepBoth)));
        assert_eq!(p.state, JobState::Done);
        assert!(dst.join("src/a (2).txt").exists());

        // Ask policy → conflict event → resolve Skip for all
        let id = eng.submit(spec(ConflictPolicy::Ask));
        loop {
            if let Event::Conflict(c) = rx.recv().unwrap() {
                assert_eq!(c.job_id, id);
                eng.resolve(id, Resolution::Skip, true);
                break;
            }
        }
        assert_eq!(wait_done(&rx, id).state, JobState::Done);

        // paste into the same folder → "src (2)"
        let p = wait_done(&rx, eng.submit(JobSpec { dest: Some(d.to_string_lossy().into()), ..spec(ConflictPolicy::Ask) }));
        assert_eq!(p.state, JobState::Done);
        assert!(d.join("src (2)/a.txt").exists());

        // copying a folder into itself is refused
        let p = wait_done(&rx, eng.submit(JobSpec { dest: Some(src.join("inner").to_string_lossy().into()), ..spec(ConflictPolicy::Ask) }));
        assert_eq!(p.state, JobState::Failed);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn move_same_volume_and_undo() {
        let d = tmp("move");
        std::fs::create_dir_all(d.join("from/x")).unwrap();
        std::fs::create_dir_all(d.join("to")).unwrap();
        std::fs::write(d.join("from/x/f.txt"), "f").unwrap();
        let (tx, rx) = mpsc::channel();
        let tx = parking_lot::Mutex::new(tx);
        let eng = Engine::new(move |e| { let _ = tx.lock().send(e); });
        let id = eng.submit(JobSpec {
            kind: JobKind::Move,
            sources: vec![d.join("from/x").to_string_lossy().into()],
            dest: Some(d.join("to").to_string_lossy().into()),
            policy: ConflictPolicy::Ask,
            verify: false,
        });
        assert_eq!(wait_done(&rx, id).state, JobState::Done);
        assert!(d.join("to/x/f.txt").exists() && !d.join("from/x").exists());
        // the History event follows the final progress
        std::thread::sleep(std::time::Duration::from_millis(50));
        eng.undo().unwrap();
        assert!(d.join("from/x/f.txt").exists() && !d.join("to/x").exists());
        std::fs::remove_dir_all(d).unwrap();
    }
}
