//! History, limits and settings. No dependency on the operating system or the interface.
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
mod lang;
pub mod menu;
mod platform;

pub use controller::{all_exist, Controller, Outcome};
pub use hotkey::Hotkey;
pub use lang::Lang;
pub use platform::{PasteError, Platform, Read, Target};
