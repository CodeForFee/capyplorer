//! Audio/video through FFmpeg. Not bundled: on first use the UI asks the user,
//! then [`install`] downloads the official "release essentials" build from
//! gyan.dev, verifies its published SHA-256, and keeps only ffmpeg/ffprobe.

use crate::output_path;
use cp_core::{Cancel, Error, Progress, Result};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const DOWNLOAD_URL: &str = "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip";
pub const DOWNLOAD_SOURCE: &str = "gyan.dev (official FFmpeg Windows builds linked from ffmpeg.org)";
/// Shown to the user before they agree to download.
pub const APPROX_SIZE_MB: u32 = 100;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// ffmpeg.exe from our own folder first, then PATH.
pub fn locate(bin_dir: &Path) -> Option<PathBuf> {
    let own = bin_dir.join("ffmpeg.exe");
    if own.is_file() {
        return Some(own);
    }
    std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join("ffmpeg.exe")).find(|f| f.is_file()))
}

pub fn install(bin_dir: &Path, cancel: &Cancel, progress: &mut dyn FnMut(Progress)) -> Result<PathBuf> {
    std::fs::create_dir_all(bin_dir)?;
    let expected = ureq::get(format!("{DOWNLOAD_URL}.sha256"))
        .call()
        .map_err(Error::other)?
        .body_mut()
        .read_to_string()
        .map_err(Error::other)?;
    let expected = expected.split_whitespace().next().unwrap_or("").to_lowercase();
    if expected.len() != 64 {
        return Err(Error::Other("could not get the FFmpeg checksum".into()));
    }

    let mut resp = ureq::get(DOWNLOAD_URL).call().map_err(Error::other)?;
    let total = resp.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse().ok()).unwrap_or(0u64);
    let zip_path = bin_dir.join("ffmpeg-download.zip.part");
    let mut file = std::fs::File::create(&zip_path)?;
    let mut hasher = Sha256::new();
    let mut reader = resp.body_mut().with_config().limit(1 << 30).reader();
    let mut buf = vec![0u8; 1 << 16];
    let mut done = 0u64;
    let res = (|| -> Result<()> {
        loop {
            cancel.check()?;
            let n = reader.read(&mut buf)?;
            if n == 0 {
                return Ok(());
            }
            hasher.update(&buf[..n]);
            file.write_all(&buf[..n])?;
            done += n as u64;
            progress(Progress { done, total, message: "Downloading FFmpeg".into() });
        }
    })();
    drop(file);
    let cleanup = || {
        let _ = std::fs::remove_file(&zip_path);
    };
    if let Err(e) = res {
        cleanup();
        return Err(e);
    }
    let got: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if got != expected {
        cleanup();
        return Err(Error::Other("FFmpeg download failed verification (checksum mismatch); nothing was installed".into()));
    }

    progress(Progress { done: total, total, message: "Unpacking".into() });
    let mut z = zip::ZipArchive::new(std::fs::File::open(&zip_path)?).map_err(Error::other)?;
    for want in ["ffmpeg.exe", "ffprobe.exe"] {
        let idx = (0..z.len())
            .find(|&i| z.name_for_index(i).is_some_and(|n| n.ends_with(&format!("/bin/{want}"))))
            .ok_or_else(|| Error::Other(format!("{want} not found in the download")))?;
        let mut f = z.by_index(idx).map_err(Error::other)?;
        std::io::copy(&mut f, &mut std::fs::File::create(bin_dir.join(want))?)?;
    }
    cleanup();
    Ok(bin_dir.join("ffmpeg.exe"))
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Preset {
    /// H.264 + AAC, plays everywhere.
    Mp4,
    /// VP9 + Opus.
    Webm,
    /// Same codec settings as Mp4 but smaller (CRF 28).
    CompressVideo,
    Gif,
    Mp3,
    M4a,
    Wav,
    Flac,
}

