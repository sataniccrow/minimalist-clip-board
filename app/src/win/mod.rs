//! Everything specific to Windows.
mod clipboard;
mod paste;
mod service;
mod window;

pub use service::{foreground_target, quit, Event, Service};
pub use window::{hide, message, restore_focus, show, At};

use minimalist_clip_board_core::{Content, PasteError, Platform, Read, Target};
use std::io;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Registry::*;

pub fn hwnd(v: isize) -> HWND {
    HWND(v as *mut _)
}

pub struct Windows {
    /// Hidden window of the service, owner of what we write to the clipboard.
    pub owner: isize,
}

impl Platform for Windows {
    fn read(&self, max_bytes: u64) -> io::Result<Read> {
        clipboard::read(hwnd(self.owner), max_bytes)
    }
    fn write(&self, c: &Content) -> io::Result<()> {
        clipboard::write(hwnd(self.owner), c)?;
        let ms = clipboard::wait_settled(c);
        crate::app::log(&format!("wrote {} wait={ms}ms", match c {
            Content::Text { .. } => "text",
            Content::Image { .. } => "image",
            Content::Files(_) => "file",
        }));
        Ok(())
    }
    fn source_app(&self) -> Option<String> {
        clipboard::source_app()
    }
    fn paste_into(&self, t: Target) -> Result<(), PasteError> {
        paste::paste_into(hwnd(t.0))
    }
}

pub fn empty_clipboard(service: &Service) -> io::Result<()> {
    clipboard::empty(hwnd(service.window))
}

pub fn set_autostart(on: bool) -> io::Result<()> {
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = w!("GestoreAppunti");
    let r = unsafe {
        if on {
            let cmd = HSTRING::from(format!("\"{}\"", std::env::current_exe()?.display()));
            let bytes = (cmd.len() + 1) * 2;
            RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, Some(cmd.as_ptr() as _), bytes as u32)
        } else {
            let r = RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name);
            if r.0 == 2 { return Ok(()) } // it was not there
            r
        }
    };
    if r.0 == 0 { Ok(()) } else { Err(io::Error::from_raw_os_error(r.0 as i32)) }
}
