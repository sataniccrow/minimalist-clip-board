use crate::{Settings, Store, StoreError};
use rusqlite::{params, OptionalExtension};

const DAY_MS: i64 = 86_400_000;

/// Un'ultima pulizia "nel futuro" significa che l'orologio era sbagliato:
/// si riparte subito, altrimenti la pulizia resterebbe ferma fino a quella data.
pub fn cleanup_due(last_ms: Option<i64>, now_ms: i64, every_days: Option<u32>) -> bool {
    let Some(days) = every_days else { return false };
    match last_ms {
        None => true,
        Some(last) => last > now_ms || now_ms - last >= days as i64 * DAY_MS,
    }
}

impl Store {
    /// Applica il numero massimo. Gli elementi fissati non contano e non si toccano.
    pub fn enforce_count(&mut self, max: u32) -> Result<u32, StoreError> {
        let n = self.db.execute(
            "DELETE FROM items WHERE id IN
             (SELECT id FROM items WHERE pinned=0 ORDER BY pos DESC LIMIT -1 OFFSET ?1)",
            [max],
        )?;
        if n > 0 {
            self.shrink()?;
        }
        Ok(n as u32)
    }

    /// Elimina gli elementi scaduti, poi i più vecchi finché il totale rientra nel limite.
    pub fn cleanup(&mut self, s: &Settings, now_ms: i64) -> Result<u32, StoreError> {
        let tx = self.db.transaction()?;
        let expired = tx.execute(
            "DELETE FROM items WHERE pinned=0 AND ?1-used_ms>?2",
            params![now_ms, s.max_age_days as i64 * DAY_MS],
        )?;
        let over = tx.execute(
            "DELETE FROM items WHERE id IN (SELECT id FROM
             (SELECT id, SUM(size) OVER (ORDER BY pos DESC) AS total FROM items WHERE pinned=0)
             WHERE total>?1)",
            [s.max_total_mb as i64 * 1024 * 1024],
        )?;
        tx.execute("INSERT OR REPLACE INTO meta VALUES('last_cleanup',?1)", [now_ms])?;
        tx.commit()?;
        self.shrink()?;
        Ok((expired + over) as u32)
    }

    pub fn last_cleanup(&self) -> Result<Option<i64>, StoreError> {
        Ok(self
            .db
            .query_row("SELECT value FROM meta WHERE key='last_cleanup'", [], |r| r.get(0))
            .optional()?)
    }
}
