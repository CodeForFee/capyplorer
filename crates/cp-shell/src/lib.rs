//! Everything that talks to the Windows shell. All COM work runs on dedicated
//! STA worker threads so nothing here can ever stall the UI thread, which is
//! exactly the trap Explorer falls into.

mod clipboard;
mod drag;
mod openwith;
mod sta;
mod sys;
mod thumb;
mod wic;

pub use clipboard::{get_files as clipboard_files, set_files as clipboard_set_files};
pub use drag::drag_files;
pub use openwith::{open_with_app, open_with_apps, AppHandler};
pub use sys::*;
pub use thumb::{thumbnail, ThumbMode};
pub use wic::decode as wic_decode;

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(crate) fn win_err(e: windows::core::Error) -> cp_core::Error {
    cp_core::Error::Other(e.message().to_string())
}
