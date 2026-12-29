use crate::i18n::{self, tr};
use crate::settings_view::{Draft, Reply};
use crate::win::{self, At, Event, Service, Windows};
use crate::worker::{self, Cmd};
use minimalist_clip_board_core::menu::{decide, Action, KeyPress, MenuKey};
use minimalist_clip_board_core::{all_exist, Controller, Hotkey, ItemId, Lang, Settings, Store, Summary, Target};
use eframe::egui::{self, Align, Color32, Key, Layout, RichText};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::collections::HashSet;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering::SeqCst};
use std::sync::{mpsc, Arc, Mutex};

const MENU_SIZE: (f32, f32) = (440.0, 346.0);
const SETTINGS_SIZE: (f32, f32) = (540.0, 884.0);
const ROW: f32 = 26.0;
/// Width of the bin's clickable area.
const BIN: f32 = 30.0;

/// State shared between the window, the service and the background worker.
pub struct Shared {
    ctx: egui::Context,
    window: isize,
    target: AtomicIsize,
    open: AtomicBool,
    settings_screen: AtomicBool,
    opened: AtomicU32,
    changed: AtomicU32,
    missing: Mutex<HashSet<ItemId>>,
    /// Problem to show at the top of the Settings.
    problem: Mutex<Option<String>>,
}

impl Shared {
    fn open(&self, settings: bool) {
        // Going from the menu to the Settings keeps the original app.
        let fg = win::foreground_target();
        if fg != self.window {
            self.target.store(fg, SeqCst);
        }
        self.settings_screen.store(settings, SeqCst);
        self.open.store(true, SeqCst);
        self.opened.fetch_add(1, SeqCst);
        self.ctx.request_repaint();
        let (size, at) = if settings { (SETTINGS_SIZE, At::Center) } else { (MENU_SIZE, At::Cursor) };
        win::show(self.window, size, at);
        self.ctx.request_repaint();
    }

    /// `restore`: brings the original app back to the front. Not when the user clicked elsewhere.
    fn close(&self, restore: bool) {
        if self.open.swap(false, SeqCst) {
            if restore {
                win::restore_focus(self.target.load(SeqCst));
            }
            win::hide(self.window);
        }
    }

    pub fn history_changed(&self) {
        self.changed.fetch_add(1, SeqCst);
        self.ctx.request_repaint();
    }
}

struct App {
    shared: Arc<Shared>,
    service: Service,
    tx: mpsc::Sender<Cmd>,
    /// Connection used only for reading: the list never waits for writes.
    reader: Store,
    settings: Settings,
    plain_key: KeyPress,
    query: String,
    items: Vec<Summary>,
    selected: usize,
    scroll: bool,
    scroll_y: f32,
    last_bin: f64,
    opened: u32,
    changed: u32,
    had_focus: bool,
    frames: u32,
    draft: Option<Draft>,
}

impl App {
    fn reload(&mut self) {
        self.items = self.reader.list(self.query.trim(), i18n::lang()).unwrap_or_else(|e| {
            log(&e.to_string());
            Vec::new()
        });
        self.selected = self.selected.min(self.items.len().saturating_sub(1));
    }

