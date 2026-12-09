//! In-memory file-name index, the reason search is instant.
//!
//! Layout: one `Node` (12 bytes) per file + two name arenas (original and
//! lowercase, same offsets). 2M files ≈ 24 MB of nodes + names. Matching is a
//! parallel memmem scan over names, no per-file allocation.

mod build;
pub mod mft;
pub mod pipe;
mod query;
mod searcher;
mod snapshot;

pub use build::{from_records, walk_volume, Rec};
pub use query::{Query, SortKey};
pub use searcher::{Hit, IndexStatus, SearchResult, Searcher};

pub(crate) const NO_PARENT: u32 = u32::MAX;
pub(crate) const F_DIR: u8 = 1;
pub(crate) const F_DELETED: u8 = 2;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Node {
    pub off: u32,
    pub parent: u32,
    pub len: u16,
    pub flags: u8,
}

/// Index of one volume. Node 0 is the volume root ("C:").
#[derive(Default)]
pub struct Index {
    pub(crate) nodes: Vec<Node>,
    pub(crate) names: Vec<u8>,
    pub(crate) lower: Vec<u8>,
}

impl Index {
    pub(crate) fn push(&mut self, name: &str, parent: u32, dir: bool) -> u32 {
        let off = self.names.len() as u32;
        let len = name.len().min(u16::MAX as usize);
        self.names.extend_from_slice(&name.as_bytes()[..len]);
        let low = name.to_lowercase();
        // Same offsets for both arenas: fall back to ASCII folding when Unicode
        // lowercasing changes the byte length (rare: 'İ', 'ẞ').
        if low.len() == name.len() {
            self.lower.extend_from_slice(&low.as_bytes()[..len]);
        } else {
            self.lower.extend(name.as_bytes()[..len].iter().map(u8::to_ascii_lowercase));
        }
        self.nodes.push(Node { off, parent, len: len as u16, flags: if dir { F_DIR } else { 0 } });
        (self.nodes.len() - 1) as u32
    }

    #[inline]
    pub(crate) fn name(&self, i: u32) -> &str {
        let n = self.nodes[i as usize];
        // Safety-free: arenas only ever receive whole UTF-8 strings (truncation above is at 64KB, never hit by NTFS's 255-char names).
        std::str::from_utf8(&self.names[n.off as usize..n.off as usize + n.len as usize]).unwrap_or("?")
    }

    #[inline]
    pub(crate) fn lname(&self, i: u32) -> &[u8] {
        let n = self.nodes[i as usize];
        &self.lower[n.off as usize..n.off as usize + n.len as usize]
    }

    pub fn len(&self) -> usize {
        self.nodes.iter().filter(|n| n.flags & F_DELETED == 0).count()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.len() <= 1
    }

    /// Full path of node `i`, e.g. `C:\Users\me\a.txt`.
    pub(crate) fn path(&self, mut i: u32) -> String {
        let mut parts = Vec::with_capacity(12);
        while i != NO_PARENT {
            parts.push(self.name(i));
            i = self.nodes[i as usize].parent;
        }
        let mut s = String::with_capacity(parts.iter().map(|p| p.len() + 1).sum());
        for (k, p) in parts.iter().rev().enumerate() {
            if k > 0 {
                s.push('\\');
            }
            s.push_str(p);
        }
        if parts.len() == 1 {
            s.push('\\');
        }
        s
    }

    /// Find a node by full path (case-insensitive). O(nodes × depth) worst case;
    /// only used for scoping a search to a folder.
    pub(crate) fn find(&self, path: &str) -> Option<u32> {
        if self.nodes.is_empty() {
            return None;
        }
        let lower = path.trim_end_matches('\\').to_lowercase();
        let rest = std::str::from_utf8(lower.as_bytes().strip_prefix(self.lname(0))?).ok()?;
        if !(rest.is_empty() || rest.starts_with('\\')) {
            return None;
        }
        let mut cur = 0u32;
        for part in rest.split('\\').filter(|p| !p.is_empty()) {
            let want = part.to_lowercase();
            cur = (0..self.nodes.len() as u32).find(|&j| {
                let n = self.nodes[j as usize];
                n.parent == cur && n.flags & F_DELETED == 0 && self.lname(j) == want.as_bytes()
            })?;
        }
        Some(cur)
    }

    pub(crate) fn is_under(&self, mut i: u32, ancestor: u32) -> bool {
        while i != NO_PARENT {
            if i == ancestor {
                return true;
            }
            i = self.nodes[i as usize].parent;
        }
        false
    }
}

#[cfg(test)]
pub(crate) fn sample() -> Index {
    let mut ix = Index::default();
    let root = ix.push("C:", NO_PARENT, true);
    let users = ix.push("Users", root, true);
    let me = ix.push("Me", users, true);
    ix.push("Report Final.docx", me, false);
    ix.push("photo.JPG", me, false);
    ix.push("Ảnh Đẹp.png", me, false);
    let proj = ix.push("projects", me, true);
    ix.push("main.rs", proj, false);
    ix.push("report.md", proj, false);
    ix
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths() {
        let ix = sample();
        assert_eq!(ix.path(0), "C:\\");
        assert_eq!(ix.path(7), "C:\\Users\\Me\\projects\\main.rs");
        assert_eq!(ix.find("c:\\users\\me\\PROJECTS"), Some(6));
        assert_eq!(ix.find("C:\\"), Some(0));
        assert_eq!(ix.find("C:\\nope"), None);
        assert!(ix.is_under(7, 2));
        assert_eq!(ix.lname(5), "ảnh đẹp.png".as_bytes());
    }
}
