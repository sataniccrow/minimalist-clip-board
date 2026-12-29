use minimalist_clip_board_core::PasteError;
use std::mem::size_of;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub fn paste_into(target: HWND) -> Result<(), PasteError> {
    if !unsafe { IsWindow(Some(target)) }.as_bool() {
        return Err(PasteError::TargetGone);
    }
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(target, Some(&mut pid)) };
    // Windows silently drops keys sent to an app with higher privileges.
    if is_elevated(pid) && !is_elevated(std::process::id()) {
        return Err(PasteError::Elevated);
    }
    wait_foreground(target)?;
    wait_inner_focus(target, thread);

    // The app saw the shortcut keys go down but not their release, which went to the menu:
    // we always repeat it. Ctrl must be pressed first, so releasing Alt or Win does not open
    // menus. It is a single block, so a key still held down cannot slip in.
    let mut seq = vec![key(VK_LCONTROL, false)];
    seq.extend(
        [VK_LSHIFT, VK_RSHIFT, VK_LMENU, VK_RMENU, VK_RCONTROL, VK_LWIN, VK_RWIN]
            .into_iter()
            .filter(|k| [VK_LSHIFT, VK_RSHIFT, VK_LMENU].contains(k) || is_down(*k))
            .map(|k| key(k, true)),
    );
    seq.extend([key(VK_V, false), key(VK_V, true), key(VK_LCONTROL, true)]);
    let sent = unsafe { SendInput(&seq, size_of::<INPUT>() as i32) } as usize;
    if sent == seq.len() { Ok(()) } else { Err(PasteError::FocusRefused) }
}

fn wait_foreground(target: HWND) -> Result<(), PasteError> {
    let start = Instant::now();
    while unsafe { GetForegroundWindow() } != target {
        if start.elapsed() > Duration::from_millis(500) {
            return Err(PasteError::FocusRefused);
        }
        unsafe {
            let _ = SetForegroundWindow(target);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    Ok(())
}

/// Window and pane that had the focus when the menu was opened.
static FOCUS: Mutex<(isize, isize)> = Mutex::new((0, 0));

pub fn remember_focus(window: HWND) {
    let mut pid = 0;
    let thread = unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    if pid != std::process::id() {
        *FOCUS.lock().unwrap() = (window.0 as isize, focus_of(thread).0 as isize);
    }
}

fn focus_of(thread: u32) -> HWND {
    let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetGUIThreadInfo(thread, &mut g) };
    g.hwndFocus
}

/// The window comes to the front before its pane gets the focus back: keys sent
/// in that interval are lost. In File Explorer the focus also passes through intermediate
/// panes, so we wait for exactly the original one.
fn wait_inner_focus(target: HWND, thread: u32) {
    let (window, focus) = *FOCUS.lock().unwrap();
    let wanted = if window == target.0 as isize { focus } else { 0 };
    let start = Instant::now();
    let mut now = focus_of(thread);
    while start.elapsed() < Duration::from_millis(400) {
        if if wanted != 0 { now.0 as isize == wanted } else { !now.is_invalid() } {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
        now = focus_of(thread);
    }
    std::thread::sleep(Duration::from_millis(40));
    crate::app::log(&format!(
        "paste into {} pane={} matched={} wait={}ms",
        class_of(target), class_of(now), now.0 as isize == wanted, start.elapsed().as_millis()
    ));
}

fn class_of(h: HWND) -> String {
    let mut b = [0u16; 128];
    let n = unsafe { GetClassNameW(h, &mut b) } as usize;
    String::from_utf16_lossy(&b[..n])
}

fn is_down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(k.0 as i32) < 0 }
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    let dw_flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, dwFlags: dw_flags, ..Default::default() } },
    }
}

fn is_elevated(pid: u32) -> bool {
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let mut token = HANDLE::default();
        let opened = OpenProcessToken(process, TOKEN_QUERY, &mut token);
        let _ = CloseHandle(process);
        if let Err(e) = opened {
            return e.code() == E_ACCESSDENIED; // denied precisely because it has higher privileges
        }
        let (mut e, mut n) = (TOKEN_ELEVATION::default(), 0);
        let ok = GetTokenInformation(token, TokenElevation, Some(&mut e as *mut _ as _), size_of::<TOKEN_ELEVATION>() as u32, &mut n);
        let _ = CloseHandle(token);
        ok.is_ok() && e.TokenIsElevated != 0
    }
}
