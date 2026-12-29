use crate::content::{files_kind, files_label, image_label, FOLDER, FOLDER_BEFORE};
use crate::{Content, Lang};
use rusqlite::{params, Connection, OptionalExtension, Row};
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ItemId(pub i64);

#[derive(Clone, Debug)]
pub struct Summary {
    pub id: ItemId,
    pub label: String,
    pub kind: String,
    pub pinned: bool,
    pub paths: Vec<PathBuf>,
}

#[derive(Debug)]
pub struct StoreError(rusqlite::Error);

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "history error: {}", self.0)
    }
}
impl StoreError {
    /// The file is damaged, as opposed to a full disk, permissions or a busy file.
    pub fn is_corrupt(&self) -> bool {
        use rusqlite::ErrorCode::{DatabaseCorrupt, NotADatabase};
        matches!(self.0.sqlite_error_code(), Some(DatabaseCorrupt | NotADatabase))
    }
}
impl std::error::Error for StoreError {}
impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> Self {
        StoreError(e)
    }
}

pub struct Store {
    pub(crate) db: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Store, StoreError> {
        let db = Connection::open(path)?;
        db.busy_timeout(std::time::Duration::from_secs(2))?;
        // auto_vacuum must be set before creating the tables: without it the file never shrinks.
        // secure_delete overwrites deleted data on disk with zeros.
        db.execute_batch(
            "PRAGMA auto_vacuum=INCREMENTAL;
             PRAGMA journal_mode=WAL;
             PRAGMA synchronous=FULL;
             PRAGMA secure_delete=ON;
             CREATE TABLE IF NOT EXISTS items(
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                hash BLOB NOT NULL UNIQUE,
                pos INTEGER NOT NULL,
                used_ms INTEGER NOT NULL,
                pinned INTEGER NOT NULL DEFAULT 0,
                size INTEGER NOT NULL,
                label TEXT NOT NULL,
                kind TEXT NOT NULL,
                paths TEXT,
                search TEXT NOT NULL,
                plain TEXT, html TEXT, rtf BLOB,
                png BLOB, width INTEGER, height INTEGER);
             CREATE INDEX IF NOT EXISTS items_pos ON items(pos);
             CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value INTEGER NOT NULL);",
        )?;
        // A partly damaged file still opens: better to notice right away.
        let check: String = db.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
        if check != "ok" {
            let code = rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT);
            return Err(rusqlite::Error::SqliteFailure(code, Some(check)).into());
        }
        // Images saved by earlier versions could only be searched in Italian.
        db.execute(
            "UPDATE items SET search='image, '||width||'×'||height||char(10)||search
             WHERE width IS NOT NULL AND instr(search,'image, ')=0",
            [],
        )?;
        Ok(Store { db })
    }

    pub fn record(&mut self, c: &Content, now_ms: i64) -> Result<ItemId, StoreError> {
        let (mut plain, mut html, mut rtf) = (None, None, None);
        let (mut png, mut width, mut height, mut paths) = (None, None, None, None);
        match c {
            Content::Text { plain: p, html: h, rtf: r } => (plain, html, rtf) = (Some(p), h.as_ref(), r.as_ref()),
            Content::Image { png: b, width: w, height: h } => (png, width, height) = (Some(b), Some(w), Some(h)),
            Content::Files(f) => paths = Some(encode_paths(f)),
        }
        // A single statement: the item is there in full or not at all, even if the PC loses power.
        let id = self.db.query_row(
            "INSERT INTO items(hash,pos,used_ms,size,label,kind,paths,search,plain,html,rtf,png,width,height)
             VALUES(?1,(SELECT COALESCE(MAX(pos),0)+1 FROM items),?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT(hash) DO UPDATE SET pos=excluded.pos, used_ms=excluded.used_ms, size=excluded.size,
                kind=excluded.kind, html=excluded.html, rtf=excluded.rtf
             RETURNING id",
            params![
                &c.hash()[..], now_ms, c.size() as i64, c.label(), c.stored_kind(), paths, c.search_text(),
                plain, html, rtf, png, width, height
            ],
            |r| r.get(0),
        )?;
        Ok(ItemId(id))
    }

    pub fn promote(&mut self, id: ItemId, now_ms: i64) -> Result<(), StoreError> {
        self.db.execute(
            "UPDATE items SET pos=(SELECT MAX(pos)+1 FROM items), used_ms=?2 WHERE id=?1",
            params![id.0, now_ms],
        )?;
        Ok(())
    }

    pub fn list(&self, query: &str, lang: Lang) -> Result<Vec<Summary>, StoreError> {
        let mut q = self.db.prepare_cached(
            "SELECT id,label,kind,pinned,paths,width,height FROM items
             WHERE ?1='' OR instr(search,?1)>0 ORDER BY pos DESC",
        )?;
        let rows = q.query_map([query.to_lowercase()], |r| {
            let (mut label, stored_kind): (String, String) = (r.get(1)?, r.get(2)?);
            let paths = decode_paths(r.get(4)?);
            let mut kind = String::new();
            // Built here and not when saving, so changing language also applies to older items.
            if let Some(width) = r.get(5)? {
                label = image_label(width, r.get(6)?, lang);
                kind = lang.pick("Image", "Immagine").into();
            } else if !paths.is_empty() {
                label = files_label(&paths, lang);
                kind = files_kind(&paths, [FOLDER, FOLDER_BEFORE].contains(&&*stored_kind), lang);
            } else if label.is_empty() {
                label = lang.pick("(blank)", "(spazi)").into();
            }
            Ok(Summary { id: ItemId(r.get(0)?), label, kind, pinned: r.get(3)?, paths })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn load(&self, id: ItemId) -> Result<Option<Content>, StoreError> {
        let read = |r: &Row| {
            if let Some(p) = r.get::<_, Option<String>>(0)? {
                return Ok(Content::Files(decode_paths(Some(p))));
            }
            if let Some(png) = r.get(4)? {
                return Ok(Content::Image { png, width: r.get(5)?, height: r.get(6)? });
            }
            Ok(Content::Text { plain: r.get(1)?, html: r.get(2)?, rtf: r.get(3)? })
        };
        Ok(self
            .db
            .query_row("SELECT paths,plain,html,rtf,png,width,height FROM items WHERE id=?1", [id.0], read)
            .optional()?)
    }

    pub fn set_pinned(&mut self, id: ItemId, pinned: bool) -> Result<(), StoreError> {
        self.db.execute("UPDATE items SET pinned=?2 WHERE id=?1", params![id.0, pinned])?;
        Ok(())
    }

    pub fn delete(&mut self, id: ItemId) -> Result<(), StoreError> {
        self.db.execute("DELETE FROM items WHERE id=?1", [id.0])?;
        self.shrink()
    }

    /// Clears the history, except pinned items.
    pub fn clear(&mut self) -> Result<(), StoreError> {
        self.db.execute("DELETE FROM items WHERE pinned=0", [])?;
        self.shrink()
    }

    /// Deletes everything, pinned items included.
    pub fn clear_all(&mut self) -> Result<(), StoreError> {
        self.db.execute("DELETE FROM items", [])?;
        self.shrink()
    }

    pub fn is_intact(&self) -> Result<bool, StoreError> {
        let r: String = self.db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        Ok(r == "ok")
    }

    /// Returns freed space to the disk. Also empties the `-wal` file, where
    /// deleted data would otherwise stay readable.
    pub(crate) fn shrink(&self) -> Result<(), StoreError> {
        let mut q = self.db.prepare("PRAGMA incremental_vacuum")?;
        let mut rows = q.query([])?;
        while rows.next()?.is_some() {}
        drop(rows);
        self.db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
        Ok(())
    }
}

fn encode_paths(p: &[PathBuf]) -> String {
    let v: Vec<_> = p.iter().map(|p| p.to_string_lossy()).collect();
    serde_json::to_string(&v).expect("a list of strings can always be serialized")
}

fn decode_paths(s: Option<String>) -> Vec<PathBuf> {
    s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
