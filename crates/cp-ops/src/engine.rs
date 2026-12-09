use crate::history::History;
use crate::transfer;
use cp_core::Cancel;
use crossbeam_channel::{bounded, unbounded, Receiver, Sender};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum JobKind {
    Copy,
    Move,
    /// To the Recycle Bin (undoable).
    Delete,
    DeletePermanent,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
#[serde(rename_all = "camelCase")]
pub enum ConflictPolicy {
    #[default]
    Ask,
    Skip,
    Replace,
    KeepBoth,
    /// Replace only when the source is newer.
    ReplaceOlder,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobSpec {
    pub kind: JobKind,
    pub sources: Vec<String>,
    #[serde(default)]
    pub dest: Option<String>,
    #[serde(default)]
    pub policy: ConflictPolicy,
    /// Hash-compare every copied file.
    #[serde(default)]
    pub verify: bool,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Resolution {
    Skip,
    Replace,
    KeepBoth,
    Cancel,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum JobState {
    Queued,
    Running,
    Paused,
    Conflict,
    Done,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JobProgress {
    pub id: u64,
    pub kind: JobKind,
    pub state: JobState,
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub files_done: u64,
    pub files_total: u64,
    pub current: String,
    /// Bytes per second, smoothed.
    pub speed: u64,
    pub dest: Option<String>,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    pub job_id: u64,
    pub src: String,
    pub dst: String,
    pub src_size: u64,
    pub dst_size: u64,
    pub src_modified: i64,
    pub dst_modified: i64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "type", content = "data", rename_all = "camelCase")]
pub enum Event {
    Progress(JobProgress),
    Conflict(Conflict),
    History(crate::HistoryState),
}

pub(crate) struct Ctl {
    pub cancel: Cancel,
    pub paused: AtomicBool,
    pub resolve_tx: Sender<(Resolution, bool)>,
    pub resolve_rx: Receiver<(Resolution, bool)>,
}

pub(crate) type Sink = Arc<dyn Fn(Event) + Send + Sync>;

/// The file-op service. Cheap to share behind an `Arc`.
pub struct Engine {
    history: Arc<History>,
    jobs: Arc<Mutex<HashMap<u64, Arc<Ctl>>>>,
    queue: Sender<(u64, JobSpec, Arc<Ctl>)>,
    sink: Sink,
    next: AtomicU64,
}

impl Engine {
    pub fn new(sink: impl Fn(Event) + Send + Sync + 'static) -> Self {
        let sink: Sink = Arc::new(sink);
        let history = Arc::new(History::default());
        let jobs: Arc<Mutex<HashMap<u64, Arc<Ctl>>>> = Default::default();
        let (queue, rx) = unbounded::<(u64, JobSpec, Arc<Ctl>)>();
        {
            let (sink, history, jobs) = (sink.clone(), history.clone(), jobs.clone());
            // ponytail: one transfer lane; add per-volume lanes if parallel copies between different disks matter.
            std::thread::Builder::new()
                .name("cp-transfer".into())
                .spawn(move || {
                    for (id, spec, ctl) in rx {
                        transfer::run(id, &spec, &ctl, &sink, &history);
                        jobs.lock().remove(&id);
                        sink(Event::History(history.state()));
                    }
                })
                .expect("spawn transfer lane");
        }
        Self { history, jobs, queue, sink, next: AtomicU64::new(1) }
    }

    pub fn history(&self) -> &History {
        &self.history
    }

    pub fn submit(&self, spec: JobSpec) -> u64 {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (resolve_tx, resolve_rx) = bounded(1);
        let ctl = Arc::new(Ctl { cancel: Cancel::new(), paused: AtomicBool::new(false), resolve_tx, resolve_rx });
        self.jobs.lock().insert(id, ctl.clone());
        match spec.kind {
            JobKind::Copy | JobKind::Move => {
                (self.sink)(Event::Progress(transfer::queued(id, &spec)));
                let _ = self.queue.send((id, spec, ctl));
            }
            JobKind::Delete | JobKind::DeletePermanent => {
                let (sink, history, jobs) = (self.sink.clone(), self.history.clone(), self.jobs.clone());
                std::thread::spawn(move || {
                    transfer::delete(id, &spec, &ctl, &sink, &history);
                    jobs.lock().remove(&id);
                    sink(Event::History(history.state()));
                });
            }
        }
        id
    }

    pub fn pause(&self, id: u64, paused: bool) {
        if let Some(c) = self.jobs.lock().get(&id) {
            c.paused.store(paused, Ordering::Relaxed);
        }
    }

    pub fn cancel(&self, id: u64) {
        if let Some(c) = self.jobs.lock().get(&id) {
            c.cancel.cancel();
            c.paused.store(false, Ordering::Relaxed);
            let _ = c.resolve_tx.try_send((Resolution::Cancel, false));
        }
    }

    pub fn resolve(&self, id: u64, r: Resolution, apply_all: bool) {
        if let Some(c) = self.jobs.lock().get(&id) {
            let _ = c.resolve_tx.try_send((r, apply_all));
        }
    }

    pub fn undo(&self) -> cp_core::Result<crate::HistoryState> {
        let s = self.history.undo()?;
        (self.sink)(Event::History(s.clone()));
        Ok(s)
    }

    pub fn redo(&self) -> cp_core::Result<crate::HistoryState> {
        let s = self.history.redo()?;
        (self.sink)(Event::History(s.clone()));
        Ok(s)
    }
}
