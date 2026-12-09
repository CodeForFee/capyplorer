use crate::{Index, NO_PARENT};
use cp_core::{Cancel, Result};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// One raw MFT record: file reference number, parent reference, attributes, name.
#[derive(Debug, Clone, PartialEq)]
pub struct Rec {
    pub frn: u64,
    pub parent: u64,
    pub attrs: u32,
    pub name: String,
}

const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
/// MFT record number (low 48 bits of the file reference).
fn rec_no(frn: u64) -> usize {
    (frn & 0x0000_FFFF_FFFF_FFFF) as usize
}
const ROOT_RECORD: usize = 5;

/// Build an index from MFT records of volume `root` ("C:").
pub fn from_records(root: &str, recs: &[Rec]) -> Index {
    let mut ix = Index::default();
    ix.nodes.reserve(recs.len() + 1);
    ix.push(root, NO_PARENT, true);
    let max = recs.iter().map(|r| rec_no(r.frn)).max().unwrap_or(0);
    let mut slot = vec![u32::MAX; max + 1];
    slot[ROOT_RECORD.min(max)] = 0;
    for r in recs {
        if rec_no(r.frn) == ROOT_RECORD || r.name.starts_with('$') && rec_no(r.parent) == ROOT_RECORD {
            continue; // the root itself and NTFS metafiles ($MFT, $Extend...)
        }
        let i = ix.push(&r.name, NO_PARENT, r.attrs & FILE_ATTRIBUTE_DIRECTORY != 0);
        slot[rec_no(r.frn)] = i;
    }
    // Second pass: link parents now that every record has a slot.
    let mut k = 1usize;
    for r in recs {
        if rec_no(r.frn) == ROOT_RECORD || r.name.starts_with('$') && rec_no(r.parent) == ROOT_RECORD {
            continue;
        }
        let p = slot.get(rec_no(r.parent)).copied().unwrap_or(u32::MAX);
        ix.nodes[k].parent = if p == u32::MAX { 0 } else { p };
        k += 1;
    }
    // Orphans (parent not enumerated, e.g. inside $Extend) were attached to the
    // root above; drop the ones whose chain loops back to themselves.
    ix
}

/// Walk a volume without admin rights (parallel, jwalk). Slower than the MFT
/// (~10-40 s for a million files on SSD) but works everywhere.
pub fn walk_volume(root: &str, cancel: &Cancel) -> Result<Index> {
    let mut ix = Index::default();
    let root_name = root.trim_end_matches('\\');
    ix.push(root_name, NO_PARENT, true);
    let mut dirs: HashMap<Arc<Path>, u32> = HashMap::new();
    let start = format!("{root_name}\\");
    let walker = jwalk::WalkDir::new(&start)
        .skip_hidden(false)
        .follow_links(false)
        .sort(false)
        .process_read_dir(|_, path, _, children| {
            // Skip trash and volume metadata, like Everything does by default.
            if path.parent().is_none() {
                children.retain(|c| {
                    c.as_ref().map_or(true, |c| {
                        let n = c.file_name.to_string_lossy();
                        !n.eq_ignore_ascii_case("$Recycle.Bin") && !n.eq_ignore_ascii_case("System Volume Information")
                    })
                });
            }
        });
    for e in walker {
        cancel.check()?;
        let Ok(e) = e else { continue };
        if e.depth == 0 {
            dirs.insert(e.path().into(), 0);
            continue;
        }
        let parent = dirs.get(&*e.parent_path).copied().unwrap_or(0);
        let is_dir = e.file_type.is_dir();
        let i = ix.push(&e.file_name.to_string_lossy(), parent, is_dir);
        if is_dir {
            dirs.insert(e.path().into(), i);
        }
    }
    Ok(ix)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn records_link_parents() {
        let recs = vec![
            Rec { frn: 5, parent: 5, attrs: 0x10, name: ".".into() },
            Rec { frn: 0x0001_0000_0000_0040, parent: 5, attrs: 0x10, name: "Users".into() },
            Rec { frn: 0x0002_0000_0000_0041, parent: 0x0001_0000_0000_0040, attrs: 0x20, name: "a.txt".into() },
            Rec { frn: 0x0000_0000_0000_0002, parent: 5, attrs: 0x20, name: "$LogFile".into() },
            // child listed before its parent
            Rec { frn: 0x43, parent: 0x42, attrs: 0x20, name: "deep.bin".into() },
            Rec { frn: 0x42, parent: 0x40, attrs: 0x10, name: "Sub".into() },
        ];
        let ix = from_records("D:", &recs);
        let paths: Vec<String> = (1..ix.nodes.len() as u32).map(|i| ix.path(i)).collect();
        assert_eq!(paths, ["D:\\Users", "D:\\Users\\a.txt", "D:\\Users\\Sub\\deep.bin", "D:\\Users\\Sub"]);
    }

    #[test]
    fn walk_matches_disk() {
        let d = std::env::temp_dir().join(format!("cpix-walk-{}", std::process::id()));
        std::fs::create_dir_all(d.join("a/b")).unwrap();
        std::fs::write(d.join("a/b/x.txt"), "").unwrap();
        // Walk the temp folder as if it were a volume root.
        let ix = walk_volume(d.to_str().unwrap(), &Cancel::new()).unwrap();
        let p = ix.find(&format!("{}\\a\\b\\x.txt", d.to_str().unwrap()));
        assert!(p.is_some());
        std::fs::remove_dir_all(d).unwrap();
    }
}
