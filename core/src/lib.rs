//! Cronologia, limiti e impostazioni. Nessuna dipendenza da sistema operativo o interfaccia.
mod cleanup;
mod content;
mod settings;
mod store;

pub use cleanup::cleanup_due;
pub use content::Content;
pub use settings::Settings;
pub use store::{ItemId, Store, StoreError, Summary};

mod controller;
mod hotkey;
pub mod menu;
mod platform;

pub use controller::{all_exist, Controller, Outcome};
pub use hotkey::Hotkey;
pub use platform::{PasteError, Platform, Read, Target};
