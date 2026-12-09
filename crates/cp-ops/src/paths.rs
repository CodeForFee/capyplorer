use cp_core::{Error, Result};

const RESERVED: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Windows file-name rules, with messages a person can act on.
pub fn validate_name(name: &str) -> Result<()> {
    let bad = |m: &str| Err(Error::Invalid(m.to_string()));
    if name.trim().is_empty() {
        return bad("Name cannot be empty");
    }
    if let Some(c) = name.chars().find(|c| r#"\/:*?"<>|"#.contains(*c) || (*c as u32) < 32) {
        return bad(&format!("Name cannot contain {c:?}"));
    }
    if name.ends_with('.') || name.ends_with(' ') {
        return bad("Name cannot end with a dot or space");
    }
    let stem = name.split('.').next().unwrap_or("").trim_end();
    if RESERVED.iter().any(|r| r.eq_ignore_ascii_case(stem)) {
        return bad(&format!("\"{stem}\" is reserved by Windows"));
    }
    if name.len() > 255 {
        return bad("Name is too long");
    }
    Ok(())
}

/// Volume root of a path: "c:" or "\\server\share".
fn volume(p: &str) -> String {
    let p = p.replace('/', "\\").to_lowercase();
    if let Some(rest) = p.strip_prefix("\\\\") {
        let mut it = rest.split('\\');
        format!("\\\\{}\\{}", it.next().unwrap_or(""), it.next().unwrap_or(""))
    } else {
        p.chars().take(2).collect()
    }
}

pub fn same_volume(a: &str, b: &str) -> bool {
    volume(a) == volume(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        assert!(validate_name("ok name.txt").is_ok());
        for bad in ["", "  ", "a/b", "a:b", "x.", "x ", "CON", "con.txt", "LPT1"] {
            assert!(validate_name(bad).is_err(), "{bad:?}");
        }
        assert!(validate_name("CONSOLE").is_ok());
    }
    #[test]
    fn volumes() {
        assert!(same_volume(r"C:\a", r"c:\b\c"));
        assert!(!same_volume(r"C:\a", r"D:\a"));
        assert!(same_volume(r"\\srv\share\a", r"\\SRV\share\b"));
        assert!(!same_volume(r"\\srv\one\a", r"\\srv\two\a"));
    }
}
