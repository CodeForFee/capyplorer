use cp_core::{Cancel, Result};
use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DirSize {
    pub bytes: u64,
    pub files: u64,
    pub dirs: u64,
}

/// Recursive size of a folder, walked in parallel. Does not follow links.
pub fn dir_size(path: &str, cancel: &Cancel) -> Result<DirSize> {
    let mut s = DirSize::default();
    for e in jwalk::WalkDir::new(path).skip_hidden(false).follow_links(false) {
        cancel.check()?;
        let Ok(e) = e else { continue };
        if e.depth == 0 {
            continue;
        }
        if e.file_type.is_dir() {
            s.dirs += 1;
        } else if let Ok(md) = e.metadata() {
            s.files += 1;
            s.bytes += md.len();
        }
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    #[test]
    fn sums() {
        let d = std::env::temp_dir().join(format!("cpfs-size-{}", std::process::id()));
        std::fs::create_dir_all(d.join("a/b")).unwrap();
        std::fs::write(d.join("x"), [0u8; 10]).unwrap();
        std::fs::write(d.join("a/b/y"), [0u8; 5]).unwrap();
        let s = super::dir_size(d.to_str().unwrap(), &Default::default()).unwrap();
        assert_eq!((s.bytes, s.files, s.dirs), (15, 2, 2));
        std::fs::remove_dir_all(d).unwrap();
    }
}