    /// Checks in the background which files still exist.
    fn check_files(&self) {
        let files: Vec<_> = self.items.iter().filter(|i| !i.paths.is_empty()).map(|i| (i.id, i.paths.clone())).collect();
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            for (id, paths) in files {
                let there = all_exist(&paths);
                let mut m = shared.missing.lock().unwrap();
                let changed = if there { m.remove(&id) } else { m.insert(id) };
                drop(m);
                if changed {
                    shared.ctx.request_repaint();
                }
            }
        });
    }

    fn pick(&mut self, index: usize, plain: bool) {
        let Some(item) = self.items.get(index) else { return };
        if self.shared.missing.lock().unwrap().contains(&item.id) {
            return;
        }
        let id = item.id;
        let target = Some(self.shared.target.load(SeqCst)).filter(|t| *t != 0).map(Target);
        // Close first, then paste: the menu goes away even if pasting fails.
        self.shared.close(true);
        let _ = self.tx.send(Cmd::Choose { id, plain, target });
    }

    fn act(&mut self, a: Action) {
        match a {
            Action::Paste { index, plain } => self.pick(index, plain),
            Action::Move(d) => {
                let last = self.items.len().saturating_sub(1);
                self.selected = self.selected.saturating_add_signed(d as isize).min(last);
                self.scroll = true;
            }
            Action::TogglePin => {
                let i = &self.items[self.selected];
                let _ = self.tx.send(Cmd::Pin(i.id, !i.pinned));
            }
            Action::Delete => {
                let _ = self.tx.send(Cmd::Delete(self.items[self.selected].id));
            }
            Action::Close => self.shared.close(true),
            Action::None => {}
        }
    }

    /// Takes the menu keys out of the events before the search box sees them.
    fn take_keys(&mut self, ui: &egui::Ui) {
        let mut actions = Vec::new();
        ui.input_mut(|input| {
            let mut drop_text = false;
            input.events.retain(|e| {
                match e {
                    // The character of a key already used arrives right after the key.
                    egui::Event::Text(_) if std::mem::take(&mut drop_text) => return false,
                    egui::Event::Key { key, physical_key, pressed: true, modifiers, repeat, .. } => {
                        drop_text = false;
                        let Some(key) = menu_key(*key, *physical_key) else { return true };
                        let press = KeyPress { key, shift: modifiers.shift, ctrl: modifiers.ctrl };
                        let a = decide(press, self.query.is_empty(), self.selected, self.items.len(), &self.plain_key);
                        if a != Action::None {
                            // Holding the key down would delete one item after another.
                            if !(*repeat && matches!(a, Action::Delete | Action::TogglePin)) {
                                actions.push(a);
                            }
                            drop_text = true;
                            return false;
                        }
                    }
                    _ => {}
                }
                true
            });
        });
        for a in actions {
            self.act(a);
            // After a choice the menu is closed: a second Enter at the same instant does not count.
            if !self.shared.open.load(SeqCst) {
                break;
            }
        }
    }

    fn menu(&mut self, ui: &mut egui::Ui) {
        self.take_keys(ui);
        if !self.shared.open.load(SeqCst) {
            return;
        }
        let search = egui::TextEdit::singleline(&mut self.query).hint_text(tr("Search", "Cerca")).desired_width(f32::INFINITY).margin(egui::vec2(8.0, 6.0));
        let r = ui.add(search);
        r.request_focus();
        if r.changed() {
            self.selected = 0;
            self.scroll = true;
            self.reload();
        }
        ui.add_space(4.0);

        let list_height = ui.available_height() - 28.0;
        let mut clicked = None;
        ui.allocate_ui(egui::vec2(ui.available_width(), list_height), |ui| {
            ui.set_min_height(list_height);
            if self.items.is_empty() {
                ui.centered_and_justified(|ui| {
                    ui.weak(if self.query.is_empty() { tr("Copy something: it will appear here", "Copia qualcosa: apparirà qui") } else { tr("No results", "Nessun risultato") });
                });
                return;
            }
            let missing = self.shared.missing.lock().unwrap().clone();
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut area = egui::ScrollArea::vertical().auto_shrink(false);
            if std::mem::take(&mut self.scroll) {
                let top = self.selected as f32 * ROW;
                area = area.vertical_scroll_offset(self.scroll_y.clamp((top + ROW - list_height).max(0.0), top.max(0.0)));
            }
            let out = area.show_rows(ui, ROW, self.items.len(), |ui, range| {
                for i in range {
                    if let Some(c) = row(ui, i, &self.items[i], i == self.selected, missing.contains(&self.items[i].id)) {
                        clicked = Some((i, c));
                    }
                }
            });
            self.scroll_y = out.state.clamped_offset().y;
        });
        match clicked {
            Some((i, Click::Pick)) => self.pick(i, false),
            Some((i, Click::Delete)) => {
                // On a double click the second one would hit the item that moved up into its place.
                let now = ui.input(|i| i.time);
                if now - self.last_bin > 0.5 {
                    self.last_bin = now;
                    let _ = self.tx.send(Cmd::Delete(self.items[i].id));
                }
            }
            None => {}
        }

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if ui.button(tr("Settings", "Impostazioni")).clicked() {
                self.shared.open(true);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.weak(format!("{}: {}", crate::settings_view::plain_label(&self.settings.plain_paste_key), tr("text only", "solo testo")));
            });
        });
    }

    fn settings(&mut self, ui: &mut egui::Ui) {
        let draft = self.draft.get_or_insert_with(|| Draft::new(&self.settings));
        if let Some(p) = self.shared.problem.lock().unwrap().take() {
            draft.problem = Some(p);
        }
        match draft.show(ui, self.items.len()) {
            Reply::Stay => {}
            Reply::ClearAll => {
                let _ = self.tx.send(Cmd::ClearAll);
            }
            Reply::Cancel => {
                self.draft = None;
                self.shared.close(true);
            }
            Reply::Save(new) => match self.apply(&new) {
                Ok(()) => {
                    self.draft = None;
                    self.shared.close(true);
                }
                Err(e) => self.draft.as_mut().unwrap().problem = Some(e),
            },
        }
    }

    fn apply(&mut self, new: &Settings) -> Result<(), String> {
        let hotkey = Hotkey::parse(&new.hotkey).ok_or(tr(
            "This shortcut would block a commonly used key. Add Ctrl, Alt or Win.",
            "Questa scorciatoia bloccherebbe un tasto di uso comune. Aggiungi Ctrl, Alt o Win.",
        ))?;
        if !self.service.set_hotkey(&hotkey) {
            return Err(tr(
                "This shortcut is already used by another program. Choose a different one.",
                "Questa scorciatoia è già usata da un altro programma. Scegline un'altra.",
            )
            .into());
        }
        new.save(&data_dir().join("impostazioni.toml")).map_err(|e| format!("{}: {e}", tr("Could not save", "Non riesco a salvare")))?;
        win::set_autostart(new.autostart).map_err(|e| format!("{}: {e}", tr("Start with Windows not changed", "Avvio automatico non modificato")))?;
        i18n::set(new.language);
        self.settings = new.clone();
        self.plain_key = plain_key(&new.plain_paste_key);
        let _ = self.tx.send(Cmd::Settings(Box::new(new.clone())));
        Ok(())
    }
}

