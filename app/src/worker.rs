//! Everything that writes to the history or can be slow, away from the window's thread.
use crate::app::{log, now_ms, Shared};
use crate::i18n::tr;
use crate::win::{Service, Windows};
use minimalist_clip_board_core::{Controller, ItemId, Outcome, Settings, Target};
use std::error::Error;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::Arc;
use std::time::Duration;

pub enum Cmd {
    ClipboardChanged,
    Choose { id: ItemId, plain: bool, target: Option<Target> },
    Pin(ItemId, bool),
    Delete(ItemId),
    /// Everything except pinned items.
    Clear,
    /// Everything, pinned items and the Windows clipboard included.
    ClearAll,
    Settings(Box<Settings>),
}

pub fn run(mut c: Controller<Windows>, rx: Receiver<Cmd>, shared: Arc<Shared>, service: Service) {
    let check = |c: &mut Controller<Windows>| match c.tick(now_ms()) {
        Ok(changed) => changed,
        Err(e) => {
            log(&format!("cleanup: {e}"));
            false
        }
    };
    check(&mut c);
    loop {
        let mut changed = match rx.recv_timeout(Duration::from_secs(3600)) {
            Ok(cmd) => handle(&mut c, cmd, &service).unwrap_or_else(|e| {
                log(&format!("error: {e}"));
                true
            }),
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        // After every command too: someone who copies often would never let the wait time out.
        changed |= check(&mut c);
        if changed {
            shared.history_changed();
        }
    }
}

fn handle(c: &mut Controller<Windows>, cmd: Cmd, service: &Service) -> Result<bool, Box<dyn Error>> {
    match cmd {
        Cmd::ClipboardChanged => return c.on_clipboard_change(now_ms()),
        Cmd::Choose { id, plain, target } => match c.choose(id, plain, target, now_ms()) {
            Ok(Outcome::Pasted) => {}
            Ok(Outcome::LeftOnClipboard(None)) => service.notify(tr(
                "The item is on the clipboard: press Ctrl+V where you want to paste it.",
                "L'elemento è negli appunti: premi Ctrl+V dove vuoi incollarlo.",
            )),
            Ok(Outcome::LeftOnClipboard(Some(e))) => {
                log(&format!("paste failed: {e:?}"));
                service.notify(tr(
                    "Could not paste into this program. The item is on the clipboard: press Ctrl+V.",
                    "Non riesco a incollare in questo programma. L'elemento è negli appunti: premi Ctrl+V.",
                ));
            }
            Ok(Outcome::Missing) => service.notify(tr("The file is no longer available.", "Il file non è più disponibile.")),
            Err(e) => {
                service.notify(tr(
                    "The clipboard cannot be used right now. Try again.",
                    "Non riesco a usare gli appunti in questo momento. Riprova.",
                ));
                return Err(e);
            }
        },
        Cmd::Pin(id, on) => c.store_mut().set_pinned(id, on)?,
        Cmd::Delete(id) => told(service, c.store_mut().delete(id))?,
        Cmd::Clear => told(service, c.store_mut().clear())?,
        Cmd::ClearAll => {
            let cleared = c.store_mut().clear_all();
            crate::app::remove_damaged_history();
            if let Err(e) = crate::win::empty_clipboard(service) {
                log(&format!("clipboard not emptied: {e}"));
                service.notify(tr(
                    "The last item you copied is still on the Windows clipboard.",
                    "L'ultimo elemento copiato è ancora negli appunti di Windows.",
                ));
            }
            told(service, cleared)?;
        }
        Cmd::Settings(s) => {
            c.settings = *s;
            let max = c.settings.max_items;
            c.store_mut().enforce_count(max)?;
            let s = c.settings.clone();
            if s.cleanup_every_days.is_some() {
                c.store_mut().cleanup(&s, now_ms())?;
            }
        }
    }
    Ok(true)
}

/// A failed deletion must be reported: whoever asked for it believes the data is gone.
fn told<T, E>(service: &Service, r: Result<T, E>) -> Result<T, E> {
    if r.is_err() {
        service.notify(tr("Could not delete. Try again.", "Non sono riuscito a eliminare. Riprova."));
    }
    r
}
