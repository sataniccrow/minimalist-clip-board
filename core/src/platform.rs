use crate::Content;
use std::io;

/// Window to give the focus back to. The value only means something to the operating system.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Target(pub isize);

#[derive(Debug, PartialEq, Eq)]
pub enum Read {
    Content(Content),
    /// Marked as confidential, for example by a password manager.
    Sensitive,
    /// Written by us: must not be recorded again.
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

/// What changes from one operating system to another.
pub trait Platform {
    fn read(&self, max_bytes: u64) -> io::Result<Read>;
    fn write(&self, c: &Content) -> io::Result<()>;
    /// Name of the executable that made the copy, e.g. `keepass.exe`.
    fn source_app(&self) -> Option<String>;
    fn paste_into(&self, t: Target) -> Result<(), PasteError>;
}
