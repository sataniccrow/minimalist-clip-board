use crate::Lang;
use std::fmt;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Hotkey {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// One of the values of `Hotkey::keys()`.
    pub key: String,
}

impl Hotkey {
    pub fn keys() -> Vec<String> {
        let chars = ('A'..='Z').chain('0'..='9').map(String::from);
        let f = (1..=12).map(|n| format!("F{n}"));
        chars.chain(f).chain(["Space".into(), "Insert".into()]).collect()
    }

    pub fn parse(s: &str) -> Option<Hotkey> {
        let mut h = Hotkey::default();
        for part in s.split('+').map(str::trim) {
            match part.to_lowercase().as_str() {
                "ctrl" => h.ctrl = true,
                "alt" => h.alt = true,
                "shift" => h.shift = true,
                "win" => h.win = true,
                _ if h.key.is_empty() => h.key = Self::keys().into_iter().find(|k| k.eq_ignore_ascii_case(part))?,
                _ => return None,
            }
        }
        h.is_usable().then_some(h)
    }

    /// Rules out anything that would take an ordinary key, or Ctrl+V and the like, away from every program.
    pub fn is_usable(&self) -> bool {
        let function = self.key.len() > 1 && self.key.starts_with('F');
        let common = self.ctrl && !self.alt && !self.shift && !self.win && ["A", "C", "V", "X", "Z", "S"].contains(&&*self.key);
        !self.key.is_empty() && (function || self.ctrl || self.alt || self.win) && !common
    }

    pub fn label(&self, lang: Lang) -> String {
        let s = self.to_string();
        match lang {
            Lang::En => s,
            Lang::It => s.replace("Shift", "Maiusc").replace("Space", "Spazio").replace("Insert", "Ins"),
        }
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (on, name) in [(self.ctrl, "Ctrl+"), (self.win, "Win+"), (self.shift, "Shift+"), (self.alt, "Alt+")] {
            if on {
                f.write_str(name)?;
            }
        }
        f.write_str(&self.key)
    }
}
