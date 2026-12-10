//! Power tools: checksums, duplicate finder, disk usage tree.

use cp_core::{Cancel, Error, Progress, Result};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Checksums {
    pub sha256: String,
    pub xxh3: String,
}

/// SHA-256 (for comparing with published hashes) and XXH3 (fast) in one read.
pub fn checksums(path: &str, cancel: &Cancel) -> Result<Checksums> {
    use sha2::{Digest, Sha256};
    let mut f = std::fs::File::open(path)?;
    let (mut s, mut x) = (Sha256::new(), xxhash_rust::xxh3::Xxh3::new());
    let mut buf = vec![0u8; 1 << 20];
    loop {
        cancel.check()?;
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        s.update(&buf[..n]);
        x.update(&buf[..n]);
    }
    Ok(Checksums { sha256: s.finalize().iter().map(|b| format!("{b:02x}")).collect(), xxh3: format!("{:016x}", x.digest()) })
}

fn xxh(path: &Path, limit: Option<u64>) -> Option<u64> {
    let f = std::fs::File::open(path).ok()?;
    let mut r: Box<dyn Read> = match limit {
        Some(l) => Box::new(f.take(l)),
        None => Box::new(f),
    };
    let mut h = xxhash_rust::xxh3::Xxh3::new();
    let mut buf = vec![0u8; 1 << 18];
    loop {
        let n = r.read(&mut buf).ok()?;
        if n == 0 {
            return Some(h.digest());
        }
        h.update(&buf[..n]);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DupGroup {
    pub size: u64,
    pub paths: Vec<String>,
}

/// Groups of identical files under `roots`. Three passes so almost nothing is
/// read in full: same size → same first 64 KB → same full hash.
pub fn duplicates(roots: &[String], min_size: u64, cancel: &Cancel, progress: &(dyn Fn(Progress) + Sync)) -> Result<Vec<DupGroup>> {
    let mut by_size: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    let mut seen = 0u64;
    for r in roots {
        for e in jwalk::WalkDir::new(r).skip_hidden(false).follow_links(false) {
            cancel.check()?;
            let Ok(e) = e else { continue };
            if !e.file_type.is_file() {
                continue;
            }
            let Ok(md) = e.metadata() else { continue };
            if md.len() >= min_size.max(1) {
                by_size.entry(md.len()).or_default().push(e.path());
            }
            seen += 1;
            if seen % 2000 == 0 {
                progress(Progress { done: seen, total: 0, message: "Scanning".into() });
            }
        }
    }
    let candidates: Vec<(u64, Vec<PathBuf>)> = by_size.into_iter().filter(|(_, v)| v.len() > 1).collect();
    let total = candidates.iter().map(|(_, v)| v.len() as u64).sum::<u64>();
    let done = std::sync::atomic::AtomicU64::new(0);

    let mut groups: Vec<DupGroup> = candidates
        .into_par_iter()
        .flat_map_iter(|(size, paths)| {
            if cancel.is_cancelled() {
                return vec![];
            }
            let n = done.fetch_add(paths.len() as u64, std::sync::atomic::Ordering::Relaxed);
            progress(Progress { done: n, total, message: "Comparing".into() });
            let mut out = vec![];
            for (_, same_head) in group_by(paths, |p| xxh(p, Some(64 * 1024))) {
                let full: Vec<(u64, Vec<PathBuf>)> = if size <= 64 * 1024 { vec![(0, same_head)] } else { group_by(same_head, |p| xxh(p, None)) };
                for (_, same) in full {
                    out.push(DupGroup { size, paths: same.iter().map(|p| p.to_string_lossy().into_owned()).collect() });
                }
            }
            out
        })
        .collect();
    cancel.check()?;
    // Most wasted space first.
    groups.sort_by_key(|g| std::cmp::Reverse(g.size * (g.paths.len() as u64 - 1)));
    Ok(groups)
}

fn group_by(paths: Vec<PathBuf>, key: impl Fn(&Path) -> Option<u64>) -> Vec<(u64, Vec<PathBuf>)> {
    let mut m: HashMap<u64, Vec<PathBuf>> = HashMap::new();
    for p in paths {
        if let Some(k) = key(&p) {
            m.entry(k).or_default().push(p);
        }
    }
    m.into_iter().filter(|(_, v)| v.len() > 1).collect()
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageNode {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub files: u64,
    pub is_dir: bool,
    pub children: Vec<UsageNode>,
}

/// Size tree of `root`, `depth` levels deep, biggest first. Progress reports
/// items scanned in `done` and bytes seen so far in `total`. Small items at
/// each level are folded into one "other" node so the chart stays readable.
pub fn disk_usage(root: &str, depth: usize, cancel: &Cancel, progress: &dyn Fn(Progress)) -> Result<UsageNode> {
    let root_p = PathBuf::from(root);
    // Own size/file count per directory, and children per directory.
    let mut own: HashMap<PathBuf, (u64, u64)> = HashMap::new();
    let mut kids: HashMap<PathBuf, Vec<(PathBuf, bool, u64)>> = HashMap::new();
    let mut n = 0u64;
    let mut bytes = 0u64;
    for e in jwalk::WalkDir::new(&root_p).skip_hidden(false).follow_links(false) {
        cancel.check()?;
        let Ok(e) = e else { continue };
        if e.depth == 0 {
            continue;
        }
        let parent = e.parent_path.to_path_buf();
        let is_dir = e.file_type.is_dir();
        let size = if is_dir { 0 } else { e.metadata().map(|m| m.len()).unwrap_or(0) };
        if !is_dir {
            let o = own.entry(parent.clone()).or_default();
            o.0 += size;
            o.1 += 1;
        }
        kids.entry(parent).or_default().push((e.path(), is_dir, size));
        n += 1;
        bytes += size;
        if n % 2000 == 0 {
            // The total is unknown while scanning: `total` carries the bytes seen so far.
            progress(Progress { done: n, total: bytes, message: e.parent_path.to_string_lossy().into_owned() });
        }
    }

    // Post-order totals.
    fn total(p: &Path, own: &HashMap<PathBuf, (u64, u64)>, kids: &HashMap<PathBuf, Vec<(PathBuf, bool, u64)>>, memo: &mut HashMap<PathBuf, (u64, u64)>) -> (u64, u64) {
        if let Some(t) = memo.get(p) {
            return *t;
        }
        let mut t = own.get(p).copied().unwrap_or_default();
        if let Some(ch) = kids.get(p) {
            for (c, is_dir, _) in ch {
                if *is_dir {
                    let s = total(c, own, kids, memo);
                    t.0 += s.0;
                    t.1 += s.1;
                }
            }
        }
        memo.insert(p.to_path_buf(), t);
        t
    }
    let mut memo = HashMap::new();

    fn build(p: &Path, is_dir: bool, size: u64, depth: usize, own: &HashMap<PathBuf, (u64, u64)>, kids: &HashMap<PathBuf, Vec<(PathBuf, bool, u64)>>, memo: &mut HashMap<PathBuf, (u64, u64)>) -> UsageNode {
        let (size, files) = if is_dir { total(p, own, kids, memo) } else { (size, 1) };
        let mut node = UsageNode {
            name: p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string_lossy().into_owned()),
            path: p.to_string_lossy().into_owned(),
            size,
            files,
            is_dir,
            children: vec![],
        };
        if is_dir && depth > 0 {
            let mut ch: Vec<UsageNode> = kids.get(p).map(|v| v.iter().map(|(c, d, s)| build(c, *d, *s, depth - 1, own, kids, memo)).collect()).unwrap_or_default();
            ch.sort_by_key(|c| std::cmp::Reverse(c.size));
            const KEEP: usize = 40;
            if ch.len() > KEEP {
                let rest = ch.split_off(KEEP);
                if rest.iter().any(|c| c.size > 0) {
                    ch.push(UsageNode {
                        name: format!("{} other items", rest.len()),
                        path: String::new(),
                        size: rest.iter().map(|c| c.size).sum(),
                        files: rest.iter().map(|c| c.files).sum(),
                        is_dir: false,
                        children: vec![],
                    });
                }
            }
            node.children = ch;
        }
        node
    }
    if !root_p.is_dir() {
        return Err(Error::NotFound(root.into()));
    }
    Ok(build(&root_p, true, 0, depth, &own, &kids, &mut memo))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dupes_usage_hash() {
        let d = std::env::temp_dir().join(format!("cpfs-tools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("x/y")).unwrap();
        let big: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let mut big2 = big.clone();
        *big2.last_mut().unwrap() ^= 1; // same size, same head, different tail
        std::fs::write(d.join("a.bin"), &big).unwrap();
        std::fs::write(d.join("x/b.bin"), &big).unwrap();
        std::fs::write(d.join("x/y/c.bin"), &big2).unwrap();
        std::fs::write(d.join("s1.txt"), "same").unwrap();
        std::fs::write(d.join("x/s2.txt"), "same").unwrap();

        let g = duplicates(&[d.to_string_lossy().into_owned()], 1, &Cancel::new(), &|_| {}).unwrap();
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].size, 200_000, "biggest waste first");
        assert_eq!(g[0].paths.len(), 2, "c.bin differs only at the end");

        let u = disk_usage(d.to_str().unwrap(), 2, &Cancel::new(), &|_| {}).unwrap();
        assert_eq!(u.size, 600_008);
        assert_eq!(u.files, 5);
        assert_eq!(u.children[0].name, "x");
        assert_eq!(u.children[0].size, 400_004);

        let c = checksums(d.join("s1.txt").to_str().unwrap(), &Cancel::new()).unwrap();
        // sha256("same")
        assert_eq!(c.sha256, "0967115f2813a3541eaef77de9d9d5773f1c0c04314b0bbfe4ff3b3b1c55b5d5");
        std::fs::remove_dir_all(d).unwrap();
    }
}
