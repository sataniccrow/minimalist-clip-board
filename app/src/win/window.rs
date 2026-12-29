use super::hwnd;
use minimalist_clip_board_core::menu::place;
use windows::core::{w, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq)]
pub enum At {
    Cursor,
    Center,
}

/// Mostra la finestra e le dà il focus. `size` è in punti, indipendente dalla scala.
pub fn show(window: isize, size: (f32, f32), at: At) {
    let win = hwnd(window);
    unsafe {
        let mut c = POINT::default();
        let _ = GetCursorPos(&mut c);
        let monitor = MonitorFromPoint(c, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        let px = |v: f32| (v * dpi as f32 / 96.0).round() as i32;
        let a = info.rcWork;
        let (w, h) = (px(size.0).min(a.right - a.left), px(size.1).min(a.bottom - a.top));
        let wanted = match at {
            At::Cursor => (c.x, c.y),
            At::Center => ((a.left + a.right - w) / 2, (a.top + a.bottom - h) / 2),
        };
        let (x, y) = place(wanted, (w, h), (a.left, a.top, a.right, a.bottom));
        let order = if at == At::Cursor { HWND_TOPMOST } else { HWND_NOTOPMOST };
        // Due volte: passando a un monitor con scala diversa la finestra si ridimensiona da sola.
        for _ in 0..2 {
            let _ = SetWindowPos(win, Some(order), x, y, w, h, SWP_NOACTIVATE);
        }
        let _ = ShowWindow(win, SW_SHOW);
        let _ = SetForegroundWindow(win);
        // winit scarta un movimento verso l'ultima posizione nota: senza questo, dopo
        // una riapertura il clic nello stesso identico punto andrebbe perso.
        let _ = PostMessageW(Some(win), WM_MOUSEMOVE, WPARAM(0), LPARAM(1 << 16 | 1));
    }
}

pub fn hide(window: isize) {
    unsafe {
        let _ = ShowWindow(hwnd(window), SW_HIDE);
    }
}

/// Da chiamare prima di nascondere il menu, finché il focus è nostro:
/// altrimenti Windows sceglie da solo la finestra successiva.
pub fn restore_focus(target: isize) {
    if target != 0 {
        unsafe {
            let _ = SetForegroundWindow(hwnd(target));
        }
    }
}

pub fn message(text: &str) {
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), w!("Minimalist Clip Board"), MB_OK | MB_SETFOREGROUND);
    }
}
