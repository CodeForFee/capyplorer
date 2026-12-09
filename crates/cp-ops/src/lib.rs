//! File operations. Transfers (copy/move) run one at a time on a queue lane so
//! disks are not thrashed; deletes run on their own lane so they never wait
//! behind a 20 GB copy. Every reversible operation lands in [`History`].

mod engine;
mod history;
mod paths;
mod rename;
mod transfer;

pub use engine::{Conflict, ConflictPolicy, Engine, Event, JobKind, JobProgress, JobSpec, JobState, Resolution};
pub use history::{History, HistoryState};
pub use paths::{same_volume, validate_name};
pub use rename::{preview as rename_preview, CaseMode, RenameRule};

use cp_core::{Error, Result};
use std::path::Path;

/// Rename one item in place. Returns the new full path.
pub fn rename(history: &History, path: &str, new_name: &str) -> Result<String> {
    validate_name(new_name)?;
    let p = Path::new(path);
    let to = p.with_file_name(new_name);
    // Case-only rename ("a.txt" → "A.txt") is allowed even though the target "exists".
    let case_only = p.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case(new_name)) == Some(true);
    if to.exists() && !case_only {
        return Err(Error::Invalid(format!("\"{new_name}\" already exists")));
    }
    std::fs::rename(p, &to)?;
    let to = to.to_string_lossy().into_owned();
    history.push_move(vec![(path.to_string(), to.clone())]);
    Ok(to)
}

/// Apply a previewed batch rename atomically-ish: two-phase through temp names
/// so swaps (a→b, b→a) work. One undo step for the whole batch.
pub fn batch_rename(history: &History, dir: &str, pairs: &[(String, String)]) -> Result<()> {
    let d = Path::new(dir);
    let mut seen = std::collections::HashSet::new();
    for (_, to) in pairs {
        validate_name(to)?;
        if !seen.insert(to.to_lowercase()) {
            return Err(Error::Invalid(format!("two items would be named \"{to}\"")));
        }
    }
    let changing: std::collections::HashSet<String> = pairs.iter().map(|(f, _)| f.to_lowercase()).collect();
    for (_, to) in pairs {
        if d.join(to).exists() && !changing.contains(&to.to_lowercase()) {
            return Err(Error::Invalid(format!("\"{to}\" already exists")));
        }
    }
    let tag = std::process::id();
    let mut staged = vec![];
    for (i, (from, _)) in pairs.iter().enumerate() {
        let tmp = d.join(format!(".cp-rename-{tag}-{i}"));
        if let Err(e) = std::fs::rename(d.join(from), &tmp) {
            // roll back what we staged
            for (j, _) in &staged {
                let (f, _): &(String, String) = &pairs[*j];
                let _ = std::fs::rename(d.join(format!(".cp-rename-{tag}-{j}")), d.join(f));
            }
            return Err(e.into());
        }
        staged.push((i, ()));
    }
    let mut done = vec![];
    for (i, (from, to)) in pairs.iter().enumerate() {
        std::fs::rename(d.join(format!(".cp-rename-{tag}-{i}")), d.join(to))?;
        done.push((d.join(from).to_string_lossy().into_owned(), d.join(to).to_string_lossy().into_owned()));
    }
    history.push_move(done);
    Ok(())
}

/// New empty folder (or file) with a unique name; returns its path.
pub fn create_new(history: &History, dir: &str, name: &str, folder: bool) -> Result<String> {
    validate_name(name)?;
    let d = Path::new(dir);
    let name = cp_core::unique_name(name, |n| d.join(n).exists());
    let p = d.join(&name);
    if folder {
        std::fs::create_dir(&p)?;
    } else {
        std::fs::OpenOptions::new().write(true).create_new(true).open(&p)?;
    }
    let p = p.to_string_lossy().into_owned();
    history.push_created(vec![p.clone()]);
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("cpops-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn rename_and_undo() {
        let d = tmp("ren");
        std::fs::write(d.join("a.txt"), "x").unwrap();
        let h = History::default();
        rename(&h, d.join("a.txt").to_str().unwrap(), "b.txt").unwrap();
        assert!(d.join("b.txt").exists());
        assert!(rename(&h, d.join("b.txt").to_str().unwrap(), "bad:name").is_err());
        h.undo().unwrap();
        assert!(d.join("a.txt").exists() && !d.join("b.txt").exists());
        h.redo().unwrap();
        assert!(d.join("b.txt").exists());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn batch_swap() {
        let d = tmp("swap");
        std::fs::write(d.join("a"), "A").unwrap();
        std::fs::write(d.join("b"), "B").unwrap();
        let h = History::default();
        let pairs = vec![("a".into(), "b".into()), ("b".into(), "a".into())];
        batch_rename(&h, d.to_str().unwrap(), &pairs).unwrap();
        assert_eq!(std::fs::read_to_string(d.join("a")).unwrap(), "B");
        h.undo().unwrap();
        assert_eq!(std::fs::read_to_string(d.join("a")).unwrap(), "A");
        let dup = vec![("a".into(), "c".into()), ("b".into(), "C".into())];
        assert!(batch_rename(&h, d.to_str().unwrap(), &dup).is_err());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn new_folder_unique() {
        let d = tmp("new");
        let h = History::default();
        let a = create_new(&h, d.to_str().unwrap(), "New folder", true).unwrap();
        let b = create_new(&h, d.to_str().unwrap(), "New folder", true).unwrap();
        assert!(a.ends_with("New folder") && b.ends_with("New folder (2)"));
        std::fs::remove_dir_all(d).unwrap();
    }
}