enum Click {
    Pick,
    Delete,
}

/// A row of the list, with the bin on the right.
fn row(ui: &mut egui::Ui, i: usize, item: &Summary, selected: bool, missing: bool) -> Option<Click> {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::click());
    let v = ui.visuals();
    let (strong, weak) = (v.text_color(), v.weak_text_color());
    let mut text = if missing { weak.gamma_multiply(0.7) } else { strong };
    if selected {
        ui.painter().rect_filled(rect, 5.0, v.selection.bg_fill);
        if !missing {
            text = v.selection.stroke.color;
        }
    } else if r.hovered() {
        ui.painter().rect_filled(rect, 5.0, v.widgets.hovered.weak_bg_fill);
    }
    // Declared after the row, so it takes precedence for clicks.
    let bin_rect = egui::Rect::from_min_max(egui::pos2(rect.right() - BIN, rect.top()), rect.max);
    let bin = ui.interact(bin_rect, r.id.with("bin"), egui::Sense::click());
    let second = if selected && !missing { text } else { weak };
    let mut line = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_min_max(rect.min + egui::vec2(8.0, 0.0), egui::pos2(bin_rect.left() - 4.0, rect.bottom()))).layout(Layout::right_to_left(Align::Center)));
    line.spacing_mut().item_spacing.x = 8.0;
    let label = |s: &str, c: Color32| egui::Label::new(RichText::new(s).color(c)).selectable(false);
    let kind = match (missing, item.pinned) {
        (true, _) => tr("not available", "non disponibile").to_string(),
        (_, true) if item.kind.is_empty() => tr("pinned", "fissato").into(),
        (_, true) => format!("{} · {}", item.kind, tr("pinned", "fissato")),
        _ => item.kind.clone(),
    };
    if !kind.is_empty() {
        line.add(label(&kind, second));
    }
    line.with_layout(Layout::left_to_right(Align::Center), |ui| {
        let n = if i < 9 { (i + 1).to_string() } else { String::new() };
        ui.add_sized([12.0, ROW], label(&n, second));
        ui.add(label(&item.label, text).truncate());
    });
    let color = if bin.hovered() { ui.visuals().error_fg_color } else { second };
    draw_bin(ui.painter(), bin_rect.center(), color);
    if bin.clicked() {
        Some(Click::Delete)
    } else if r.clicked() && !missing {
        Some(Click::Pick)
    } else {
        None
    }
}

