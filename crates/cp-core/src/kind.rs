use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Folder,
    Image,
    Video,
    Audio,
    Document,
    Pdf,
    Code,
    Text,
    Archive,
    Executable,
    Font,
    Other,
}

impl FileKind {
    pub fn from_name(name: &str, is_dir: bool) -> Self {
        if is_dir {
            return FileKind::Folder;
        }
        let ext = crate::split_ext(name).1.to_ascii_lowercase();
        Self::from_ext(&ext)
    }

    pub fn from_ext(ext: &str) -> Self {
        use FileKind::*;
        match ext {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "ico" | "svg"
            | "heic" | "heif" | "avif" | "jfif" | "raw" | "cr2" | "cr3" | "nef" | "arw" | "dng"
            | "psd" => Image,
            "mp4" | "mkv" | "mov" | "avi" | "webm" | "wmv" | "flv" | "m4v" | "mpg" | "mpeg"
            | "ts" | "3gp" => Video,
            "mp3" | "wav" | "flac" | "aac" | "ogg" | "opus" | "m4a" | "wma" | "aiff" => Audio,
            "pdf" => Pdf,
            "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp" | "rtf"
            | "epub" => Document,
            "rs" | "js" | "mjs" | "cjs" | "jsx" | "tsx" | "py" | "c" | "h" | "cpp" | "hpp"
            | "cc" | "cs" | "java" | "kt" | "go" | "rb" | "php" | "swift" | "lua" | "sh"
            | "ps1" | "bat" | "cmd" | "html" | "htm" | "css" | "scss" | "json" | "yaml"
            | "yml" | "toml" | "xml" | "sql" | "svelte" | "vue" | "dart" | "zig" | "ini" => Code,
            "txt" | "md" | "markdown" | "log" | "csv" | "tsv" | "nfo" | "cfg" | "conf" | "env" => {
                Text
            }
            "zip" | "7z" | "rar" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "cab" | "iso" => {
                Archive
            }
            "exe" | "msi" | "dll" | "appx" | "msix" | "com" | "scr" => Executable,
            "ttf" | "otf" | "woff" | "woff2" => Font,
            _ => Other,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kinds() {
        assert_eq!(FileKind::from_name("a.PNG", false), FileKind::Image);
        assert_eq!(FileKind::from_name("a.tar.gz", false), FileKind::Archive);
        assert_eq!(FileKind::from_name("folder.png", true), FileKind::Folder);
        assert_eq!(FileKind::from_name("Makefile", false), FileKind::Other);
    }
}
