//! Search syntax (Everything-compatible where it matters):
//!
//! | input            | meaning                                   |
//! |------------------|-------------------------------------------|
//! | `foo bar`        | name contains both (any order)            |
//! | `"foo bar"`      | exact phrase                              |
//! | `jpg\|png`       | either                                    |
//! | `!tmp` / `-tmp`  | not                                       |
//! | `*.mp4`, `a?c`   | wildcard on the whole name                |
//! | `users\me`       | a term with `\` matches the full path     |
//! | `ext:pdf;docx`   | extension list                            |
//! | `file:` `folder:`| only files / folders                      |
//! | `pic:` `video:` `audio:` `doc:` `zip:` `exe:` `code:` | type groups |
//! | `regex:^a.*z$`   | regex on the name (`path:` prefix for path) |
//! | `path:proj`      | full path contains                        |
//! | `~mnrs`          | fuzzy (letters in order: main.rs)         |
//! | `size:>1gb` `size:1mb..10mb` `size:empty|tiny|small|medium|large|huge` |
//! | `dm:today|yesterday|week|month|year|2024-05-01|>2024-01-01` | modified date |

use crate::Index;
use cp_core::FileKind;
use memchr::memmem;
use regex::bytes::{Regex, RegexBuilder};

#[derive(Debug, Clone, Copy, PartialEq, serde::Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum SortKey {
    #[default]
    Relevance,
    Name,
    Path,
    Size,
    Modified,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Cmp {
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Range(i64),
}

impl Cmp {
    pub(crate) fn test(self, v: i64, x: i64) -> bool {
        match self {
            Cmp::Lt => v < x,
            Cmp::Le => v <= x,
            Cmp::Gt => v > x,
            Cmp::Ge => v >= x,
            Cmp::Eq => v == x,
            Cmp::Range(hi) => v >= x && v <= hi,
        }
    }
}

#[derive(Debug)]
enum Term {
    Sub(Vec<u8>, bool),
    Re(Regex, bool),
    Ext(Vec<Vec<u8>>),
    Dir(bool),
    Kind(Vec<FileKind>),
    Fuzzy(Vec<u8>),
    Not(Box<Term>),
    Or(Vec<Term>),
}

/// Filters that need file metadata; applied to name matches afterwards.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Post {
    Size(Cmp, i64),
    Modified(Cmp, i64),
}

#[derive(Debug, Default)]
pub struct Query {
    terms: Vec<Term>,
    pub(crate) post: Vec<Post>,
    /// First plain word, used for relevance ranking.
    rank: Option<Vec<u8>>,
}

impl Query {
    /// `now_ms` is the current time and `tz_ms` the local UTC offset, for date words.
    pub fn parse(input: &str, now_ms: i64, tz_ms: i64) -> Result<Query, String> {
        let mut q = Query::default();
        for tok in tokenize(input) {
            let (neg, tok) = match tok.strip_prefix('!') {
                Some(t) => (true, t.to_string()),
                None => match tok.strip_prefix('-') {
                    Some(t) if !t.is_empty() => (true, t.to_string()),
                    _ => (false, tok),
                },
            };
            if let Some(v) = tok.strip_prefix("size:") {
                q.post.push(Post::Size(parse_size(v)?.0, parse_size(v)?.1));
                continue;
            }
            if let Some(v) = tok.strip_prefix("dm:").or_else(|| tok.strip_prefix("datemodified:")) {
                let (c, x) = parse_date(v, now_ms, tz_ms)?;
                q.post.push(Post::Modified(c, x));
                continue;
            }
            let t = parse_term(&tok)?;
            if !neg && q.rank.is_none() {
                if let Term::Sub(s, false) = &t {
                    q.rank = Some(s.clone());
                }
            }
            q.terms.push(if neg { Term::Not(Box::new(t)) } else { t });
        }
        Ok(q)
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty() && self.post.is_empty()
    }

