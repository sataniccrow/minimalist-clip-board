//! Decisioni del menu, separate dalla grafica.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKey {
    Enter,
    Digit(u8),
    Up,
    Down,
    Delete,
    Escape,
    P,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyPress {
    pub key: MenuKey,
    pub shift: bool,
    pub ctrl: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Paste { index: usize, plain: bool },
    Move(i32),
    TogglePin,
    Delete,
    Close,
    /// Il tasto resta alla casella di ricerca.
    None,
}

pub fn decide(k: KeyPress, query_empty: bool, selected: usize, len: usize, plain_key: &KeyPress) -> Action {
    match k.key {
        MenuKey::Enter if selected < len => Action::Paste { index: selected, plain: k == *plain_key },
        MenuKey::Digit(n @ 1..=9) if (query_empty || k.ctrl) && n as usize <= len => {
            Action::Paste { index: n as usize - 1, plain: k.shift }
        }
        MenuKey::Up => Action::Move(-1),
        MenuKey::Down => Action::Move(1),
        MenuKey::Delete if (query_empty || k.ctrl) && selected < len => Action::Delete,
        MenuKey::P if k.ctrl && selected < len => Action::TogglePin,
        MenuKey::Escape => Action::Close,
        _ => Action::None,
    }
}

/// Angolo in alto a sinistra della finestra, tutta dentro l'area (sinistra, alto, destra, basso).
pub fn place(cursor: (i32, i32), size: (i32, i32), area: (i32, i32, i32, i32)) -> (i32, i32) {
    (
        cursor.0.min(area.2 - size.0).max(area.0),
        cursor.1.min(area.3 - size.1).max(area.1),
    )
}
