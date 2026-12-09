//! Converters. Images, PDF and archives are built in; audio/video goes through
//! FFmpeg, which is downloaded only when the user asks for it the first time.

pub mod archive;
pub mod ffmpeg;
pub mod image_conv;
pub mod pdf;

use std::path::{Path, PathBuf};

/// `dir/stem.ext`, made unique so a conversion never overwrites anything.
pub(crate) fn output_path(src: &Path, out_dir: Option<&str>, ext: &str) -> PathBuf {
    let dir = out_dir.map(PathBuf::from).unwrap_or_else(|| src.parent().unwrap_or(Path::new(".")).to_path_buf());
    let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "output".into());
    let name = cp_core::unique_name(&format!("{stem}.{ext}"), |n| dir.join(n).exists());
    dir.join(name)
}

/// Outcome of a batch: what was written and what failed (with reasons).
#[derive(Debug, Clone, serde::Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BatchResult {
    pub outputs: Vec<String>,
    pub errors: Vec<String>,
}
