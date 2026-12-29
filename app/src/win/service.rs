//! Hidden window with its own thread: shortcut, clipboard change notifications,
//! icon near the clock, requests from a second copy of the program.
use super::hwnd;
use crate::i18n::tr;
use minimalist_clip_board_core::Hotkey;
use std::cell::Cell;
use std::mem::size_of;
use std::sync::{mpsc, OnceLock};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::AddClipboardFormatListener;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    Clipboard,
    Hotkey,
    Open,
    Settings,
    Clear,
    Quit,
}

type Handler = Box<dyn Fn(Event) + Send + Sync>;
static HANDLER: OnceLock<Handler> = OnceLock::new();

const CLASS: PCWSTR = w!("GestoreAppuntiServizio");
const MSG_TRAY: u32 = WM_APP + 1;
const MSG_HOTKEY: u32 = WM_APP + 2;
const MSG_NOTIFY: u32 = WM_APP + 3;
const MSG_OPEN: u32 = WM_APP + 4;

#[derive(Clone, Copy)]
pub struct Service {
    pub window: isize,
}

impl Service {
    /// If the program is already running, asks it to open the menu.
    pub fn already_running() -> bool {
        unsafe {
            let mutex = CreateMutexW(None, false, w!("Local\\GestoreAppunti"));
            let already = GetLastError() == ERROR_ALREADY_EXISTS;
            std::mem::forget(mutex); // stays ours until the program closes
            if already {
                if let Ok(other) = FindWindowW(CLASS, None) {
                    let mut pid = 0;
                    GetWindowThreadProcessId(other, Some(&mut pid));
                    let _ = AllowSetForegroundWindow(pid);
                    let _ = PostMessageW(Some(other), MSG_OPEN, WPARAM(0), LPARAM(0));
                }
            }
            already
        }
    }

    pub fn start(handler: Handler) -> Option<Service> {
        let _ = HANDLER.set(handler);
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || unsafe { run(tx) });
        rx.recv().ok().map(|window| Service { window })
    }

    /// Activates the shortcut. If it is taken, returns `false` and the previous one stays active.
    pub fn set_hotkey(&self, h: &Hotkey) -> bool {
        let Some(vk) = virtual_key(&h.key) else { return false };
        let mut mods = MOD_NOREPEAT;
        for (on, m) in [(h.ctrl, MOD_CONTROL), (h.alt, MOD_ALT), (h.shift, MOD_SHIFT), (h.win, MOD_WIN)] {
            if on {
                mods |= m;
            }
        }
        // Registration must happen in the window's thread.
        unsafe { SendMessageW(hwnd(self.window), MSG_HOTKEY, Some(WPARAM(mods.0 as usize)), Some(LPARAM(vk as isize))).0 != 0 }
    }

    pub fn notify(&self, text: &str) {
        let text = HSTRING::from(text);
        unsafe {
            SendMessageW(hwnd(self.window), MSG_NOTIFY, None, Some(LPARAM(&text as *const HSTRING as isize)));
        }
    }
}

/// Removes the icon, which would otherwise stay visible until the mouse passes over it.
pub fn quit() {
    if let Ok(win) = unsafe { FindWindowW(CLASS, None) } {
        tray(win, NIM_DELETE, None);
    }
}

fn virtual_key(k: &str) -> Option<u32> {
    Some(match k {
        "Space" => VK_SPACE.0 as u32,
        "Insert" => VK_INSERT.0 as u32,
        _ if k.len() == 1 => k.bytes().next()? as u32, // A-Z and 0-9 match the key code
        _ => VK_F1.0 as u32 + k.strip_prefix('F')?.parse::<u32>().ok()? - 1,
    })
}

unsafe fn run(tx: mpsc::Sender<isize>) {
    let instance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: instance,
        lpszClassName: CLASS,
        ..Default::default()
    });
    // Normal window but never shown: "message-only" ones do not receive TaskbarCreated.
    let Ok(win) = CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, w!("Minimalist Clip Board"), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance), None) else {
        return;
    };
    let _ = AddClipboardFormatListener(win);
    tray(win, NIM_ADD, None);
    let _ = tx.send(win.0 as isize);
    let mut m = MSG::default();
    while GetMessageW(&mut m, None, 0, 0).0 > 0 {
        let _ = TranslateMessage(&m);
        DispatchMessageW(&m);
    }
}

