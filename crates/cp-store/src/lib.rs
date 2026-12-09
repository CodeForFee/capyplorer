//! Small local database. Values the UI owns (settings, session) are stored as
//! opaque JSON strings under a key; tags/bookmarks/recent are real tables.

use cp_core::{Error, Result};
use parking_lot::Mutex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

pub struct Store(Mutex<Connection>);

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Bookmark {
    pub path: String,
    pub name: String,
}

fn e(err: rusqlite::Error) -> Error {
    Error::Other(err.to_string())
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        Self::init(Connection::open(path).map_err(e)?)
    }

    pub fn memory() -> Result<Self> {
        Self::init(Connection::open_in_memory().map_err(e)?)
    }

    fn init(c: Connection) -> Result<Self> {
        c.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL;
             CREATE TABLE IF NOT EXISTS kv(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS bookmarks(path TEXT PRIMARY KEY COLLATE NOCASE, name TEXT NOT NULL, pos INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS tags(path TEXT PRIMARY KEY COLLATE NOCASE, color TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS recent(path TEXT PRIMARY KEY COLLATE NOCASE, ts INTEGER NOT NULL);",
        )
        .map_err(e)?;
        Ok(Store(Mutex::new(c)))
    }

    pub fn get(&self, key: &str) -> Result<Option<String>> {
        self.0.lock().query_row("SELECT value FROM kv WHERE key=?1", [key], |r| r.get(0)).optional().map_err(e)
    }

    pub fn set(&self, key: &str, value: &str) -> Result<()> {
        self.0.lock().execute("INSERT INTO kv(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value", [key, value]).map_err(e)?;
        Ok(())
    }

    pub fn bookmarks(&self) -> Result<Vec<Bookmark>> {
        let c = self.0.lock();
        let mut s = c.prepare("SELECT path, name FROM bookmarks ORDER BY pos").map_err(e)?;
        let rows = s.query_map([], |r| Ok(Bookmark { path: r.get(0)?, name: r.get(1)? })).map_err(e)?;
        rows.collect::<std::result::Result<_, _>>().map_err(e)
    }

    pub fn add_bookmark(&self, path: &str, name: &str) -> Result<()> {
        let c = self.0.lock();
        c.execute(
            "INSERT INTO bookmarks(path,name,pos) VALUES(?1,?2,(SELECT COALESCE(MAX(pos),0)+1 FROM bookmarks))
             ON CONFLICT(path) DO UPDATE SET name=excluded.name",
            params![path, name],
        )
        .map_err(e)?;
        Ok(())
    }

    pub fn remove_bookmark(&self, path: &str) -> Result<()> {
        self.0.lock().execute("DELETE FROM bookmarks WHERE path=?1", [path]).map_err(e)?;
        Ok(())
    }

    /// Persist a drag-reordered list.
    pub fn reorder_bookmarks(&self, paths: &[String]) -> Result<()> {
        let mut c = self.0.lock();
        let tx = c.transaction().map_err(e)?;
        for (i, p) in paths.iter().enumerate() {
            tx.execute("UPDATE bookmarks SET pos=?1 WHERE path=?2", params![i as i64, p]).map_err(e)?;
        }
        tx.commit().map_err(e)
    }

    /// Color tags for the given paths (only tagged ones are returned).
    pub fn tags_for(&self, paths: &[String]) -> Result<HashMap<String, String>> {
        let c = self.0.lock();
        let mut s = c.prepare_cached("SELECT color FROM tags WHERE path=?1").map_err(e)?;
        let mut out = HashMap::new();
        for p in paths {
            if let Some(color) = s.query_row([p], |r| r.get::<_, String>(0)).optional().map_err(e)? {
                out.insert(p.clone(), color);
            }
        }
        Ok(out)
    }

    /// All tags under a folder (one query per listing instead of one per file).
    pub fn tags_in(&self, dir: &str) -> Result<HashMap<String, String>> {
        let c = self.0.lock();
        let prefix = format!("{}\\", dir.trim_end_matches('\\'));
        let mut s = c.prepare_cached("SELECT path, color FROM tags WHERE path LIKE ?1 ESCAPE '^'").map_err(e)?;
        let pat = format!("{}%", prefix.replace('^', "^^").replace('%', "^%").replace('_', "^_"));
        let rows = s.query_map([pat], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))).map_err(e)?;
        let mut out = HashMap::new();
        for row in rows {
            let (p, color) = row.map_err(e)?;
            // direct children only
            if !p[prefix.len()..].contains('\\') {
                out.insert(p, color);
            }
        }
        Ok(out)
    }

    pub fn set_tag(&self, paths: &[String], color: Option<&str>) -> Result<()> {
        let mut c = self.0.lock();
        let tx = c.transaction().map_err(e)?;
        for p in paths {
            match color {
                Some(col) => tx.execute("INSERT INTO tags(path,color) VALUES(?1,?2) ON CONFLICT(path) DO UPDATE SET color=excluded.color", params![p, col]),
                None => tx.execute("DELETE FROM tags WHERE path=?1", [p]),
            }
            .map_err(e)?;
        }
        tx.commit().map_err(e)
    }

    pub fn tagged(&self, color: &str) -> Result<Vec<String>> {
        let c = self.0.lock();
        let mut s = c.prepare("SELECT path FROM tags WHERE color=?1 ORDER BY path").map_err(e)?;
        let rows = s.query_map([color], |r| r.get(0)).map_err(e)?;
        rows.collect::<std::result::Result<_, _>>().map_err(e)
    }

    pub fn touch_recent(&self, path: &str) -> Result<()> {
        let c = self.0.lock();
        c.execute("INSERT INTO recent(path,ts) VALUES(?1,?2) ON CONFLICT(path) DO UPDATE SET ts=excluded.ts", params![path, now_ms()]).map_err(e)?;
        c.execute("DELETE FROM recent WHERE path NOT IN (SELECT path FROM recent ORDER BY ts DESC LIMIT 50)", []).map_err(e)?;
        Ok(())
    }

    pub fn recent(&self, limit: usize) -> Result<Vec<String>> {
        let c = self.0.lock();
        let mut s = c.prepare("SELECT path FROM recent ORDER BY ts DESC LIMIT ?1").map_err(e)?;
        let rows = s.query_map([limit as i64], |r| r.get(0)).map_err(e)?;
        rows.collect::<std::result::Result<_, _>>().map_err(e)
    }

    /// Keep tags/bookmarks/recent attached after our own rename or move,
    /// including everything under a moved folder.
    pub fn path_moved(&self, from: &str, to: &str) -> Result<()> {
        let mut c = self.0.lock();
        let tx = c.transaction().map_err(e)?;
        for table in ["tags", "bookmarks", "recent"] {
            tx.execute(&format!("UPDATE OR REPLACE {table} SET path=?2 WHERE path=?1"), params![from, to]).map_err(e)?;
            let n = from.chars().count() as i64;
            tx.execute(
                &format!("UPDATE OR REPLACE {table} SET path=?2 || substr(path, ?3) WHERE lower(substr(path,1,?3)) = lower(?1 || '\\')"),
                params![from, to, n + 1],
            )
            .map_err(e)?;
        }
        tx.commit().map_err(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything() {
        let s = Store::memory().unwrap();
        s.set("settings", r#"{"theme":"dark"}"#).unwrap();
        assert_eq!(s.get("settings").unwrap().as_deref(), Some(r#"{"theme":"dark"}"#));
        assert_eq!(s.get("nope").unwrap(), None);

        s.add_bookmark(r"C:\a", "A").unwrap();
        s.add_bookmark(r"C:\b", "B").unwrap();
        s.reorder_bookmarks(&[r"C:\b".into(), r"C:\a".into()]).unwrap();
        assert_eq!(s.bookmarks().unwrap()[0].name, "B");

        s.set_tag(&[r"C:\dir\x.txt".into(), r"C:\dir\sub\y.txt".into()], Some("red")).unwrap();
        let t = s.tags_in(r"C:\DIR").unwrap();
        assert_eq!(t.len(), 1, "only direct children, case-insensitive");
        s.path_moved(r"C:\dir", r"D:\moved").unwrap();
        assert_eq!(s.tagged("red").unwrap(), [r"D:\moved\sub\y.txt", r"D:\moved\x.txt"]);
        s.set_tag(&[r"D:\moved\x.txt".into()], None).unwrap();
        assert_eq!(s.tagged("red").unwrap().len(), 1);

        s.touch_recent(r"C:\one").unwrap();
        s.touch_recent(r"C:\two").unwrap();
        assert_eq!(s.recent(1).unwrap().len(), 1);
    }
}
