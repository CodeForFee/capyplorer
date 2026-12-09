use cp_core::{Error, Result};
use parking_lot::Mutex;
use serde::Serialize;
use std::path::Path;

/// One reversible action. `Trash` and `Restore` are each other's inverse,
/// as is `Move` with its pairs swapped.
#[derive(Debug, Clone)]
enum Action {
    Move(Vec<(String, String)>),
    Trash(Vec<String>),
    Restore(Vec<String>),
}

impl Action {
    fn inverse(&self) -> Action {
        match self {
            Action::Move(p) => Action::Move(p.iter().rev().map(|(a, b)| (b.clone(), a.clone())).collect()),
            Action::Trash(p) => Action::Restore(p.clone()),
            Action::Restore(p) => Action::Trash(p.clone()),
        }
    }

    fn run(&self) -> Result<()> {
        match self {
            Action::Move(pairs) => {
                let froms: std::collections::HashSet<String> =
                    pairs.iter().map(|(f, _)| f.to_lowercase()).collect();
                for (_, to) in pairs {
                    if Path::new(to).exists() && !froms.contains(&to.to_lowercase()) {
                        return Err(Error::Invalid(format!("{to} already exists")));
                    }
                }
                // Two phases through temp names in place, so swaps (a->b, b->a) undo cleanly.
                let tag = std::process::id();
                let mut staged = Vec::with_capacity(pairs.len());
                for (i, (from, to)) in pairs.iter().enumerate() {
                    let tmp = Path::new(from).with_file_name(format!(".cp-undo-{tag}-{i}"));
                    std::fs::rename(from, &tmp)?;
                    staged.push((tmp, to));
                }
                for (tmp, to) in staged {
                    move_path(&tmp.to_string_lossy(), to)?;
                }
                Ok(())
            }
            Action::Trash(paths) => trash::delete_all(paths).map_err(Error::other),
            Action::Restore(paths) => restore(paths),
        }
    }
}

/// Rename, falling back to copy+delete across volumes.
pub(crate) fn move_path(from: &str, to: &str) -> Result<()> {
    if let Some(parent) = Path::new(to).parent() {
        std::fs::create_dir_all(parent)?;
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    crate::transfer::copy_tree_simple(Path::new(from), Path::new(to))?;
    if Path::new(from).is_dir() {
        std::fs::remove_dir_all(from)?;
    } else {
        std::fs::remove_file(from)?;
    }
    Ok(())
}

/// Bring items back from the Recycle Bin to their original location,
/// picking the most recent deletion when the same path was deleted twice.
fn restore(paths: &[String]) -> Result<()> {
    let items = trash::os_limited::list().map_err(Error::other)?;
    let mut picked = vec![];
    for p in paths {
        let best = items
            .iter()
            .filter(|i| i.original_parent.join(&i.name).to_string_lossy().eq_ignore_ascii_case(p))
            .max_by_key(|i| i.time_deleted);
        match best {
            Some(i) => picked.push(i.clone()),
            None => return Err(Error::NotFound(format!("{p} is no longer in the Recycle Bin"))),
        }
    }
    trash::os_limited::restore_all(picked).map_err(Error::other)
}

#[derive(Debug, Clone, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryState {
    pub can_undo: bool,
    pub can_redo: bool,
    pub undo_label: Option<String>,
    pub redo_label: Option<String>,
}

/// Undo/redo stacks. Each entry stores the action that reverses it.
#[derive(Default)]
pub struct History {
    inner: Mutex<(Vec<(Action, String)>, Vec<(Action, String)>)>,
}

const LIMIT: usize = 200;

impl History {
    fn push(&self, undo: Action, label: String) {
        let mut g = self.inner.lock();
        g.0.push((undo, label));
        if g.0.len() > LIMIT {
            g.0.remove(0);
        }
        g.1.clear();
    }

    pub fn push_move(&self, pairs: Vec<(String, String)>) {
        if pairs.is_empty() {
            return;
        }
        let label = if pairs.len() == 1 { "rename/move".into() } else { format!("move {} items", pairs.len()) };
        self.push(Action::Move(pairs).inverse(), label);
    }
    /// Items that a copy or "new" created: undo sends them to the Recycle Bin.
    pub fn push_created(&self, paths: Vec<String>) {
        if !paths.is_empty() {
            let label = format!("create {} item(s)", paths.len());
            self.push(Action::Trash(paths), label);
        }
    }
    pub fn push_trashed(&self, paths: Vec<String>) {
        if !paths.is_empty() {
            let label = format!("delete {} item(s)", paths.len());
            self.push(Action::Restore(paths), label);
        }
    }

    pub fn undo(&self) -> Result<HistoryState> {
        let Some((a, label)) = self.inner.lock().0.pop() else { return Ok(self.state()) };
        if let Err(e) = a.run() {
            self.inner.lock().0.push((a, label)); // keep it so the user can retry
            return Err(e);
        }
        self.inner.lock().1.push((a.inverse(), label));
        Ok(self.state())
    }

    pub fn redo(&self) -> Result<HistoryState> {
        let Some((a, label)) = self.inner.lock().1.pop() else { return Ok(self.state()) };
        if let Err(e) = a.run() {
            self.inner.lock().1.push((a, label));
            return Err(e);
        }
        self.inner.lock().0.push((a.inverse(), label));
        Ok(self.state())
    }

    pub fn state(&self) -> HistoryState {
        let g = self.inner.lock();
        HistoryState {
            can_undo: !g.0.is_empty(),
            can_redo: !g.1.is_empty(),
            undo_label: g.0.last().map(|x| x.1.clone()),
            redo_label: g.1.last().map(|x| x.1.clone()),
        }
    }
}
