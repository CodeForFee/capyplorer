//! zip / 7z / tar(.gz|.zst) listing, extraction and creation. Extraction never
//! writes outside the destination folder (zip-slip safe).

use cp_core::{Cancel, Error, Progress, Result};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveEntry {
    pub name: String,
    pub size: u64,
    pub is_dir: bool,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ArchiveFormat {
    Zip,
    #[serde(rename = "7z")]
    SevenZ,
    #[serde(rename = "tar.zst")]
    TarZst,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Zip,
    SevenZ,
    Tar,
    TarGz,
    TarZst,
}

fn kind(path: &str) -> Result<Kind> {
    let l = path.to_lowercase();
    Ok(if l.ends_with(".zip") || l.ends_with(".cbz") {
        Kind::Zip
    } else if l.ends_with(".7z") {
        Kind::SevenZ
    } else if l.ends_with(".tar.gz") || l.ends_with(".tgz") {
        Kind::TarGz
    } else if l.ends_with(".tar.zst") || l.ends_with(".tzst") {
        Kind::TarZst
    } else if l.ends_with(".tar") {
        Kind::Tar
    } else if l.ends_with(".rar") {
        return Err(Error::Invalid("RAR is a closed format; open it with 7-Zip or WinRAR".into()));
    } else {
        return Err(Error::Invalid("not a supported archive".into()));
    })
}

pub fn is_archive(path: &str) -> bool {
    kind(path).is_ok()
}

fn tar_reader(path: &str, k: Kind) -> Result<tar::Archive<Box<dyn Read>>> {
    let f = BufReader::new(File::open(path)?);
    let r: Box<dyn Read> = match k {
        Kind::TarGz => Box::new(flate2::read::GzDecoder::new(f)),
        Kind::TarZst => Box::new(zstd::Decoder::with_buffer(f)?),
        _ => Box::new(f),
    };
    Ok(tar::Archive::new(r))
}

fn sz(e: sevenz_rust2::Error) -> Error {
    Error::Other(format!("7z: {e}"))
}

pub fn list(path: &str) -> Result<Vec<ArchiveEntry>> {
    let mut out = vec![];
    match kind(path)? {
        Kind::Zip => {
            let mut z = zip::ZipArchive::new(BufReader::new(File::open(path)?)).map_err(Error::other)?;
            for i in 0..z.len() {
                let f = z.by_index_raw(i).map_err(Error::other)?;
                out.push(ArchiveEntry { name: f.name().trim_end_matches('/').to_string(), size: f.size(), is_dir: f.is_dir() });
            }
        }
        Kind::SevenZ => {
            let a = sevenz_rust2::Archive::open(path).map_err(sz)?;
            for f in &a.files {
                out.push(ArchiveEntry { name: f.name.clone(), size: f.size, is_dir: f.is_directory });
            }
        }
        k => {
            let mut t = tar_reader(path, k)?;
            for e in t.entries()? {
                let e = e?;
                let name = e.path()?.to_string_lossy().trim_end_matches('/').to_string();
                out.push(ArchiveEntry { name, size: e.size(), is_dir: e.header().entry_type().is_dir() });
            }
        }
    }
    Ok(out)
}

/// Resolve an entry name inside `dest`, refusing absolute paths and `..`.
fn safe_join(dest: &Path, name: &str) -> Option<PathBuf> {
    let p = Path::new(name);
    let mut out = dest.to_path_buf();
    for c in p.components() {
        match c {
            Component::Normal(x) => out.push(x),
            Component::CurDir => {}
            _ => return None,
        }
    }
    (out != dest).then_some(out)
}

/// Extract into a new folder named after the archive, next to it (or in `dest_dir`).
/// Returns that folder.
pub fn extract(path: &str, dest_dir: Option<&str>, cancel: &Cancel, progress: &mut dyn FnMut(Progress)) -> Result<String> {
    let src = Path::new(path);
    let parent = dest_dir.map(PathBuf::from).unwrap_or_else(|| src.parent().unwrap_or(Path::new(".")).to_path_buf());
    let mut stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "archive".into());
    if let Some(s) = stem.strip_suffix(".tar") {
        stem = s.to_string();
    }
    let dest = parent.join(cp_core::unique_name(&stem, |n| parent.join(n).exists()));
    std::fs::create_dir_all(&dest)?;
    let entries = list(path)?;
    let total: u64 = entries.iter().map(|e| e.size).sum();
    let mut done = 0u64;
    let res = (|| -> Result<()> {
        match kind(path)? {
            Kind::Zip => {
                let mut z = zip::ZipArchive::new(BufReader::new(File::open(path)?)).map_err(Error::other)?;
                for i in 0..z.len() {
                    cancel.check()?;
                    let mut f = z.by_index(i).map_err(Error::other)?;
                    let Some(rel) = f.enclosed_name() else { continue };
                    let target = dest.join(rel);
                    if f.is_dir() {
                        std::fs::create_dir_all(&target)?;
                        continue;
                    }
                    if let Some(p) = target.parent() {
                        std::fs::create_dir_all(p)?;
                    }
                    progress(Progress { done, total, message: f.name().to_string() });
                    io::copy(&mut f, &mut BufWriter::new(File::create(&target)?))?;
                    done += f.size();
                }
            }
            Kind::SevenZ => {
                let d2 = dest.clone();
                sevenz_rust2::decompress_file_with_extract_fn(path, &dest, |entry, reader, _| {
                    if cancel.is_cancelled() {
                        return Ok(false);
                    }
                    let Some(target) = safe_join(&d2, &entry.name) else { return Ok(true) };
                    progress(Progress { done, total, message: entry.name.clone() });
                    done += entry.size;
                    sevenz_rust2::default_entry_extract_fn(entry, reader, &target)
                })
                .map_err(sz)?;
                cancel.check()?;
            }
            k => {
                let mut t = tar_reader(path, k)?;
                for e in t.entries()? {
                    cancel.check()?;
                    let mut e = e?;
                    let name = e.path()?.to_string_lossy().into_owned();
                    progress(Progress { done, total, message: name });
                    done += e.size();
                    e.unpack_in(&dest)?; // refuses paths escaping dest
                }
            }
        }
        Ok(())
    })();
    if let Err(err) = res {
        let _ = std::fs::remove_dir_all(&dest); // no half-extracted folder
        return Err(err);
    }
    progress(Progress { done: total, total, message: String::new() });
    Ok(dest.to_string_lossy().into_owned())
}

