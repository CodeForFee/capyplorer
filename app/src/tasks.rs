//! Background tasks (convert, duplicates, disk usage...) with progress events.
//! The UI gets `task` events: running → (progress)* → done | failed | cancelled.

use crate::state::App;
use cp_core::{Cancel, Error, Progress};
use serde::Serialize;
use std::time::{Duration, Instant};
use tauri::Emitter;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct TaskEvent<'a> {
    id: u64,
    kind: &'a str,
    state: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    progress: Option<Progress>,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

/// Progress sink handed to task bodies; emits at most ~10 events a second.
pub struct Reporter {
    app: tauri::AppHandle,
    id: u64,
    kind: String,
    last: parking_lot::Mutex<Instant>,
}

impl Reporter {
    pub fn report(&self, p: Progress) {
        let mut last = self.last.lock();
        if last.elapsed() < Duration::from_millis(100) && p.done < p.total {
            return;
        }
        *last = Instant::now();
        let _ = self.app.emit("task", TaskEvent { id: self.id, kind: &self.kind, state: "running", progress: Some(p), result: None, error: None });
    }
}

pub fn spawn<T, F>(app: &App, kind: &str, f: F) -> u64
where
    T: Serialize,
    F: FnOnce(&Cancel, &Reporter) -> Result<T, Error> + Send + 'static,
{
    let id = app.task_id();
    let cancel = Cancel::new();
    app.tasks.lock().insert(id, cancel.clone());
    let (a, kind) = (app.clone(), kind.to_string());
    let _ = a.handle.emit("task", TaskEvent { id, kind: &kind, state: "running", progress: None, result: None, error: None });
    std::thread::spawn(move || {
        let rep = Reporter { app: a.handle.clone(), id, kind: kind.clone(), last: parking_lot::Mutex::new(Instant::now() - Duration::from_secs(1)) };
        let res = f(&cancel, &rep);
        a.tasks.lock().remove(&id);
        let ev = match res {
            Ok(v) => TaskEvent { id, kind: &kind, state: "done", progress: None, result: serde_json::to_value(v).ok(), error: None },
            Err(Error::Cancelled) => TaskEvent { id, kind: &kind, state: "cancelled", progress: None, result: None, error: None },
            Err(e) => TaskEvent { id, kind: &kind, state: "failed", progress: None, result: None, error: Some(e.to_string()) },
        };
        let _ = a.handle.emit("task", ev);
    });
    id
}

pub fn cancel(app: &App, id: u64) {
    if let Some(c) = app.tasks.lock().get(&id) {
        c.cancel();
    }
}