    pub(crate) fn matches(&self, ix: &Index, i: u32) -> bool {
        let name = ix.lname(i);
        let dir = ix.nodes[i as usize].flags & crate::F_DIR != 0;
        let mut path: Option<Vec<u8>> = None;
        let mut get_path = || -> Vec<u8> { path.get_or_insert_with(|| ix.path(i).to_lowercase().into_bytes()).clone() };
        self.terms.iter().all(|t| eval(t, name, dir, ix.name(i), &mut get_path))
    }

    /// Name-only match used for the live-update overlay (no index node).
    pub(crate) fn matches_raw(&self, name: &str, path: &str, dir: bool) -> bool {
        let lname = name.to_lowercase();
        let mut get_path = || path.to_lowercase().into_bytes();
        self.terms.iter().all(|t| eval(t, lname.as_bytes(), dir, name, &mut get_path))
    }

    /// Lower is better: exact name, prefix, word start, anywhere.
    pub(crate) fn score(&self, name: &[u8]) -> u32 {
        let Some(r) = &self.rank else { return 0 };
        let class = if name == r.as_slice() || name.split(|&b| b == b'.').next() == Some(r.as_slice()) {
            0
        } else if name.starts_with(r) {
            1
        } else if memmem::find_iter(name, r).any(|p| p > 0 && !name[p - 1].is_ascii_alphanumeric()) {
            2
        } else {
            3
        };
        class * 1024 + name.len().min(1023) as u32
    }
}

fn eval(t: &Term, name: &[u8], dir: bool, orig: &str, path: &mut dyn FnMut() -> Vec<u8>) -> bool {
    match t {
        Term::Sub(s, false) => memmem::find(name, s).is_some(),
        Term::Sub(s, true) => memmem::find(&path(), s).is_some(),
        Term::Re(r, false) => r.is_match(name),
        Term::Re(r, true) => r.is_match(&path()),
        Term::Ext(list) => {
            !dir && name.iter().rposition(|&b| b == b'.').is_some_and(|p| list.iter().any(|e| &name[p + 1..] == e.as_slice()))
        }
        Term::Dir(want) => dir == *want,
        Term::Kind(kinds) => !dir && kinds.contains(&FileKind::from_name(orig, false)),
        Term::Fuzzy(f) => {
            let mut it = name.iter();
            f.iter().all(|c| it.any(|b| b == c))
        }
        Term::Not(t) => !eval(t, name, dir, orig, path),
        Term::Or(v) => v.iter().any(|t| eval(t, name, dir, orig, path)),
    }
}

fn parse_term(tok: &str) -> Result<Term, String> {
    if tok.contains('|') && !tok.starts_with("regex:") {
        return tok.split('|').filter(|s| !s.is_empty()).map(parse_term).collect::<Result<_, _>>().map(Term::Or);
    }
    let lower = tok.to_lowercase();
    if let Some(v) = lower.strip_prefix("ext:") {
        return Ok(Term::Ext(v.split([';', ',']).filter(|e| !e.is_empty()).map(|e| e.trim_start_matches('.').as_bytes().to_vec()).collect()));
    }
    if let Some(v) = tok.strip_prefix("regex:") {
        let (path, pat) = match v.strip_prefix("path:") {
            Some(p) => (true, p),
            None => (false, v),
        };
        let re = RegexBuilder::new(pat).case_insensitive(true).build().map_err(|e| format!("regex: {e}"))?;
        return Ok(Term::Re(re, path));
    }
    if let Some(v) = lower.strip_prefix("path:") {
        return Ok(Term::Sub(v.as_bytes().to_vec(), true));
    }
    match lower.as_str() {
        "file:" | "files:" => return Ok(Term::Dir(false)),
        "folder:" | "folders:" => return Ok(Term::Dir(true)),
        _ => {}
    }
    let group = |k: &[FileKind]| Ok(Term::Kind(k.to_vec()));
    match lower.as_str() {
        "pic:" | "image:" => return group(&[FileKind::Image]),
        "video:" => return group(&[FileKind::Video]),
        "audio:" => return group(&[FileKind::Audio]),
        "doc:" => return group(&[FileKind::Document, FileKind::Pdf, FileKind::Text]),
        "zip:" | "archive:" => return group(&[FileKind::Archive]),
        "exe:" => return group(&[FileKind::Executable]),
        "code:" => return group(&[FileKind::Code]),
        _ => {}
    }
    if let Some(v) = lower.strip_prefix('~') {
        return Ok(Term::Fuzzy(v.as_bytes().to_vec()));
    }
    let in_path = lower.contains('\\');
    // "*.mp4" is by far the most common wildcard: take the fast extension path.
    if let Some(ext) = lower.strip_prefix("*.") {
        if !ext.is_empty() && !ext.contains(['*', '?', '.', '\\']) {
            return Ok(Term::Ext(vec![ext.as_bytes().to_vec()]));
        }
    }
    if lower.contains('*') || lower.contains('?') {
        let mut re = String::from("^");
        for c in lower.chars() {
            match c {
                '*' => re.push_str(".*"),
                '?' => re.push('.'),
                c => re.push_str(&regex::escape(&c.to_string())),
            }
        }
        re.push('$');
        let r = RegexBuilder::new(&re).case_insensitive(true).build().map_err(|e| e.to_string())?;
        return Ok(Term::Re(r, in_path));
    }
    Ok(Term::Sub(lower.into_bytes(), in_path))
}