/// Pack `paths` (files and folders, kept by name at the archive root) into `out`.
pub fn compress(paths: &[String], out: &str, format: ArchiveFormat, cancel: &Cancel, progress: &mut dyn FnMut(Progress)) -> Result<String> {
    // (absolute path, name inside the archive)
    let mut files: Vec<(PathBuf, String)> = vec![];
    for p in paths {
        let root = Path::new(p);
        let base = root.parent().unwrap_or(Path::new(""));
        for e in jwalk::WalkDir::new(root).skip_hidden(false).sort(true) {
            let e = e.map_err(Error::other)?;
            let full = e.path();
            let rel = full.strip_prefix(base).unwrap_or(&full).to_string_lossy().replace('\\', "/");
            files.push((full, rel));
        }
    }
    let total: u64 = files.iter().filter_map(|(p, _)| p.metadata().ok().filter(|m| m.is_file()).map(|m| m.len())).sum();
    let tmp = format!("{out}.part");
    let res = (|| -> Result<()> {
        let mut done = 0u64;
        match format {
            ArchiveFormat::Zip => {
                let mut z = zip::ZipWriter::new(BufWriter::new(File::create(&tmp)?));
                let opts = zip::write::SimpleFileOptions::default()
                    .compression_method(zip::CompressionMethod::Deflated)
                    .large_file(total > u32::MAX as u64);
                for (full, rel) in &files {
                    cancel.check()?;
                    if full.is_dir() {
                        z.add_directory(rel.as_str(), opts).map_err(Error::other)?;
                    } else {
                        progress(Progress { done, total, message: rel.clone() });
                        z.start_file(rel.as_str(), opts).map_err(Error::other)?;
                        done += io::copy(&mut File::open(full)?, &mut z)?;
                    }
                }
                z.finish().map_err(Error::other)?.flush()?;
            }
            ArchiveFormat::TarZst => {
                let enc = zstd::Encoder::new(BufWriter::new(File::create(&tmp)?), 6)?.auto_finish();
                let mut t = tar::Builder::new(enc);
                for (full, rel) in &files {
                    cancel.check()?;
                    if full.is_dir() {
                        t.append_dir(rel, full)?;
                    } else {
                        progress(Progress { done, total, message: rel.clone() });
                        t.append_path_with_name(full, rel)?;
                        done += full.metadata().map(|m| m.len()).unwrap_or(0);
                    }
                }
                t.into_inner()?.flush()?;
            }
            ArchiveFormat::SevenZ => {
                let mut w = sevenz_rust2::ArchiveWriter::create(&tmp).map_err(sz)?;
                for (i, p) in paths.iter().enumerate() {
                    cancel.check()?;
                    progress(Progress { done: i as u64, total: paths.len() as u64, message: p.clone() });
                    w.push_source_path(p, |_| true).map_err(sz)?;
                }
                w.finish()?;
            }
        }
        Ok(())
    })();
    match res {
        Ok(()) => {
            std::fs::rename(&tmp, out)?;
            progress(Progress { done: total, total, message: String::new() });
            Ok(out.to_string())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_all_formats() {
        let d = std::env::temp_dir().join(format!("cpconv-arc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("data/sub")).unwrap();
        std::fs::write(d.join("data/a.txt"), "hello").unwrap();
        std::fs::write(d.join("data/sub/b.bin"), vec![3u8; 10_000]).unwrap();
        let src = vec![d.join("data").to_string_lossy().into_owned()];
        for (fmt, ext) in [(ArchiveFormat::Zip, "zip"), (ArchiveFormat::TarZst, "tar.zst"), (ArchiveFormat::SevenZ, "7z")] {
            let out = d.join(format!("pack.{ext}")).to_string_lossy().into_owned();
            compress(&src, &out, fmt, &Cancel::new(), &mut |_| {}).unwrap();
            let names: Vec<String> = list(&out).unwrap().into_iter().map(|e| e.name).collect();
            assert!(names.iter().any(|n| n.ends_with("sub/b.bin")), "{ext}: {names:?}");
            let x = extract(&out, None, &Cancel::new(), &mut |_| {}).unwrap();
            let b = walk_find(Path::new(&x), "b.bin").expect(ext);
            assert_eq!(std::fs::read(b).unwrap().len(), 10_000, "{ext}");
        }
        assert!(list("x.rar").is_err());
        std::fs::remove_dir_all(d).unwrap();
    }

    fn walk_find(dir: &Path, name: &str) -> Option<PathBuf> {
        jwalk::WalkDir::new(dir).into_iter().flatten().find(|e| e.file_name.to_string_lossy() == name).map(|e| e.path())
    }

    #[test]
    fn zip_slip_rejected() {
        assert!(safe_join(Path::new("C:\\out"), "../evil.txt").is_none());
        assert!(safe_join(Path::new("C:\\out"), "C:\\evil.txt").is_none());
        assert_eq!(safe_join(Path::new("C:\\out"), "./a/b.txt"), Some(PathBuf::from("C:\\out\\a\\b.txt")));
    }
}