fn tray(win: HWND, action: NOTIFY_ICON_MESSAGE, text: Option<&HSTRING>) {
    let mut d = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: win,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: MSG_TRAY,
        ..Default::default()
    };
    let copy = |to: &mut [u16], from: &[u16]| {
        let n = from.len().min(to.len() - 1);
        to[..n].copy_from_slice(&from[..n]);
    };
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        d.hIcon = LoadIconW(Some(instance), PCWSTR(1 as _)).or_else(|_| LoadIconW(None, IDI_APPLICATION)).unwrap_or_default();
        copy(&mut d.szTip, &HSTRING::from("Minimalist Clip Board"));
        if let Some(t) = text {
            d.uFlags |= NIF_INFO;
            d.dwInfoFlags = NIIF_USER;
            copy(&mut d.szInfoTitle, &HSTRING::from("Minimalist Clip Board"));
            copy(&mut d.szInfo, t);
        }
        let _ = Shell_NotifyIconW(action, &d);
    }
}

fn emit(e: Event) {
    if let Some(h) = HANDLER.get() {
        h(e);
    }
}

fn tray_menu(win: HWND) {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        for (id, text) in [
            (1, tr("Open", "Apri")),
            (2, tr("Settings", "Impostazioni")),
            (3, tr("Clear history…", "Svuota cronologia…")),
            (0, ""),
            (4, tr("Exit", "Esci")),
        ] {
            let kind = if id == 0 { MF_SEPARATOR } else { MF_STRING };
            let _ = AppendMenuW(m, kind, id, &HSTRING::from(text));
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        // Without this the menu would stay open when clicking elsewhere.
        let _ = SetForegroundWindow(win);
        let id = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, p.x, p.y, None, win, None).0;
        let _ = DestroyMenu(m);
        match id {
            1 => emit(Event::Open),
            2 => emit(Event::Settings),
            3 => {
                let q = HSTRING::from(tr(
                    "Delete the whole history?\n\nPinned items are kept. This cannot be undone.",
                    "Vuoi eliminare tutta la cronologia?\n\nGli elementi fissati restano. L'operazione non si può annullare.",
                ));
                if MessageBoxW(Some(win), &q, w!("Minimalist Clip Board"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES {
                    emit(Event::Clear);
                }
            }
            4 => emit(Event::Quit),
            _ => {}
        }
    }
}

unsafe extern "system" fn proc(win: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    thread_local! {
        static ACTIVE: Cell<Option<(i32, usize, isize)>> = const { Cell::new(None) };
        static TASKBAR: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    }
    match msg {
        WM_CLIPBOARDUPDATE => emit(Event::Clipboard),
        WM_HOTKEY => emit(Event::Hotkey),
        MSG_OPEN => emit(Event::Open),
        MSG_TRAY => match l.0 as u32 {
            WM_LBUTTONUP => emit(Event::Open),
            WM_RBUTTONUP => tray_menu(win),
            _ => {}
        },
        MSG_HOTKEY => {
            let old = ACTIVE.get();
            if matches!(old, Some((_, m, k)) if m == w.0 && k == l.0) {
                return LRESULT(1);
            }
            let id = if matches!(old, Some((1, ..))) { 2 } else { 1 };
            if RegisterHotKey(Some(win), id, HOT_KEY_MODIFIERS(w.0 as u32), l.0 as u32).is_err() {
                return LRESULT(0);
            }
            if let Some((old_id, ..)) = old {
                let _ = UnregisterHotKey(Some(win), old_id);
            }
            ACTIVE.set(Some((id, w.0, l.0)));
            return LRESULT(1);
        }
        MSG_NOTIFY => tray(win, NIM_MODIFY, Some(&*(l.0 as *const HSTRING))),
        WM_CLOSE => {
            tray(win, NIM_DELETE, None);
            let _ = DestroyWindow(win);
        }
        WM_DESTROY => PostQuitMessage(0),
        _ if msg == TASKBAR.with(|t| *t) => tray(win, NIM_ADD, None), // Explorer restarted
        _ => return DefWindowProcW(win, msg, w, l),
    }
    LRESULT(0)
}

/// Taskbar windows: nothing can be pasted into them.
pub fn foreground_target() -> isize {
    unsafe {
        let h = GetForegroundWindow();
        let mut b = [0u16; 128];
        let n = GetClassNameW(h, &mut b) as usize;
        let class = String::from_utf16_lossy(&b[..n]);
        let shell = ["Shell_TrayWnd", "Shell_SecondaryTrayWnd", "NotifyIconOverflowWindow", "TopLevelWindowForOverflowXamlIsland", "GestoreAppuntiServizio"];
        if shell.contains(&&*class) {
            return 0;
        }
        super::paste::remember_focus(h);
        h.0 as isize
    }
}
