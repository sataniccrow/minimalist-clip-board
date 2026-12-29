use crate::Content;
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
        write!(f, "errore nella cronologia: {}", self.0)
    }
}
impl StoreError {
    /// Il file è rovinato, a differenza di disco pieno, permessi o file occupato.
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
        // auto_vacuum va impostato prima di creare le tabelle: senza, il file non si riduce mai.
        // secure_delete azzera sul disco ciò che si elimina.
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
        // Un file rovinato solo in parte si apre lo stesso: meglio accorgersene subito.
        let check: String = db.query_row("PRAGMA quick_check(1)", [], |r| r.get(0))?;
        if check != "ok" {
            let code = rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_CORRUPT);
            return Err(rusqlite::Error::SqliteFailure(code, Some(check)).into());
        }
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
        // Un solo comando: l'elemento c'è per intero o non c'è, anche se il PC si spegne.
        let id = self.db.query_row(
            "INSERT INTO items(hash,pos,used_ms,size,label,kind,paths,search,plain,html,rtf,png,width,height)
             VALUES(?1,(SELECT COALESCE(MAX(pos),0)+1 FROM items),?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT(hash) DO UPDATE SET pos=excluded.pos, used_ms=excluded.used_ms, size=excluded.size,
                kind=excluded.kind, html=excluded.html, rtf=excluded.rtf
             RETURNING id",
            params![
                &c.hash()[..], now_ms, c.size() as i64, c.label(), c.kind(), paths, c.search_text(),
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

    pub fn list(&self, query: &str) -> Result<Vec<Summary>, StoreError> {
        let mut q = self.db.prepare_cached(
            "SELECT id,label,kind,pinned,paths FROM items
             WHERE ?1='' OR instr(search,?1)>0 ORDER BY pos DESC",
        )?;
        let rows = q.query_map([query.to_lowercase()], |r| {
            Ok(Summary {
                id: ItemId(r.get(0)?),
                label: r.get(1)?,
                kind: r.get(2)?,
                pinned: r.get(3)?,
                paths: decode_paths(r.get(4)?),
            })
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

    /// Svuota la cronologia, tranne gli elementi fissati.
    pub fn clear(&mut self) -> Result<(), StoreError> {
        self.db.execute("DELETE FROM items WHERE pinned=0", [])?;
        self.shrink()
    }

    /// Elimina tutto, elementi fissati compresi.
    pub fn clear_all(&mut self) -> Result<(), StoreError> {
        self.db.execute("DELETE FROM items", [])?;
        self.shrink()
    }

    pub fn is_intact(&self) -> Result<bool, StoreError> {
        let r: String = self.db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        Ok(r == "ok")
    }

    /// Restituisce al disco lo spazio liberato. Svuota anche il file `-wal`, dove
    /// altrimenti resterebbe leggibile ciò che è stato eliminato.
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
    serde_json::to_string(&v).expect("un elenco di stringhe è sempre serializzabile")
}

fn decode_paths(s: Option<String>) -> Vec<PathBuf> {
    s.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
