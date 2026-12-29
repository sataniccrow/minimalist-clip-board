use crate::Content;
use std::io;

/// Finestra a cui restituire il focus. Il valore ha senso solo per il sistema operativo.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Target(pub isize);

#[derive(Debug, PartialEq, Eq)]
pub enum Read {
    Content(Content),
    /// Segnalato come riservato, per esempio da un gestore di password.
    Sensitive,
    /// Scritto da noi: non va registrato di nuovo.
    Own,
    Unsupported,
    TooLarge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasteError {
    TargetGone,
    Elevated,
    FocusRefused,
}

/// Ciò che cambia da un sistema operativo all'altro.
pub trait Platform {
    fn read(&self, max_bytes: u64) -> io::Result<Read>;
    fn write(&self, c: &Content) -> io::Result<()>;
    /// Nome dell'eseguibile che ha copiato, es. `keepass.exe`.
    fn source_app(&self) -> Option<String>;
    fn paste_into(&self, t: Target) -> Result<(), PasteError>;
}
