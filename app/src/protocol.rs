//! Custom URL schemes served to the WebView (http://<scheme>.localhost/ on Windows):
//!
//! - `thumb`   shell thumbnails and icons, PNG, cached by the browser.
//! - `preview` raw file bytes for Quick Look (images, video with seeking, audio,
//!   PDF, fonts), plus `decode=1` to turn HEIC/RAW/etc. into PNG through WIC.
//!
//! Both run on background threads; a slow file never blocks anything else.

use parking_lot::Mutex;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::sync::OnceLock;
use tauri::http::{header, Request, Response, StatusCode};
use tauri::UriSchemeResponder;

fn query(req: &Request<Vec<u8>>) -> HashMap<String, String> {
    req.uri()
        .query()
        .unwrap_or("")
        .split('&')
        .filter_map(|kv| {
            let (k, v) = kv.split_once('=')?;
            Some((k.to_string(), percent_decode(v)))
        })
        .collect()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 3;
                        continue;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b'+' => out.push(b' '),
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn status(code: StatusCode, msg: &str) -> Response<Vec<u8>> {
    Response::builder().status(code).header(header::CONTENT_TYPE, "text/plain").body(msg.as_bytes().to_vec()).unwrap()
}

/// Extensions whose icon is the same for every file: cache those per extension.
fn shared_icon(ext: &str) -> bool {
    !matches!(ext, "exe" | "lnk" | "ico" | "url" | "msc" | "cpl" | "scr" | "appref-ms" | "")
}

fn icon_cache() -> &'static Mutex<HashMap<(String, u32), Vec<u8>>> {
    static C: OnceLock<Mutex<HashMap<(String, u32), Vec<u8>>>> = OnceLock::new();
    C.get_or_init(Default::default)
}

pub fn thumb(req: Request<Vec<u8>>, responder: UriSchemeResponder) {
    std::thread::spawn(move || {
        let q = query(&req);
        let Some(path) = q.get("p") else { return responder.respond(status(StatusCode::BAD_REQUEST, "p")) };
        let size: u32 = q.get("s").and_then(|s| s.parse().ok()).unwrap_or(64);
        let icon = q.get("m").map(String::as_str) == Some("icon");
        let ext = cp_core::split_ext(path).1.to_ascii_lowercase();
        // Folders are never shared: Desktop, Downloads, OneDrive... each have their own icon.
        let shareable = icon && shared_icon(&ext) && !std::path::Path::new(path).is_dir();
        let cache_key = (ext.clone(), size);
        if shareable {
            if let Some(png) = icon_cache().lock().get(&cache_key) {
                return responder.respond(png_response(png.clone()));
            }
        }
        let mode = if icon { cp_shell::ThumbMode::Icon } else { cp_shell::ThumbMode::Thumb };
        match cp_shell::thumbnail(path, size, mode) {
            Ok(png) => {
                if shareable {
                    icon_cache().lock().insert(cache_key, png.clone());
                }
                responder.respond(png_response(png))
            }
            Err(e) => responder.respond(status(StatusCode::NOT_FOUND, &e.to_string())),
        }
    });
}

fn png_response(png: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .header(header::CONTENT_TYPE, "image/png")
        .header(header::CACHE_CONTROL, "max-age=3600")
        .body(png)
        .unwrap()
}

fn mime(path: &str) -> &'static str {
    match cp_core::split_ext(path).1.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" | "jfif" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "ico" => "image/x-icon",
        "svg" => "image/svg+xml",
        "avif" => "image/avif",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        "m4a" | "aac" => "audio/mp4",
        "pdf" => "application/pdf",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

const CHUNK: u64 = 4 << 20;

pub fn preview(req: Request<Vec<u8>>, responder: UriSchemeResponder) {
    std::thread::spawn(move || {
        let q = query(&req);
        let Some(path) = q.get("p").cloned() else { return responder.respond(status(StatusCode::BAD_REQUEST, "p")) };
        if q.contains_key("decode") {
            return responder.respond(decode(&path));
        }
        let mut f = match std::fs::File::open(&path) {
            Ok(f) => f,
            Err(e) => return responder.respond(status(StatusCode::NOT_FOUND, &e.to_string())),
        };
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        let range = req
            .headers()
            .get(header::RANGE)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("bytes="))
            .and_then(|v| v.split(',').next())
            .and_then(|v| v.split_once('-'))
            .map(|(a, b)| {
                let start: u64 = a.parse().unwrap_or(0);
                let end: u64 = b.parse().unwrap_or(len.saturating_sub(1)).min(start + CHUNK - 1).min(len.saturating_sub(1));
                (start, end)
            });
        let ty = mime(&path);
        let resp = match range {
            Some((start, end)) if start < len => {
                let mut buf = vec![0u8; (end - start + 1) as usize];
                if f.seek(SeekFrom::Start(start)).and_then(|_| f.read_exact(&mut buf)).is_err() {
                    return responder.respond(status(StatusCode::INTERNAL_SERVER_ERROR, "read"));
                }
                Response::builder()
                    .status(StatusCode::PARTIAL_CONTENT)
                    .header(header::CONTENT_TYPE, ty)
                    .header(header::ACCEPT_RANGES, "bytes")
                    .header(header::CONTENT_RANGE, format!("bytes {start}-{end}/{len}"))
                    .header(header::CONTENT_LENGTH, buf.len())
                    .body(buf)
                    .unwrap()
            }
            Some(_) => status(StatusCode::RANGE_NOT_SATISFIABLE, "range"),
            None => {
                // Whole file for images/PDF/fonts; media players always use ranges.
                if len > 512 << 20 {
                    return responder.respond(status(StatusCode::PAYLOAD_TOO_LARGE, "too large"));
                }
                let mut buf = Vec::with_capacity(len as usize);
                if f.read_to_end(&mut buf).is_err() {
                    return responder.respond(status(StatusCode::INTERNAL_SERVER_ERROR, "read"));
                }
                Response::builder().header(header::CONTENT_TYPE, ty).header(header::ACCEPT_RANGES, "bytes").body(buf).unwrap()
            }
        };
        responder.respond(resp);
    });
}

/// HEIC/RAW/TIFF/PSD...: let Windows decode, send a PNG (longest side ≤ 2560).
fn decode(path: &str) -> Response<Vec<u8>> {
    let img = match cp_convert::image_conv::load(std::path::Path::new(path)) {
        Ok(i) => i,
        Err(e) => return status(StatusCode::UNSUPPORTED_MEDIA_TYPE, &e.to_string()),
    };
    let img = if img.width().max(img.height()) > 2560 { img.resize(2560, 2560, image::imageops::FilterType::Triangle) } else { img };
    let mut out = std::io::Cursor::new(Vec::new());
    if img.write_to(&mut out, image::ImageFormat::Png).is_err() {
        return status(StatusCode::INTERNAL_SERVER_ERROR, "encode");
    }
    png_response(out.into_inner())
}

#[cfg(test)]
mod tests {
    #[test]
    fn decoding() {
        assert_eq!(super::percent_decode("C%3A%5CUsers%5Cme%20x+y%E1%BA%A3"), "C:\\Users\\me x yả");
        assert_eq!(super::percent_decode("100%"), "100%");
    }
}
