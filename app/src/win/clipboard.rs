use minimalist_clip_board_core::{Content, Read};
use image::{codecs::bmp::BmpDecoder, DynamicImage, ImageFormat};
use std::io::{self, Cursor};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;
use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;

struct Formats {
    html: u32,
    rtf: u32,
    png: u32,
    drop_effect: u32,
    own: u32,
    exclude: u32,
    ignore: u32,
    in_history: u32,
}

fn formats() -> &'static Formats {
    static F: OnceLock<Formats> = OnceLock::new();
    let reg = |n: PCWSTR| unsafe { RegisterClipboardFormatW(n) };
    F.get_or_init(|| Formats {
        html: reg(w!("HTML Format")),
        rtf: reg(w!("Rich Text Format")),
        png: reg(w!("PNG")),
        drop_effect: reg(w!("Preferred DropEffect")),
        own: reg(w!("GestoreAppuntiProprio")),
        exclude: reg(w!("ExcludeClipboardContentFromMonitorProcessing")),
        ignore: reg(w!("Clipboard Viewer Ignore")),
        in_history: reg(w!("CanIncludeInClipboardHistory")),
    })
}

/// Appunti aperti; si richiudono da soli.
struct Open;
impl Open {
    fn new(owner: HWND) -> io::Result<Open> {
        for _ in 0..10 {
            if unsafe { OpenClipboard(Some(owner)) }.is_ok() {
                return Ok(Open);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Err(io::Error::new(io::ErrorKind::ResourceBusy, "appunti occupati da un altro programma"))
    }

    fn has(&self, f: u32) -> bool {
        unsafe { IsClipboardFormatAvailable(f) }.is_ok()
    }

    /// `Err(dimensione)` se supera il massimo.
    fn bytes(&self, f: u32, max: usize) -> Result<Option<Vec<u8>>, usize> {
        unsafe {
            let Ok(h) = GetClipboardData(f) else { return Ok(None) };
            let mem = HGLOBAL(h.0);
            let n = GlobalSize(mem);
            if n > max {
                return Err(n);
            }
            let p = GlobalLock(mem) as *const u8;
            if p.is_null() {
                return Ok(None);
            }
            let v = std::slice::from_raw_parts(p, n).to_vec();
            let _ = GlobalUnlock(mem);
            Ok(Some(v))
        }
    }

    fn put(&self, f: u32, data: &[u8]) -> io::Result<()> {
        unsafe {
            let mem = GlobalAlloc(GMEM_MOVEABLE, data.len().max(1))?;
            let p = GlobalLock(mem) as *mut u8;
            if p.is_null() {
                return Err(io::Error::last_os_error());
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            let _ = GlobalUnlock(mem);
            // Da qui la memoria appartiene a Windows.
            SetClipboardData(f, Some(HANDLE(mem.0)))?;
        }
        Ok(())
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

pub fn read(owner: HWND, max_bytes: u64) -> io::Result<Read> {
    let max = max_bytes as usize;
    let f = formats();
    // Senza aprire: dopo la nostra scrittura l'app di destinazione sta leggendo, e
    // tenerli aperti farebbe fallire il suo incolla.
    if unsafe { IsClipboardFormatAvailable(f.own) }.is_ok() {
        return Ok(Read::Own);
    }
    let c = Open::new(owner)?;
    let not_in_history = || matches!(c.bytes(f.in_history, 64), Ok(Some(b)) if b.len() >= 4 && b[..4] == [0; 4]);
    if c.has(f.exclude) || c.has(f.ignore) || not_in_history() {
        return Ok(Read::Sensitive);
    }
    if c.has(CF_HDROP) {
        let files = read_files();
        if !files.is_empty() {
            return Ok(Read::Content(Content::Files(files)));
        }
    }
    if c.has(CF_UNICODETEXT) {
        // UTF-16: al massimo il doppio dei byte che salveremo, più il terminatore.
        let raw = match c.bytes(CF_UNICODETEXT, max.saturating_mul(2) + 2) {
            Ok(Some(b)) => b,
            Ok(None) => return Ok(Read::Unsupported),
            Err(_) => return Ok(Read::TooLarge),
        };
        let units: Vec<u16> =
            raw.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).take_while(|u| *u != 0).collect();
        let plain = String::from_utf16_lossy(&units);
        if plain.is_empty() {
            return Ok(Read::Unsupported);
        }
        if plain.len() > max {
            return Ok(Read::TooLarge);
        }
        // Se gli stili non ci stanno si tiene comunque il testo.
        let mut left = max - plain.len();
        let mut style = |format| {
            let mut b = c.bytes(format, left).ok().flatten()?;
            b.truncate(b.iter().rposition(|x| *x != 0)? + 1);
            left -= b.len();
            Some(b)
        };
        let html = style(f.html).and_then(|b| String::from_utf8(b).ok());
        let rtf = style(f.rtf);
        return Ok(Read::Content(Content::Text { plain, html, rtf }));
    }
    let raw_max = 512 << 20;
    let png = if c.has(f.png) { c.bytes(f.png, raw_max).ok().flatten() } else { None };
    let dib = if png.is_none() && c.has(CF_DIB) { c.bytes(CF_DIB, raw_max) } else { Ok(None) };
    drop(c); // la conversione può essere lenta: non teniamo bloccati gli appunti
    let img = match (&png, dib) {
        (_, Err(_)) => return Ok(Read::TooLarge),
        (Some(b), _) => image::load_from_memory_with_format(b, ImageFormat::Png).ok(),
        (None, Ok(Some(d))) => {
            BmpDecoder::new_without_file_header(Cursor::new(d)).and_then(DynamicImage::from_decoder).ok()
        }
        _ => None,
    };
    let Some(img) = img else { return Ok(Read::Unsupported) };
    let (width, height) = (img.width(), img.height());
    let png = match png {
        Some(b) => b,
        None => {
            let mut out = Vec::new();
            img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).map_err(io::Error::other)?;
            out
        }
    };
    if png.len() > max {
        return Ok(Read::TooLarge);
    }
    Ok(Read::Content(Content::Image { png, width, height }))
}

fn read_files() -> Vec<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    unsafe {
        let Ok(h) = GetClipboardData(CF_HDROP) else { return Vec::new() };
        let drop = HDROP(h.0);
        (0..DragQueryFileW(drop, u32::MAX, None))
            .map(|i| {
                let mut b = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                let n = DragQueryFileW(drop, i, Some(&mut b)) as usize;
                PathBuf::from(std::ffi::OsString::from_wide(&b[..n]))
            })
            .collect()
    }
}

/// Svuota gli appunti di Windows.
pub fn empty(owner: HWND) -> io::Result<()> {
    let _c = Open::new(owner)?;
    unsafe { EmptyClipboard()? };
    Ok(())
}

pub fn write(owner: HWND, content: &Content) -> io::Result<()> {
    let f = formats();
    // Si prepara tutto prima di svuotare: un errore non deve lasciare gli appunti vuoti.
    let mut data: Vec<(u32, Vec<u8>)> = vec![(f.own, vec![1])];
    match content {
        Content::Text { plain, html, rtf } => {
            data.push((CF_UNICODETEXT, wide(plain)));
            let ended = |b: &[u8]| [b, &[0]].concat();
            data.extend(html.as_ref().map(|h| (f.html, ended(h.as_bytes()))));
            data.extend(rtf.as_ref().map(|r| (f.rtf, ended(r))));
        }
        Content::Image { png, .. } => {
            let img = image::load_from_memory_with_format(png, ImageFormat::Png).map_err(io::Error::other)?;
            data.push((CF_DIB, to_dib(&img)));
            data.push((f.png, png.clone()));
        }
        Content::Files(paths) => {
            // DROPFILES: distanza dell'elenco, punto, area, testo UTF-16.
            let mut b: Vec<u8> = [20u32, 0, 0, 0, 1].iter().flat_map(|v| v.to_le_bytes()).collect();
            for p in paths {
                b.extend(wide(&p.to_string_lossy()));
            }
            b.extend([0, 0]);
            data.push((CF_HDROP, b));
            data.push((f.drop_effect, 1u32.to_le_bytes().to_vec())); // copia, mai sposta
        }
    }
    let c = Open::new(owner)?;
    unsafe { EmptyClipboard()? };
    data.iter().try_for_each(|(format, b)| c.put(*format, b))
}

fn wide(s: &str) -> Vec<u8> {
    s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// Bitmap a 24 bit, righe dal basso: la forma che ogni programma sa leggere.
/// La trasparenza diventa bianca; chi la supporta usa il PNG messo accanto.
fn to_dib(img: &DynamicImage) -> Vec<u8> {
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let stride = (w as usize * 3).div_ceil(4) * 4;
    let mut out = Vec::with_capacity(40 + stride * h as usize);
    out.extend(40u32.to_le_bytes());
    out.extend((w as i32).to_le_bytes());
    out.extend((h as i32).to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(24u16.to_le_bytes());
    out.extend([0u8; 24]);
    for row in rgba.rows().rev() {
        let start = out.len();
        for p in row {
            let a = p[3] as u32;
            for ch in [2, 1, 0] {
                out.push(((p[ch] as u32 * a + 255 * (255 - a)) / 255) as u8);
            }
        }
        out.resize(start + stride, 0);
    }
    out
}

/// Aspetta che chi sorveglia gli appunti (cronologia di Windows, Office, Esplora file)
/// abbia finito di leggere la nuova scrittura. Restituisce i millisecondi attesi.
pub fn wait_settled(content: &Content) -> u128 {
    let start = std::time::Instant::now();
    // Esplora file aggiorna con ritardo la possibilità di incollare file.
    let quiet_needed = if matches!(content, Content::Files(_)) { 10 } else { 2 };
    let mut quiet = 0;
    while quiet < quiet_needed && start.elapsed() < Duration::from_millis(600) {
        std::thread::sleep(Duration::from_millis(15));
        let busy = unsafe { GetOpenClipboardWindow() }.is_ok_and(|w| !w.is_invalid());
        quiet = if busy { 0 } else { quiet + 1 };
    }
    start.elapsed().as_millis()
}

pub fn source_app() -> Option<String> {
    unsafe {
        let owner = GetClipboardOwner().ok()?;
        let mut pid = 0;
        GetWindowThreadProcessId(owner, Some(&mut pid));
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let r = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(p);
        r.ok()?;
        String::from_utf16_lossy(&b[..n as usize]).rsplit('\\').next().map(String::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard};
    const MAX: u64 = 1 << 20;
    const ME: HWND = HWND(std::ptr::null_mut());

    /// Gli appunti sono uno solo: un test alla volta.
    fn lock() -> MutexGuard<'static, ()> {
        static L: Mutex<()> = Mutex::new(());
        L.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// Come se avesse scritto un altro programma.
    fn put(items: &[(u32, Vec<u8>)]) {
        let c = Open::new(ME).unwrap();
        unsafe { EmptyClipboard().unwrap() };
        for (f, b) in items {
            c.put(*f, b).unwrap();
        }
    }
    /// Scrive, toglie il nostro segno e rilegge.
    fn round_trip(c: &Content) -> Read {
        write(ME, c).unwrap();
        assert_eq!(read(ME, MAX).unwrap(), Read::Own);
        let f = formats();
        let o = Open::new(ME).unwrap();
        let all: Vec<_> = [CF_UNICODETEXT, f.html, f.rtf, CF_HDROP, f.png]
            .into_iter()
            .filter(|x| o.has(*x))
            .filter_map(|x| Some((x, o.bytes(x, 1 << 24).unwrap()?)))
            .collect();
        drop(o);
        put(&all);
        read(ME, MAX).unwrap()
    }

    #[test]
    fn text_html_rtf_round_trip() {
        let _l = lock();
        let c = Content::Text { plain: "perché € 😀\r\nb".into(), html: Some("Version:0.9 <b>è</b>".into()), rtf: Some(b"{\\rtf1 a}".to_vec()) };
        assert_eq!(round_trip(&c), Read::Content(c));
    }

    #[test]
    fn files_round_trip() {
        let _l = lock();
        let c = Content::Files(vec![r"C:\Città nuova\a b.txt".into(), r"C:\windows".into()]);
        assert_eq!(round_trip(&c), Read::Content(c));
    }

    #[test]
    fn image_round_trip_and_dib() {
        let _l = lock();
        let img = image::RgbaImage::from_fn(5, 3, |x, y| image::Rgba([x as u8 * 50, y as u8 * 80, 7, 255]));
        let mut png = Vec::new();
        img.write_to(&mut Cursor::new(&mut png), ImageFormat::Png).unwrap();
        let c = Content::Image { png, width: 5, height: 3 };
        assert_eq!(round_trip(&c), Read::Content(c));
        // Solo bitmap, come fa Stamp.
        put(&[(CF_DIB, to_dib(&DynamicImage::ImageRgba8(img.clone())))]);
        let Read::Content(Content::Image { png, width: 5, height: 3 }) = read(ME, MAX).unwrap() else { panic!() };
        assert_eq!(image::load_from_memory(&png).unwrap().to_rgba8(), img);
    }

    #[test]
    fn empty_leaves_nothing() {
        let _l = lock();
        put(&[(CF_UNICODETEXT, wide("segreto"))]);
        empty(ME).unwrap();
        assert_eq!(read(ME, MAX).unwrap(), Read::Unsupported);
    }

    #[test]
    fn sensitive_is_skipped() {
        let _l = lock();
        let t = (CF_UNICODETEXT, wide("segreto"));
        let f = formats();
        for mark in [(f.exclude, vec![1]), (f.ignore, vec![1]), (f.in_history, vec![0; 4])] {
            put(&[t.clone(), mark]);
            assert_eq!(read(ME, MAX).unwrap(), Read::Sensitive);
        }
        put(&[t, (f.in_history, vec![1, 0, 0, 0])]);
        assert!(matches!(read(ME, MAX).unwrap(), Read::Content(_)));
    }

    #[test]
    fn too_large_and_styles_dropped() {
        let _l = lock();
        put(&[(CF_UNICODETEXT, wide("abcdefghijk"))]);
        assert_eq!(read(ME, 10).unwrap(), Read::TooLarge);
        put(&[(CF_UNICODETEXT, wide("abc")), (formats().rtf, vec![65; 100])]);
        assert_eq!(read(ME, 10).unwrap(), Read::Content(Content::Text { plain: "abc".into(), html: None, rtf: None }));
    }

    /// Tiene occupati gli appunti da un'altra finestra, come un programma che sta incollando.
    fn hold(ms: u64) -> std::thread::JoinHandle<()> {
        let (tx, rx) = std::sync::mpsc::channel();
        let t = std::thread::spawn(move || {
            // Una finestra vera: con proprietario nullo due aperture non sono in conflitto.
            let w = unsafe {
                use windows::Win32::UI::WindowsAndMessaging::*;
                CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, None, None, None, None).unwrap()
            };
            let c = Open::new(w).unwrap();
            tx.send(()).unwrap();
            std::thread::sleep(Duration::from_millis(ms));
            drop(c);
        });
        rx.recv().unwrap();
        t
    }

    #[test]
    fn busy_clipboard_retries() {
        let _l = lock();
        put(&[(CF_UNICODETEXT, wide("x"))]);
        let t = hold(200);
        assert!(unsafe { OpenClipboard(None) }.is_err());
        assert!(matches!(read(ME, MAX).unwrap(), Read::Content(_)));
        t.join().unwrap();
    }

    /// Dopo la nostra scrittura l'app di destinazione sta leggendo gli appunti:
    /// aprirli anche noi farebbe fallire il suo incolla.
    #[test]
    fn own_write_is_recognized_without_opening() {
        let _l = lock();
        write(ME, &Content::Files(vec![r"C:\windows".into()])).unwrap();
        let t = hold(400);
        let start = std::time::Instant::now();
        assert_eq!(read(ME, MAX).unwrap(), Read::Own);
        assert!(start.elapsed() < Duration::from_millis(100), "{:?}", start.elapsed());
        t.join().unwrap();
    }
}