fn draw_bin(p: &egui::Painter, c: egui::Pos2, color: Color32) {
    let s = egui::Stroke::new(1.2, color);
    let at = |x: f32, y: f32| c + egui::vec2(x, y);
    p.line_segment([at(-5.5, -4.0), at(5.5, -4.0)], s);
    p.line(vec![at(-2.0, -4.0), at(-2.0, -6.0), at(2.0, -6.0), at(2.0, -4.0)], s);
    p.line(vec![at(-4.0, -4.0), at(-3.3, 6.0), at(3.3, 6.0), at(4.0, -4.0)], s);
    p.line_segment([at(-1.3, -1.5), at(-1.3, 3.5)], s);
    p.line_segment([at(1.3, -1.5), at(1.3, 3.5)], s);
}

fn menu_key(key: Key, physical: Option<Key>) -> Option<MenuKey> {
    // Digits are read by position: on an Italian keyboard Shift+1 is "!".
    let digit = |k: Key| {
        [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9]
            .iter()
            .position(|d| *d == k)
            .map(|i| MenuKey::Digit(i as u8 + 1))
    };
    physical.and_then(digit).or(match key {
        Key::Enter => Some(MenuKey::Enter),
        Key::ArrowUp => Some(MenuKey::Up),
        Key::ArrowDown => Some(MenuKey::Down),
        Key::Delete => Some(MenuKey::Delete),
        Key::Escape => Some(MenuKey::Escape),
        Key::P => Some(MenuKey::P),
        _ => None,
    })
}

fn plain_key(s: &str) -> KeyPress {
    let s = s.to_lowercase();
    let (shift, ctrl) = (s.contains("shift"), s.contains("ctrl"));
    // Enter alone pastes with styles: an invalid value goes back to Shift+Enter.
    KeyPress { key: MenuKey::Enter, shift: shift || !ctrl, ctrl }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        // Alt+F4 closes the menu, not the program: the icon is there to exit.
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.shared.close(true);
        }
        // eframe shows the window after the first frame: while closed it must be hidden.
        if self.frames < 5 {
            self.frames += 1;
            if self.frames > 1 && !self.shared.open.load(SeqCst) {
                win::hide(self.shared.window);
            }
            ctx.request_repaint();
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let open = self.shared.open.load(SeqCst);
        let in_settings = self.shared.settings_screen.load(SeqCst);
        let opened = self.shared.opened.load(SeqCst);
        let changed = self.shared.changed.load(SeqCst);
        if opened != self.opened {
            self.opened = opened;
            self.had_focus = false;
            self.query.clear();
            self.selected = 0;
            self.scroll = true;
            self.draft = None;
            self.reload();
            self.check_files();
        } else if changed != self.changed {
            self.reload();
        }
        self.changed = changed;

        let focused = ui.input(|i| i.focused);
        if open && !in_settings && self.had_focus && !focused {
            self.shared.close(false);
        }
        self.had_focus |= open && focused;

        let margin = if in_settings { crate::settings_view::MARGIN } else { 8.0 };
        let frame = egui::Frame::central_panel(ui.style()).inner_margin(margin);
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            if in_settings {
                self.settings(ui);
            } else {
                self.menu(ui);
            }
        });
        let border = ui.visuals().widgets.noninteractive.bg_stroke;
        ui.painter().rect_stroke(ui.max_rect(), 0.0, border, egui::StrokeKind::Inside);
    }
}

