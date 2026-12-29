use crate::i18n::{lang, tr};
use minimalist_clip_board_core::{Hotkey, Lang, Settings};
use eframe::egui::{self, Align, DragValue, Layout, RichText};

/// Saved value, which is also the English label, and Italian label.
const PLAIN_KEYS: [(&str, &str); 3] =
    [("Shift+Enter", "Maiusc+Invio"), ("Ctrl+Enter", "Ctrl+Invio"), ("Ctrl+Shift+Enter", "Ctrl+Maiusc+Invio")];

pub fn plain_label(key: &str) -> &'static str {
    let (en, it) = *PLAIN_KEYS.iter().find(|(k, _)| *k == key).unwrap_or(&PLAIN_KEYS[0]);
    tr(en, it)
}

/// Each language in its own words, so it can be found from any other.
fn language_name(l: Lang) -> &'static str {
    l.pick("English", "Italiano")
}

/// Distance between the content and the frame.
pub const MARGIN: f32 = 24.0;
const ROW: f32 = 38.0;
const FOOTER: f32 = 56.0;

pub enum Reply {
    Stay,
    Cancel,
    /// Confirmed: delete the whole history now.
    ClearAll,
    Save(Box<Settings>),
}

/// Editable copy: nothing changes until Save is pressed.
pub struct Draft {
    settings: Settings,
    hotkey: Hotkey,
    cleanup: bool,
    cleanup_days: u32,
    excluded: String,
    pub problem: Option<String>,
    confirming: bool,
}