fn tokenize(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let mut quoted = false;
    for c in s.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn split_cmp(v: &str) -> (Cmp, &str) {
    for (p, c) in [(">=", Cmp::Ge), ("<=", Cmp::Le), (">", Cmp::Gt), ("<", Cmp::Lt), ("=", Cmp::Eq)] {
        if let Some(rest) = v.strip_prefix(p) {
            return (c, rest);
        }
    }
    (Cmp::Eq, v)
}

fn parse_bytes(v: &str) -> Result<i64, String> {
    let v = v.trim().to_lowercase();
    let idx = v.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(v.len());
    let (num, unit) = v.split_at(idx);
    let n: f64 = num.parse().map_err(|_| format!("bad size: {v}"))?;
    let mul = match unit {
        "" | "b" => 1.0,
        "k" | "kb" => 1024.0,
        "m" | "mb" => 1024f64.powi(2),
        "g" | "gb" => 1024f64.powi(3),
        "t" | "tb" => 1024f64.powi(4),
        _ => return Err(format!("bad size unit: {unit}")),
    };
    Ok((n * mul) as i64)
}

pub(crate) fn parse_size(v: &str) -> Result<(Cmp, i64), String> {
    const K: i64 = 1024;
    Ok(match v.to_lowercase().as_str() {
        "empty" => (Cmp::Eq, 0),
        "tiny" => (Cmp::Range(16 * K), 1),
        "small" => (Cmp::Range(K * K), 16 * K + 1),
        "medium" => (Cmp::Range(128 * K * K), K * K + 1),
        "large" => (Cmp::Range(K * K * K), 128 * K * K + 1),
        "huge" => (Cmp::Gt, K * K * K),
        s => match s.split_once("..") {
            Some((a, b)) => (Cmp::Range(parse_bytes(b)?), parse_bytes(a)?),
            None => {
                let (c, rest) = split_cmp(s);
                (c, parse_bytes(rest)?)
            }
        },
    })
}

const DAY: i64 = 86_400_000;

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub(crate) fn parse_date(v: &str, now: i64, tz: i64) -> Result<(Cmp, i64), String> {
    // Local midnight today, in UTC ms.
    let today = (now + tz).div_euclid(DAY) * DAY - tz;
    let lower = v.to_lowercase();
    let (cmp, rest) = split_cmp(&lower);
    let day = |start: i64| Ok((Cmp::Range(start + DAY - 1), start));
    match rest {
        "today" => day(today),
        "yesterday" => day(today - DAY),
        "week" | "thisweek" => Ok((Cmp::Ge, today - 6 * DAY)),
        "month" | "thismonth" => Ok((Cmp::Ge, today - 29 * DAY)),
        "year" | "thisyear" => Ok((Cmp::Ge, today - 364 * DAY)),
        s => {
            let p: Vec<i64> = s.split(['-', '/', '.']).map(|x| x.parse::<i64>()).collect::<Result<_, _>>().map_err(|_| format!("bad date: {s} (use YYYY-MM-DD)"))?;
            let (y, m, d) = match p[..] {
                [y, m, d] => (y, m, d),
                [y, m] => (y, m, 1),
                [y] => (y, 1, 1),
                _ => return Err(format!("bad date: {s}")),
            };
            if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
                return Err(format!("bad date: {s}"));
            }
            let start = days_from_civil(y, m, d) * DAY - tz;
            match cmp {
                Cmp::Eq => day(start),
                Cmp::Gt => Ok((Cmp::Ge, start + DAY)),
                Cmp::Le => Ok((Cmp::Lt, start + DAY)),
                c => Ok((c, start)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;

    fn hits(q: &str) -> Vec<String> {
        let ix = sample();
        let q = Query::parse(q, 0, 0).unwrap();
        (1..ix.nodes.len() as u32).filter(|&i| q.matches(&ix, i)).map(|i| ix.name(i).to_string()).collect()
    }

    #[test]
    fn syntax() {
        assert_eq!(hits("report"), ["Report Final.docx", "report.md"]);
        assert_eq!(hits("REPORT final"), ["Report Final.docx"]);
        assert_eq!(hits("\"report final\""), ["Report Final.docx"]);
        assert_eq!(hits("*.jpg"), ["photo.JPG"]);
        assert_eq!(hits("ext:md;rs"), ["main.rs", "report.md"]);
        assert_eq!(hits("folder: e"), ["Users", "Me", "projects"]);
        assert_eq!(hits("report !md"), ["Report Final.docx"]);
        assert_eq!(hits("jpg|png"), ["photo.JPG", "Ảnh Đẹp.png"]);
        assert_eq!(hits("ảnh đẹp"), ["Ảnh Đẹp.png"]);
        assert_eq!(hits("projects\\ main"), ["main.rs"]);
        assert_eq!(hits("path:me\\proj file:"), ["main.rs", "report.md"]);
        assert_eq!(hits("~mnrs"), ["main.rs"]);
        assert_eq!(hits("regex:^r.*\\.md$"), ["report.md"]);
        assert_eq!(hits("pic:"), ["photo.JPG", "Ảnh Đẹp.png"]);
        assert!(Query::parse("regex:(", 0, 0).is_err());
    }

    #[test]
    fn ranking() {
        let q = Query::parse("report", 0, 0).unwrap();
        assert!(q.score(b"report.md") < q.score(b"report final.docx"));
        assert!(q.score(b"report final.docx") < q.score(b"my report.txt"));
        assert!(q.score(b"my report.txt") < q.score(b"myreport.txt"));
    }

    #[test]
    fn sizes_and_dates() {
        assert_eq!(parse_size(">1gb").unwrap(), (Cmp::Gt, 1 << 30));
        assert_eq!(parse_size("1kb..2kb").unwrap(), (Cmp::Range(2048), 1024));
        assert_eq!(parse_size("1.5m").unwrap(), (Cmp::Eq, 1_572_864));
        assert!(parse_size("10zz").is_err());
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(days_from_civil(2024, 3, 1), 19783);
        let now = days_from_civil(2024, 5, 10) * DAY + 3_600_000; // 01:00 UTC
        let (c, start) = parse_date("today", now, 7 * 3_600_000).unwrap(); // UTC+7
        assert_eq!(start, days_from_civil(2024, 5, 10) * DAY - 7 * 3_600_000);
        assert!(c.test(now, start));
        let (c, x) = parse_date(">2024-01-01", now, 0).unwrap();
        assert!(c.test(days_from_civil(2024, 1, 2) * DAY, x) && !c.test(days_from_civil(2024, 1, 1) * DAY + 5, x));
    }
}
