use crate::wide;
use serde::Serialize;
use std::sync::mpsc;
use std::time::Duration;
use windows::core::PCWSTR;
use windows::Win32::Storage::FileSystem::*;

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum DriveType {
    Fixed,
    Removable,
    Network,
    Optical,
    Ram,
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Drive {
    /// "C:\\"
    pub path: String,
    pub label: String,
    pub fs: String,
    pub kind: DriveType,
    pub total: u64,
    pub free: u64,
}

/// All mounted drive letters. Each drive is probed on its own thread with a
/// timeout, so a dead network share costs 800ms at most instead of freezing.
pub fn drives() -> Vec<Drive> {
    let mask = unsafe { GetLogicalDrives() };
    let (tx, rx) = mpsc::channel();
    let mut n = 0;
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        n += 1;
        let path = format!("{}:\\", (b'A' + i as u8) as char);
        let tx = tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send((i, probe(path)));
        });
    }
    drop(tx);
    let deadline = std::time::Instant::now() + Duration::from_millis(800);
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        match rx.recv_timeout(left) {
            Ok(d) => out.push(d),
            Err(_) => break,
        }
    }
    out.sort_by_key(|(i, _)| *i);
    out.into_iter().map(|(_, d)| d).collect()
}

fn probe(path: String) -> Drive {
    let w = wide(&path);
    let kind = match unsafe { GetDriveTypeW(PCWSTR(w.as_ptr())) } {
        2 => DriveType::Removable,
        3 => DriveType::Fixed,
        4 => DriveType::Network,
        5 => DriveType::Optical,
        6 => DriveType::Ram,
        _ => DriveType::Unknown,
    };
    let mut label = [0u16; 261];
    let mut fs = [0u16; 261];
    let _ = unsafe {
        GetVolumeInformationW(
            PCWSTR(w.as_ptr()),
            Some(&mut label),
            None,
            None,
            None,
            Some(&mut fs),
        )
    };
    let (mut free, mut total) = (0u64, 0u64);
    let _ = unsafe { GetDiskFreeSpaceExW(PCWSTR(w.as_ptr()), Some(&mut free), Some(&mut total), None) };
    let s = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(0)]);
    Drive { label: s(&label), fs: s(&fs), path, kind, total, free }
}
