//! Data for Quick Look. Images, video, audio, PDF and fonts are rendered by
//! the WebView straight from the `preview://` protocol; this crate handles the
//! cases that need reading and sniffing first.

use cp_core::Result;
use serde::Serialize;
use std::io::Read;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TextPreview {
    pub text: String,
    /// More bytes exist beyond what was read.
    pub truncated: bool,
    /// Looks binary: the UI shows a hex/summary card instead.
    pub binary: bool,
    /// Highlighter language id ("rust", "json"...), empty for plain text.
    pub lang: String,
}

/// Read up to `max` bytes of a text file, decoding UTF-8 / UTF-16 (BOM) / Latin-1.
pub fn text(path: &str, max: usize) -> Result<TextPreview> {
    let mut f = std::fs::File::open(path)?;
    let mut buf = vec![0u8; max + 1];
    let mut n = 0;
    while n < buf.len() {
        let r = f.read(&mut buf[n..])?;
        if r == 0 {
            break;
        }
        n += r;
    }
    let truncated = n > max;
    buf.truncate(n.min(max));
    let lang = lang_for(path);

    let (text, binary) = if let Some(rest) = buf.strip_prefix(&[0xFF, 0xFE]) {
        (utf16(rest, u16::from_le_bytes), false)
    } else if let Some(rest) = buf.strip_prefix(&[0xFE, 0xFF]) {
        (utf16(rest, u16::from_be_bytes), false)
    } else {
        let b = buf.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&buf);
        let nul = b.iter().take(8192).filter(|&&c| c == 0).count();
        if nul > 0 {
            (String::new(), true)
        } else {
            match std::str::from_utf8(b) {
                Ok(s) => (s.to_string(), false),
                // Cut mid-character at the read limit: keep the valid prefix.
                Err(e) if truncated && b.len() - e.valid_up_to() < 4 => (String::from_utf8_lossy(&b[..e.valid_up_to()]).into_owned(), false),
                Err(_) => (b.iter().map(|&c| c as char).collect(), false), // Latin-1 / ANSI best effort
            }
        }
    };
    Ok(TextPreview { text, truncated, binary, lang: lang.to_string() })
}

fn utf16(b: &[u8], f: fn([u8; 2]) -> u16) -> String {
    let u: Vec<u16> = b.chunks_exact(2).map(|c| f([c[0], c[1]])).collect();
    String::from_utf16_lossy(&u)
}

fn lang_for(path: &str) -> &'static str {
    let ext = cp_core::split_ext(path).1.to_ascii_lowercase();
    match ext.as_str() {
        "rs" => "rust",
        "js" | "mjs" | "cjs" | "jsx" => "javascript",
        "ts" | "tsx" => "typescript",
        "py" => "python",
        "c" | "h" => "c",
        "cpp" | "hpp" | "cc" => "cpp",
        "cs" => "csharp",
        "java" => "java",
        "kt" => "kotlin",
        "go" => "go",
        "rb" => "ruby",
        "php" => "php",
        "swift" => "swift",
        "lua" => "lua",
        "sh" => "bash",
        "ps1" => "powershell",
        "bat" | "cmd" => "dos",
        "html" | "htm" | "xml" | "svg" | "svelte" | "vue" => "xml",
        "css" | "scss" => "css",
        "json" => "json",
        "yaml" | "yml" => "yaml",
        "toml" | "ini" | "cfg" | "conf" => "ini",
        "sql" => "sql",
        "md" | "markdown" => "markdown",
        "dart" => "dart",
        _ => "",
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImageInfo {
    pub width: u32,
    pub height: u32,
}

/// Dimensions from the header only (no full decode).
pub fn image_info(path: &str) -> Result<ImageInfo> {
    let (width, height) = image::image_dimensions(path).map_err(cp_core::Error::other)?;
    Ok(ImageInfo { width, height })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes() {
        let d = std::env::temp_dir();
        let p = d.join(format!("cpprev-{}.rs", std::process::id()));
        std::fs::write(&p, "fn main() { \"xin chào\" }").unwrap();
        let t = text(p.to_str().unwrap(), 1000).unwrap();
        assert_eq!((t.lang.as_str(), t.binary, t.truncated), ("rust", false, false));
        assert!(t.text.contains("chào"));

        // UTF-16 LE with BOM, as Notepad writes "Unicode"
        let mut b = vec![0xFF, 0xFE];
        b.extend("hi".encode_utf16().flat_map(|c| c.to_le_bytes()));
        std::fs::write(&p, &b).unwrap();
        assert_eq!(text(p.to_str().unwrap(), 100).unwrap().text, "hi");

        std::fs::write(&p, [0u8, 1, 2, 3]).unwrap();
        assert!(text(p.to_str().unwrap(), 100).unwrap().binary);

        // limit cuts inside "à" (2 bytes): keep the valid prefix
        std::fs::write(&p, "aà").unwrap();
        let t = text(p.to_str().unwrap(), 2).unwrap();
        assert_eq!((t.text.as_str(), t.truncated), ("a", true));
        std::fs::remove_file(p).unwrap();
    }
}
