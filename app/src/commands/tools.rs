//! Previews, converters and power tools. Long work runs as a task (see tasks.rs).

use super::blocking;
use crate::state::App;
use crate::tasks;
use cp_convert::archive::{ArchiveEntry, ArchiveFormat};
use cp_convert::ffmpeg::{MediaOpts, Preset};
use cp_convert::image_conv::ImageOpts;
use cp_convert::BatchResult;
use cp_core::{Error, Result};
use tauri::State;

#[tauri::command]
pub async fn preview_text(path: String) -> Result<cp_preview::TextPreview> {
    blocking(move || cp_preview::text(&path, 256 * 1024)).await
}

#[tauri::command]
pub async fn image_info(path: String) -> Result<cp_preview::ImageInfo> {
    blocking(move || cp_preview::image_info(&path)).await
}

#[tauri::command]
pub async fn archive_list(path: String) -> Result<Vec<ArchiveEntry>> {
    blocking(move || cp_convert::archive::list(&path)).await
}

#[tauri::command]
pub fn task_cancel(app: State<'_, App>, id: u64) {
    tasks::cancel(&app, id)
}

#[tauri::command]
pub fn convert_images(app: State<'_, App>, paths: Vec<String>, opts: ImageOpts) -> u64 {
    tasks::spawn(&app, "convert-images", move |cancel, rep| Ok(cp_convert::image_conv::convert(&paths, &opts, cancel, &mut |p| rep.report(p))))
}

#[tauri::command]
pub fn pdf_merge(app: State<'_, App>, paths: Vec<String>, out: String) -> u64 {
    tasks::spawn(&app, "pdf-merge", move |cancel, _| {
        cp_convert::pdf::merge(&paths, &out, cancel)?;
        Ok(BatchResult { outputs: vec![out], errors: vec![] })
    })
}

#[tauri::command]
pub fn pdf_split(app: State<'_, App>, path: String) -> u64 {
    tasks::spawn(&app, "pdf-split", move |cancel, rep| {
        let outputs = cp_convert::pdf::split(&path, None, cancel, &mut |p| rep.report(p))?;
        Ok(BatchResult { outputs, errors: vec![] })
    })
}

#[tauri::command]
pub fn images_to_pdf(app: State<'_, App>, paths: Vec<String>, out: String) -> u64 {
    tasks::spawn(&app, "images-to-pdf", move |cancel, rep| {
        cp_convert::pdf::images_to_pdf(&paths, &out, cancel, &mut |p| rep.report(p))?;
        Ok(BatchResult { outputs: vec![out], errors: vec![] })
    })
}

#[tauri::command]
pub fn archive_extract(app: State<'_, App>, path: String) -> u64 {
    tasks::spawn(&app, "extract", move |cancel, rep| {
        let out = cp_convert::archive::extract(&path, None, cancel, &mut |p| rep.report(p))?;
        Ok(BatchResult { outputs: vec![out], errors: vec![] })
    })
}

#[tauri::command]
pub fn archive_compress(app: State<'_, App>, paths: Vec<String>, out: String, format: ArchiveFormat) -> u64 {
    tasks::spawn(&app, "compress", move |cancel, rep| {
        let out = cp_convert::archive::compress(&paths, &out, format, cancel, &mut |p| rep.report(p))?;
        Ok(BatchResult { outputs: vec![out], errors: vec![] })
    })
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FfmpegStatus {
    installed: bool,
    path: Option<String>,
    url: &'static str,
    source: &'static str,
    size_mb: u32,
}

#[tauri::command]
pub fn ffmpeg_status(app: State<'_, App>) -> FfmpegStatus {
    let p = cp_convert::ffmpeg::locate(&app.bin_dir());
    FfmpegStatus {
        installed: p.is_some(),
        path: p.map(|p| p.to_string_lossy().into_owned()),
        url: cp_convert::ffmpeg::DOWNLOAD_URL,
        source: cp_convert::ffmpeg::DOWNLOAD_SOURCE,
        size_mb: cp_convert::ffmpeg::APPROX_SIZE_MB,
    }
}

/// Only called after the user agreed in the UI (source and size are shown).
#[tauri::command]
pub fn ffmpeg_install(app: State<'_, App>) -> u64 {
    let dir = app.bin_dir();
    tasks::spawn(&app, "ffmpeg-install", move |cancel, rep| {
        let p = cp_convert::ffmpeg::install(&dir, cancel, &mut |p| rep.report(p))?;
        Ok(p.to_string_lossy().into_owned())
    })
}

#[tauri::command]
pub fn media_convert(app: State<'_, App>, paths: Vec<String>, preset: Preset, opts: MediaOpts) -> Result<u64> {
    let ffmpeg = cp_convert::ffmpeg::locate(&app.bin_dir()).ok_or_else(|| Error::NotFound("FFmpeg is not installed".into()))?;
    Ok(tasks::spawn(&app, "media", move |cancel, rep| {
        let mut r = BatchResult::default();
        for p in &paths {
            match cp_convert::ffmpeg::run(&ffmpeg, p, preset, &opts, cancel, &mut |pr| rep.report(pr)) {
                Ok(o) => r.outputs.push(o),
                Err(Error::Cancelled) => return Err(Error::Cancelled),
                Err(e) => r.errors.push(format!("{p}: {e}")),
            }
        }
        Ok(r)
    }))
}

#[tauri::command]
pub fn find_duplicates(app: State<'_, App>, roots: Vec<String>, min_size: u64) -> u64 {
    tasks::spawn(&app, "duplicates", move |cancel, rep| cp_fs::duplicates(&roots, min_size, cancel, &|p| rep.report(p)))
}

#[tauri::command]
pub fn disk_usage(app: State<'_, App>, root: String, depth: usize) -> u64 {
    tasks::spawn(&app, "disk-usage", move |cancel, rep| cp_fs::disk_usage(&root, depth.clamp(1, 6), cancel, &|p| rep.report(p)))
}

#[tauri::command]
pub fn checksums(app: State<'_, App>, path: String) -> u64 {
    tasks::spawn(&app, "checksums", move |cancel, _| cp_fs::checksums(&path, cancel))
}
