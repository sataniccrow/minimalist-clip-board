//! Current language of the interface, readable from every thread.
use minimalist_clip_board_core::Lang;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

static ITALIAN: AtomicBool = AtomicBool::new(false);

pub fn set(lang: Lang) {
    ITALIAN.store(lang == Lang::It, SeqCst);
}

pub fn lang() -> Lang {
    if ITALIAN.load(SeqCst) { Lang::It } else { Lang::En }
}

/// The text in the current language.
pub fn tr(en: &'static str, it: &'static str) -> &'static str {
    lang().pick(en, it)
}
