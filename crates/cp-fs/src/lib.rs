//! File system reads that never block the UI: streaming listing, drives, watcher, sizes.

mod drives;
mod list;
mod size;
mod tools;
mod watch;

pub use drives::{drives, Drive, DriveType};
pub use list::{list_dir, stat};
pub use size::{dir_size, DirSize};
pub use tools::{checksums, disk_usage, duplicates, Checksums, DupGroup, UsageNode};
pub use watch::DirWatcher;

/// FILETIME (100ns since 1601) → Unix milliseconds.
pub(crate) fn filetime_ms(low: u32, high: u32) -> i64 {
    let t = ((high as u64) << 32) | low as u64;
    if t == 0 {
        return 0;
    }
    (t / 10_000) as i64 - 11_644_473_600_000
}

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
