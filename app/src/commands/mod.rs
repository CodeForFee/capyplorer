//! IPC surface. Commands only translate arguments and errors; the work lives
//! in the cp-* crates. Anything that may touch the disk runs off the IPC thread.

pub mod fs;
pub mod ops;
pub mod search;
pub mod shell;
pub mod store;
pub mod tools;

use cp_core::{Error, Result};

/// Run blocking work on Tauri's blocking pool.
pub async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(Error::other)?
}