impl Preset {
    fn ext(self) -> &'static str {
        match self {
            Preset::Mp4 | Preset::CompressVideo => "mp4",
            Preset::Webm => "webm",
            Preset::Gif => "gif",
            Preset::Mp3 => "mp3",
            Preset::M4a => "m4a",
            Preset::Wav => "wav",
            Preset::Flac => "flac",
        }
    }

    fn args(self) -> Vec<&'static str> {
        match self {
            Preset::Mp4 => vec!["-c:v", "libx264", "-preset", "medium", "-crf", "23", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "160k", "-movflags", "+faststart"],
            Preset::CompressVideo => vec!["-c:v", "libx264", "-preset", "slow", "-crf", "28", "-pix_fmt", "yuv420p", "-c:a", "aac", "-b:a", "128k", "-movflags", "+faststart"],
            Preset::Webm => vec!["-c:v", "libvpx-vp9", "-crf", "33", "-b:v", "0", "-row-mt", "1", "-c:a", "libopus", "-b:a", "128k"],
            Preset::Gif => vec!["-vf", "fps=12,scale=480:-1:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse", "-an"],
            Preset::Mp3 => vec!["-vn", "-c:a", "libmp3lame", "-q:a", "2"],
            Preset::M4a => vec!["-vn", "-c:a", "aac", "-b:a", "192k"],
            Preset::Wav => vec!["-vn", "-c:a", "pcm_s16le"],
            Preset::Flac => vec!["-vn", "-c:a", "flac"],
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MediaOpts {
    /// Seconds.
    #[serde(default)]
    pub start: Option<f64>,
    #[serde(default)]
    pub end: Option<f64>,
    #[serde(default)]
    pub out_dir: Option<String>,
}

fn duration(ffmpeg: &Path, input: &str) -> Option<f64> {
    let probe = ffmpeg.with_file_name("ffprobe.exe");
    let out = Command::new(probe)
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0", input])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse().ok()
}

/// Convert one file. Progress comes from FFmpeg's `-progress` stream.
pub fn run(ffmpeg: &Path, input: &str, preset: Preset, opts: &MediaOpts, cancel: &Cancel, progress: &mut dyn FnMut(Progress)) -> Result<String> {
    let out = output_path(Path::new(input), opts.out_dir.as_deref(), preset.ext());
    let mut span = duration(ffmpeg, input).unwrap_or(0.0);
    let mut cmd = Command::new(ffmpeg);
    cmd.args(["-hide_banner", "-nostdin", "-n"]);
    if let Some(s) = opts.start {
        cmd.args(["-ss", &s.to_string()]);
        span -= s;
    }
    if let Some(e) = opts.end {
        cmd.args(["-to", &e.to_string()]);
        span = e - opts.start.unwrap_or(0.0);
    }
    cmd.arg("-i").arg(input).args(preset.args()).args(["-progress", "pipe:1", "-nostats"]).arg(&out);
    let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).creation_flags(CREATE_NO_WINDOW).spawn().map_err(Error::from)?;

    // stderr is drained on a thread so FFmpeg can never block on a full pipe.
    let mut stderr = child.stderr.take().unwrap();
    let err_thread = std::thread::spawn(move || {
        let mut s = String::new();
        let _ = stderr.read_to_string(&mut s);
        s
    });
    let total_ms = (span.max(0.0) * 1000.0) as u64;
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        if cancel.is_cancelled() {
            let _ = child.kill();
            break;
        }
        let Ok(line) = line else { break };
        if let Some(us) = line.strip_prefix("out_time_us=").or_else(|| line.strip_prefix("out_time_ms=")) {
            if let Ok(us) = us.trim().parse::<u64>() {
                progress(Progress { done: (us / 1000).min(total_ms), total: total_ms, message: input.to_string() });
            }
        }
    }
    let status = child.wait()?;
    let log = err_thread.join().unwrap_or_default();
    if cancel.is_cancelled() || !status.success() {
        let _ = std::fs::remove_file(&out);
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let last = log.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("FFmpeg failed");
        return Err(Error::Other(last.to_string()));
    }
    Ok(out.to_string_lossy().into_owned())
}
