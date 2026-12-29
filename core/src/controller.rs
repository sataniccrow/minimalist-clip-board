use crate::{cleanup_due, Content, ItemId, PasteError, Platform, Read, Settings, Store, Target};
use std::error::Error;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Pasted,
    /// Si può incollare a mano. `None` se non c'era un'app a cui tornare.
    LeftOnClipboard(Option<PasteError>),
    /// Un file dell'elemento non c'è più.
    Missing,
}

type Res<T> = Result<T, Box<dyn Error>>;

pub struct Controller<P> {
    store: Store,
    pub settings: Settings,
    platform: P,
}

impl<P: Platform> Controller<P> {
    pub fn new(store: Store, settings: Settings, platform: P) -> Self {
        Controller { store, settings, platform }
    }

    pub fn store(&self) -> &Store {
        &self.store
    }

    pub fn store_mut(&mut self) -> &mut Store {
        &mut self.store
    }

    /// Restituisce `true` se la cronologia è cambiata.
    pub fn on_clipboard_change(&mut self, now_ms: i64) -> Res<bool> {
        if let Some(app) = self.platform.source_app() {
            if self.settings.excluded_apps.iter().any(|e| e.trim().eq_ignore_ascii_case(&app)) {
                return Ok(false);
            }
        }
        match self.platform.read(self.settings.max_item_mb as u64 * 1024 * 1024)? {
            Read::Content(c) => {
                self.store.record(&c, now_ms)?;
                self.store.enforce_count(self.settings.max_items)?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Da chiamare a menu già chiuso.
    pub fn choose(&mut self, id: ItemId, plain: bool, target: Option<Target>, now_ms: i64) -> Res<Outcome> {
        let Some(mut c) = self.store.load(id)? else { return Ok(Outcome::Missing) };
        if let Content::Files(paths) = &c {
            if !all_exist(paths) {
                return Ok(Outcome::Missing);
            }
        }
        if plain {
            c = c.without_styles();
        }
        self.platform.write(&c)?;
        self.store.promote(id, now_ms)?;
        Ok(match target.map(|t| self.platform.paste_into(t)) {
            Some(Ok(())) => Outcome::Pasted,
            Some(Err(e)) => Outcome::LeftOnClipboard(Some(e)),
            None => Outcome::LeftOnClipboard(None),
        })
    }

    /// Esegue la pulizia se è il momento.
    pub fn tick(&mut self, now_ms: i64) -> Res<bool> {
        if !cleanup_due(self.store.last_cleanup()?, now_ms, self.settings.cleanup_every_days) {
            return Ok(false);
        }
        self.store.cleanup(&self.settings, now_ms)?;
        Ok(true)
    }
}

/// Un disco di rete scollegato può bloccare per molti secondi: senza risposta
/// entro 300 ms si presume che i file ci siano.
pub fn all_exist(paths: &[PathBuf]) -> bool {
    let (tx, rx) = mpsc::channel();
    let paths = paths.to_vec();
    std::thread::spawn(move || tx.send(paths.iter().all(|p| p.exists())));
    rx.recv_timeout(Duration::from_millis(300)).unwrap_or(true)
}
