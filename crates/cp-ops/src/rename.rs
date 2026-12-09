use regex::RegexBuilder;
use serde::Deserialize;

#[derive(Debug, Clone, Copy, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum CaseMode {
    #[default]
    Keep,
    Lower,
    Upper,
    Title,
}

/// Batch-rename rule. Applied in order: find/replace on the stem → template → case.
/// Template tokens: `{name}` (stem after replace), `{ext}`, `{n}` / `{n:3}` (counter, zero-padded).
#[derive(Debug, Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct RenameRule {
    pub find: String,
    pub replace: String,
    pub regex: bool,
    pub case_sensitive: bool,
    /// Empty = `{name}.{ext}`.
    pub template: String,
    pub case: CaseMode,
    pub start: u32,
    pub step: u32,
    /// Also apply find/replace and case to the extension.
    pub include_ext: bool,
}

/// New name per input name, or an error message for that row.
pub fn preview(names: &[String], rule: &RenameRule) -> Vec<Result<String, String>> {
    let re = if rule.find.is_empty() {
        None
    } else {
        let pat = if rule.regex { rule.find.clone() } else { regex::escape(&rule.find) };
        match RegexBuilder::new(&pat).case_insensitive(!rule.case_sensitive).build() {
            Ok(r) => Some(r),
            Err(e) => return names.iter().map(|_| Err(format!("Invalid pattern: {e}"))).collect(),
        }
    };
    let step = rule.step.max(1);
    names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let (stem, ext) = if rule.include_ext { (name.as_str(), "") } else { cp_core::split_ext(name) };
            let mut stem = match &re {
                Some(r) => r.replace_all(stem, rule.replace.as_str()).into_owned(),
                None => stem.to_string(),
            };
            let n = rule.start as u64 + i as u64 * step as u64;
            let mut out = if rule.template.is_empty() {
                if ext.is_empty() { stem.clone() } else { format!("{stem}.{ext}") }
            } else {
                stem = expand(&rule.template, &stem, ext, n);
                stem.clone()
            };
            out = match rule.case {
                CaseMode::Keep => out,
                CaseMode::Lower => out.to_lowercase(),
                CaseMode::Upper => out.to_uppercase(),
                CaseMode::Title => title(&out),
            };
            crate::validate_name(&out).map(|_| out).map_err(|e| e.to_string())
        })
        .collect()
}

fn expand(t: &str, stem: &str, ext: &str, n: u64) -> String {
    let mut out = String::with_capacity(t.len() + stem.len());
    let mut rest = t;
    while let Some(i) = rest.find('{') {
        out.push_str(&rest[..i]);
        let Some(j) = rest[i..].find('}') else {
            out.push_str(&rest[i..]);
            return out;
        };
        let tok = &rest[i + 1..i + j];
        match tok {
            "name" => out.push_str(stem),
            "ext" => out.push_str(ext),
            "n" => out.push_str(&n.to_string()),
            _ if tok.starts_with("n:") => {
                let w = tok[2..].parse::<usize>().unwrap_or(1);
                out.push_str(&format!("{n:0w$}"));
            }
            _ => out.push_str(&rest[i..=i + j]),
        }
        rest = &rest[i + j + 1..];
    }
    out.push_str(rest);
    out
}

fn title(s: &str) -> String {
    let mut up = true;
    s.chars()
        .map(|c| {
            let r = if up { c.to_uppercase().collect::<String>() } else { c.to_lowercase().collect() };
            up = !c.is_alphanumeric();
            r
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(names: &[&str], rule: RenameRule) -> Vec<String> {
        let v: Vec<String> = names.iter().map(|s| s.to_string()).collect();
        preview(&v, &rule).into_iter().map(|r| r.unwrap_or_else(|e| format!("ERR {e}"))).collect()
    }
    #[test]
    fn rules() {
        assert_eq!(
            run(&["IMG_001.JPG", "IMG_002.JPG"], RenameRule { template: "Trip {n:3}.{ext}".into(), start: 1, ..Default::default() }),
            ["Trip 001.JPG", "Trip 002.JPG"]
        );
        assert_eq!(
            run(&["a-b-c.txt"], RenameRule { find: "-".into(), replace: " ".into(), case: CaseMode::Title, ..Default::default() }),
            ["A B C.Txt"]
        );
        assert_eq!(
            run(&["v1.2 song.mp3"], RenameRule { find: r"^v\d+\.\d+ ".into(), regex: true, ..Default::default() }),
            ["song.mp3"]
        );
        assert_eq!(run(&["a.txt"], RenameRule { find: "a".into(), replace: "?".into(), ..Default::default() })[0].starts_with("ERR"), true);
        assert!(run(&["x"], RenameRule { find: "(".into(), regex: true, ..Default::default() })[0].starts_with("ERR Invalid"));
    }
}
