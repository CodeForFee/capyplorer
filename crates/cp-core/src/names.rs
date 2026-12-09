/// Split `name` into (stem, ext) without the dot. Leading-dot files (".env") have no ext.
pub fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => (&name[..i], &name[i + 1..]),
        _ => (name, ""),
    }
}

/// Explorer-style "keep both" name: `a.txt` → `a (2).txt`, `a (2).txt` → `a (3).txt`.
/// `exists` is asked for each candidate until one is free.
pub fn unique_name(name: &str, exists: impl Fn(&str) -> bool) -> String {
    if !exists(name) {
        return name.to_string();
    }
    let (stem, ext) = split_ext(name);
    let base = strip_counter(stem);
    let mut n = 2u32;
    loop {
        let candidate = if ext.is_empty() {
            format!("{base} ({n})")
        } else {
            format!("{base} ({n}).{ext}")
        };
        if !exists(&candidate) {
            return candidate;
        }
        n += 1;
    }
}

/// `"report (3)"` → `"report"`; anything else unchanged.
fn strip_counter(stem: &str) -> &str {
    if let Some(open) = stem.rfind(" (") {
        let tail = &stem[open + 2..];
        if let Some(num) = tail.strip_suffix(')') {
            if !num.is_empty() && num.bytes().all(|b| b.is_ascii_digit()) {
                return &stem[..open];
            }
        }
    }
    stem
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn ext_split() {
        assert_eq!(split_ext("a.txt"), ("a", "txt"));
        assert_eq!(split_ext(".env"), (".env", ""));
        assert_eq!(split_ext("noext"), ("noext", ""));
        assert_eq!(split_ext("a.tar.gz"), ("a.tar", "gz"));
        assert_eq!(split_ext("trailing."), ("trailing.", ""));
    }

    #[test]
    fn unique() {
        let taken: HashSet<&str> = ["a.txt", "a (2).txt", "b"].into();
        let ex = |n: &str| taken.contains(n);
        assert_eq!(unique_name("a.txt", ex), "a (3).txt");
        assert_eq!(unique_name("a (2).txt", ex), "a (3).txt");
        assert_eq!(unique_name("b", ex), "b (2)");
        assert_eq!(unique_name("c.txt", ex), "c.txt");
    }
}