pub fn now_ms() -> i64 {
    std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_millis() as i64)
}

/// The folder, like the autostart entry and the other internal `GestoreAppunti` names,
/// keeps the program's earlier name: existing users find their history and settings again.
pub fn data_dir() -> PathBuf {
    std::env::var_os("APPUNTI_DATI").map(PathBuf::from).unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("GestoreAppunti")
    })
}

/// Only events and errors: never texts, file names or window titles.
pub fn log(msg: &str) {
    let p = data_dir().join("registro.txt");
    if std::fs::metadata(&p).is_ok_and(|m| m.len() > 200_000) {
        let _ = std::fs::remove_file(&p);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "{} {msg}", now_ms());
    }
}

const DAMAGED: &str = "cronologia-rovinata-";

/// A damaged history must not prevent startup: it is set aside.
/// For any other error (full disk, permissions) the good file is left alone.
fn open_store(notes: &mut Vec<String>) -> Result<Store, String> {
    let db = data_dir().join("cronologia.db");
    match Store::open(&db) {
        Err(e) if e.is_corrupt() => {
            log(&e.to_string());
            let aside = format!("{DAMAGED}{}.db", now_ms());
            std::fs::rename(&db, data_dir().join(&aside)).map_err(|e| e.to_string())?;
            for ext in ["-wal", "-shm"] {
                let _ = std::fs::rename(data_dir().join(format!("cronologia.db{ext}")), data_dir().join(format!("{aside}{ext}")));
            }
            notes.push(tr(
                "The history was damaged: a new one was started and the old file was kept.",
                "La cronologia era rovinata: ne ho iniziata una nuova e ho conservato il vecchio file.",
            )
            .into());
            Store::open(&db).map_err(|e| e.to_string())
        }
        r => r.map_err(|e| e.to_string()),
    }
}