impl Draft {
    pub fn new(s: &Settings) -> Draft {
        Draft {
            hotkey: Hotkey::parse(&s.hotkey).unwrap_or_else(|| Hotkey::parse("Shift+Alt+V").unwrap()),
            cleanup: s.cleanup_every_days.is_some(),
            cleanup_days: s.cleanup_every_days.unwrap_or(1),
            excluded: s.excluded_apps.join("\n"),
            settings: s.clone(),
            problem: None,
            confirming: false,
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, count: usize) -> Reply {
        ui.spacing_mut().button_padding = egui::vec2(10.0, 5.0);
        ui.spacing_mut().interact_size.y = 28.0;
        let title = ui.add(egui::Label::new(RichText::new(tr("Settings", "Impostazioni")).size(20.0).strong()).selectable(false));
        // The whole title strip, margins included, moves the window.
        let bar = egui::Rect::from_min_max(
            ui.max_rect().min - egui::Vec2::splat(MARGIN),
            egui::pos2(ui.max_rect().right() + MARGIN, title.rect.bottom()),
        );
        if ui.interact(bar, ui.scope_id().with("move"), egui::Sense::drag()).drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        ui.add_space(18.0);
        if let Some(p) = &self.problem {
            ui.colored_label(ui.visuals().error_fg_color, p);
            ui.add_space(12.0);
        }

        // The buttons stay visible even if the screen is short and the options scroll.
        let list_height = ui.available_height() - FOOTER;
        ui.spacing_mut().scroll = egui::style::ScrollStyle::solid(); // bar always visible, when needed
        egui::ScrollArea::vertical().max_height(list_height).auto_shrink(false).show(ui, |ui| self.options(ui, count));

        let mut reply = if self.confirming { self.confirm(ui, count) } else { Reply::Stay };
        let escape = !self.confirming && matches!(reply, Reply::Stay) && ui.input(|i| i.key_pressed(egui::Key::Escape));
        ui.with_layout(Layout::bottom_up(Align::Max), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let button = |t| egui::Button::new(t).min_size(egui::vec2(88.0, 32.0));
                if ui.add(button(tr("Save", "Salva"))).clicked() {
                    let s = &mut self.settings;
                    s.hotkey = self.hotkey.to_string();
                    s.cleanup_every_days = self.cleanup.then_some(self.cleanup_days);
                    s.excluded_apps = self.excluded.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
                    reply = Reply::Save(Box::new(s.clone()));
                }
                if ui.add(button(tr("Cancel", "Annulla"))).clicked() || escape {
                    reply = Reply::Cancel;
                }
            });
        });
        reply
    }

    fn confirm(&mut self, ui: &mut egui::Ui, count: usize) -> Reply {
        let mut reply = Reply::Stay;
        let escape = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let frame = egui::Frame::popup(ui.style()).inner_margin(MARGIN);
        egui::Modal::new(ui.scope_id().with("confirm")).frame(frame).show(ui.ctx(), |ui| {
            ui.set_width(380.0);
            ui.label(RichText::new(tr("Delete everything?", "Eliminare tutto?")).size(17.0).strong());
            ui.add_space(12.0);
            let what = match (lang(), count) {
                (Lang::En, 1) => "The only item".into(),
                (Lang::En, _) => format!("All {count} items"),
                (Lang::It, 1) => "L'unico elemento".into(),
                (Lang::It, _) => format!("Tutti i {count} elementi"),
            };
            let rest = tr(
                "in the history, pinned ones included, and the current clipboard content will be deleted. This cannot be undone.",
                "della cronologia, compresi quelli fissati, e il contenuto attuale degli appunti saranno eliminati. L'operazione non si può annullare.",
            );
            ui.label(format!("{what} {rest}"));
            ui.add_space(22.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                let red = egui::Color32::from_rgb(196, 43, 28);
                let delete = egui::Button::new(RichText::new(tr("Delete all", "Elimina tutto")).color(egui::Color32::WHITE)).fill(red).min_size(egui::vec2(110.0, 32.0));
                if ui.add(delete).clicked() {
                    self.confirming = false;
                    reply = Reply::ClearAll;
                }
                if ui.add(egui::Button::new(tr("Cancel", "Annulla")).min_size(egui::vec2(88.0, 32.0))).clicked() {
                    self.confirming = false;
                }
            });
        });
        if escape {
            self.confirming = false; // closes only the confirmation, not the Settings
        }
        reply
    }

    fn options(&mut self, ui: &mut egui::Ui, count: usize) {
        let s = &mut self.settings;
        let h = &mut self.hotkey;
        section(ui, tr("General", "Generale"), true);
        option(ui, tr("Language", "Lingua"), |ui| {
            egui::ComboBox::from_id_salt("language").width(150.0).selected_text(language_name(s.language)).show_ui(ui, |ui| {
                for l in [Lang::En, Lang::It] {
                    ui.selectable_value(&mut s.language, l, language_name(l));
                }
            });
        });
        option(ui, tr("Start with Windows", "Avvia con il computer"), |ui| {
            ui.checkbox(&mut s.autostart, "");
        });

        section(ui, tr("Shortcuts", "Scorciatoie"), false);
        option(ui, tr("Open the menu", "Aprire il menu"), |ui| {
            // Laid out from the right: the order on screen is Ctrl, Shift, Alt, Win, key.
            egui::ComboBox::from_id_salt("key").selected_text(key_label(&h.key)).width(64.0).show_ui(ui, |ui| {
                for k in Hotkey::keys() {
                    let l = key_label(&k).to_string();
                    ui.selectable_value(&mut h.key, k, l);
                }
            });
            ui.checkbox(&mut h.win, "Win");
            ui.checkbox(&mut h.alt, "Alt");
            ui.checkbox(&mut h.shift, tr("Shift", "Maiusc"));
            ui.checkbox(&mut h.ctrl, "Ctrl");
        });
        if !PLAIN_KEYS.iter().any(|(k, _)| *k == s.plain_paste_key) {
            s.plain_paste_key = PLAIN_KEYS[0].0.into();
        }
        option(ui, tr("Paste text only", "Incollare solo il testo"), |ui| {
            egui::ComboBox::from_id_salt("plain-text").width(150.0).selected_text(plain_label(&s.plain_paste_key)).show_ui(ui, |ui| {
                for (k, _) in PLAIN_KEYS {
                    ui.selectable_value(&mut s.plain_paste_key, k.into(), plain_label(k));
                }
            });
        });

        section(ui, tr("History", "Cronologia"), false);
        for (label, value, max, suffix) in [
            (tr("Maximum number of items", "Numero massimo di elementi"), &mut s.max_items, 10_000, ""),
            (tr("Delete items after", "Elimina gli elementi dopo"), &mut s.max_age_days, 3650, DAYS),
            (tr("Maximum disk space", "Spazio massimo su disco"), &mut s.max_total_mb, 100_000, " MB"),
            (tr("Maximum size of an item", "Dimensione massima di un elemento"), &mut s.max_item_mb, 500, " MB"),
        ] {
            option(ui, label, |ui| number(ui, value, max, suffix));
        }
        option(ui, tr("Automatic cleanup every", "Pulizia automatica ogni"), |ui| {
            ui.add_enabled_ui(self.cleanup, |ui| number(ui, &mut self.cleanup_days, 365, DAYS));
            ui.checkbox(&mut self.cleanup, "");
        });
        option(ui, tr("Clear the clipboard completely", "Pulisci completamente gli appunti"), |ui| {
            if count == 0 {
                ui.weak(tr("History is empty", "Cronologia vuota"));
            } else if ui.add(egui::Button::new(tr("Clear all…", "Pulisci tutto…")).min_size(egui::vec2(120.0, 28.0))).clicked() {
                self.confirming = true;
            }
        });

        section(ui, tr("Programs to ignore", "Programmi da ignorare"), false);
        ui.weak(tr("One per line, for example keepass.exe", "Uno per riga, per esempio keepass.exe"));
        ui.add_space(8.0);
        let text = egui::TextEdit::multiline(&mut self.excluded).desired_rows(3).desired_width(f32::INFINITY).margin(egui::vec2(10.0, 8.0));
        ui.add(text);
    }
}

/// Title of a group, separated from the previous one by a line.
fn section(ui: &mut egui::Ui, title: &str, first: bool) {
    if !first {
        ui.add_space(14.0);
        ui.separator();
        ui.add_space(12.0);
    }
    ui.strong(title);
    ui.add_space(6.0);
}

/// A row: name on the left, control aligned to the right.
fn option(ui: &mut egui::Ui, label: &str, control: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), ROW), Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(ROW);
        ui.label(label);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 12.0;
            control(ui);
        });
    });
}

/// Marks a number of days: the unit depends on the value and the language.
const DAYS: &str = "days";

fn number(ui: &mut egui::Ui, value: &mut u32, max: u32, suffix: &'static str) {
    let suffix = match suffix {
        DAYS if *value == 1 => tr(" day", " giorno"),
        DAYS => tr(" days", " giorni"),
        _ => suffix,
    };
    ui.add_sized([96.0, 28.0], DragValue::new(value).range(1..=max).suffix(suffix));
}

fn key_label(k: &str) -> &str {
    match k {
        "Space" => tr("Space", "Spazio"),
        "Insert" => tr("Insert", "Ins"),
        _ => k,
    }
}
