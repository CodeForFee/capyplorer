//! On-disk snapshot so the index is ready the moment the app starts.

use crate::{Index, Node};
use std::io::{self, Read, Write};
use std::path::Path;

const MAGIC: &[u8; 4] = b"CPIX";
const VERSION: u32 = 1;

pub fn save(ix: &Index, path: &Path) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut w = io::BufWriter::with_capacity(1 << 20, std::fs::File::create(&tmp)?);
        w.write_all(MAGIC)?;
        w.write_all(&VERSION.to_le_bytes())?;
        w.write_all(&(ix.nodes.len() as u32).to_le_bytes())?;
        w.write_all(&(ix.names.len() as u32).to_le_bytes())?;
        for n in &ix.nodes {
            w.write_all(&n.off.to_le_bytes())?;
            w.write_all(&n.parent.to_le_bytes())?;
            w.write_all(&n.len.to_le_bytes())?;
            w.write_all(&[n.flags])?;
        }
        w.write_all(&ix.names)?;
        w.write_all(&ix.lower)?;
        w.flush()?;
    }
    std::fs::rename(tmp, path) // atomic replace: a crash never leaves a torn snapshot
}

pub fn load(path: &Path) -> io::Result<Index> {
    let mut buf = Vec::new();
    std::fs::File::open(path)?.read_to_end(&mut buf)?;
    let bad = || io::Error::new(io::ErrorKind::InvalidData, "corrupt index snapshot");
    let u32_at = |b: &[u8], i: usize| -> io::Result<u32> {
        Ok(u32::from_le_bytes(b.get(i..i + 4).ok_or_else(bad)?.try_into().unwrap()))
    };
    if buf.get(..4) != Some(MAGIC) || u32_at(&buf, 4)? != VERSION {
        return Err(bad());
    }
    let (n, names_len) = (u32_at(&buf, 8)? as usize, u32_at(&buf, 12)? as usize);
    let mut p = 16;
    let need = p + n * 11 + names_len * 2;
    if buf.len() != need {
        return Err(bad());
    }
    let mut nodes = Vec::with_capacity(n);
    for _ in 0..n {
        let off = u32_at(&buf, p)?;
        let parent = u32_at(&buf, p + 4)?;
        let len = u16::from_le_bytes([buf[p + 8], buf[p + 9]]);
        let flags = buf[p + 10];
        if off as usize + len as usize > names_len || (parent != crate::NO_PARENT && parent as usize >= n) {
            return Err(bad());
        }
        nodes.push(Node { off, parent, len, flags });
        p += 11;
    }
    let names = buf[p..p + names_len].to_vec();
    let lower = buf[p + names_len..].to_vec();
    if std::str::from_utf8(&names).is_err() {
        return Err(bad());
    }
    Ok(Index { nodes, names, lower })
}

#[cfg(test)]
mod tests {
    #[test]
    fn roundtrip() {
        let ix = crate::sample();
        let p = std::env::temp_dir().join(format!("cpix-snap-{}.bin", std::process::id()));
        super::save(&ix, &p).unwrap();
        let back = super::load(&p).unwrap();
        assert_eq!(back.nodes, ix.nodes);
        assert_eq!(back.path(7), ix.path(7));
        std::fs::write(&p, b"CPIX\x01\0\0\0garbage").unwrap();
        assert!(super::load(&p).is_err());
        std::fs::remove_file(p).unwrap();
    }
}