pub fn remove_damaged_history() {
    for f in std::fs::read_dir(data_dir()).into_iter().flatten().flatten() {
        if f.file_name().to_string_lossy().starts_with(DAMAGED) {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

fn native_font(ctx: &egui::Context) {
    let dir = PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into())).join("Fonts");
    let mut fonts = egui::FontDefinitions::default();
    let family = fonts.families.entry(egui::FontFamily::Proportional).or_default();
    for (at, file) in [(0, "segoeui.ttf"), (1, "seguisym.ttf")] {
        if let Ok(b) = std::fs::read(dir.join(file)) {
            fonts.font_data.insert(file.into(), Arc::new(egui::FontData::from_owned(b)));
            family.insert(at.min(family.len()), file.into());
        }
    }
    ctx.set_fonts(fonts);
}

fn start(cc: &eframe::CreationContext) -> Result<App, Box<dyn std::error::Error + Send + Sync>> {
    let RawWindowHandle::Win32(h) = cc.window_handle()?.as_raw() else { return Err("invalid window".into()) };
    native_font(&cc.egui_ctx);
    let mut notes = Vec::new();
    let (settings, problem) = Settings::load(&data_dir().join("impostazioni.toml"));
    i18n::set(settings.language);
    if let Some(p) = problem {
        log(&format!("settings: {p}"));
        let what = tr(
            "Settings could not be read, so the defaults are in use. The original was saved with a .bak extension",
            "Impostazioni illeggibili, uso i valori iniziali. L'originale è salvato con estensione .bak",
        );
        notes.push(format!("{what} ({p})."));
    }
    let store = open_store(&mut notes)?;
    let reader = Store::open(&data_dir().join("cronologia.db"))?;

    let shared = Arc::new(Shared {
        ctx: cc.egui_ctx.clone(),
        window: h.hwnd.get(),
        target: AtomicIsize::new(0),
        open: AtomicBool::new(false),
        settings_screen: AtomicBool::new(false),
        opened: AtomicU32::new(0),
        changed: AtomicU32::new(0),
        missing: Mutex::default(),
        problem: Mutex::default(),
    });
    let (tx, rx) = mpsc::channel();
    let handler = {
        let (shared, tx) = (shared.clone(), Mutex::new(tx.clone()));
        move |e| match e {
            Event::Clipboard => drop(tx.lock().unwrap().send(Cmd::ClipboardChanged)),
            Event::Clear => drop(tx.lock().unwrap().send(Cmd::Clear)),
            Event::Hotkey if shared.open.load(SeqCst) && !shared.settings_screen.load(SeqCst) => shared.close(true),
            Event::Hotkey | Event::Open => shared.open(false),
            Event::Settings => shared.open(true),
            Event::Quit => {
                win::quit();
                std::process::exit(0);
            }
        }
    };
    let service = Service::start(Box::new(handler)).ok_or("service not started")?;

    let hotkey = Hotkey::parse(&settings.hotkey).unwrap_or_else(|| Hotkey::parse("Shift+Alt+V").unwrap());
    let key = hotkey.label(i18n::lang());
    if service.set_hotkey(&hotkey) {
        notes.push(match i18n::lang() {
            Lang::En => format!("Running. Press {key} to open the menu."),
            Lang::It => format!("Attivo. Premi {key} per aprire il menu."),
        });
    } else {
        *shared.problem.lock().unwrap() =
            Some(match i18n::lang() {
                Lang::En => format!("{key} is already used by another program. Choose a different shortcut."),
                Lang::It => format!("{key} è già usata da un altro programma. Scegli un'altra scorciatoia."),
            });
        shared.open(true);
    }
    if let Err(e) = win::set_autostart(settings.autostart) {
        log(&format!("autostart: {e}"));
    }
    if !notes.is_empty() {
        service.notify(&notes.join("\n"));
    }

    let controller = Controller::new(store, settings.clone(), Windows { owner: service.window });
    let s = shared.clone();
    std::thread::spawn(move || worker::run(controller, rx, s, service));
    log("started");
    Ok(App {
        plain_key: plain_key(&settings.plain_paste_key),
        shared, service, tx, reader, settings,
        query: String::new(), items: Vec::new(), selected: 0, scroll: false, scroll_y: 0.0, last_bin: 0.0,
        opened: 0, changed: 0, had_focus: false, frames: 0, draft: None,
    })
}

pub fn main() {
    if Service::already_running() {
        return;
    }
    if let Err(e) = std::fs::create_dir_all(data_dir()) {
        return win::message(&format!("Could not create the data folder: {e}"));
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Minimalist Clip Board")
            .with_inner_size(MENU_SIZE)
            .with_position([-20000.0, -20000.0])
            .with_decorations(false)
            .with_taskbar(false)
            .with_active(false),
        ..Default::default()
    };
    if let Err(e) = eframe::run_native("minimalist-clip-board", options, Box::new(|cc| Ok(Box::new(start(cc)?)))) {
        log(&format!("startup failed: {e}"));
        win::message(&format!("{}: {e}", tr("The program could not start", "Il programma non si avvia")));
    }
}
