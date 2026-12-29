use minimalist_clip_board_core::menu::{decide, place, Action::*, KeyPress, MenuKey as K};
use minimalist_clip_board_core::{Hotkey, Lang};

fn k(key: K) -> KeyPress {
    KeyPress { key, shift: false, ctrl: false }
}
fn shift(key: K) -> KeyPress {
    KeyPress { shift: true, ..k(key) }
}
fn ctrl(key: K) -> KeyPress {
    KeyPress { ctrl: true, ..k(key) }
}
const PLAIN: KeyPress = KeyPress { key: K::Enter, shift: true, ctrl: false };

#[test]
fn digits() {
    let d = |p, empty, len| decide(p, empty, 0, len, &PLAIN);
    assert_eq!(d(k(K::Digit(3)), true, 9), Paste { index: 2, plain: false });
    assert_eq!(d(shift(K::Digit(3)), true, 9), Paste { index: 2, plain: true });
    assert_eq!(d(k(K::Digit(3)), false, 9), None);
    assert_eq!(d(ctrl(K::Digit(3)), false, 9), Paste { index: 2, plain: false });
    assert_eq!(d(k(K::Digit(9)), true, 4), None);
    assert_eq!(d(k(K::Digit(0)), true, 9), None);
}

#[test]
fn enter_variants() {
    let d = |p, plain: &KeyPress| decide(p, false, 1, 3, plain);
    assert_eq!(d(k(K::Enter), &PLAIN), Paste { index: 1, plain: false });
    assert_eq!(d(shift(K::Enter), &PLAIN), Paste { index: 1, plain: true });
    let alt = ctrl(K::Enter);
    assert_eq!(d(ctrl(K::Enter), &alt), Paste { index: 1, plain: true });
    assert_eq!(d(shift(K::Enter), &alt), Paste { index: 1, plain: false });
    assert_eq!(decide(k(K::Enter), true, 0, 0, &PLAIN), None);
}

#[test]
fn other_keys() {
    let d = |p| decide(p, true, 0, 3, &PLAIN);
    assert_eq!(d(k(K::Escape)), Close);
    assert_eq!(d(k(K::Down)), Move(1));
    assert_eq!(d(k(K::Up)), Move(-1));
    assert_eq!(d(k(K::Delete)), Delete);
    // While searching, Del edits the text.
    assert_eq!(decide(k(K::Delete), false, 0, 3, &PLAIN), None);
    assert_eq!(decide(ctrl(K::Delete), false, 0, 3, &PLAIN), Delete);
    assert_eq!(d(ctrl(K::P)), TogglePin);
    assert_eq!(d(k(K::P)), None);
}

#[test]
fn place_stays_visible() {
    let area = (0, 0, 1920, 1040);
    assert_eq!(place((100, 100), (400, 300), area), (100, 100));
    assert_eq!(place((1900, 1030), (400, 300), area), (1520, 740));
    assert_eq!(place((-1900, 5), (400, 300), (-1920, 0, 0, 1080)), (-1900, 5));
    assert_eq!(place((-10, 5), (400, 300), (-1920, 0, 0, 1080)), (-400, 5));
    assert_eq!(place((50, 50), (400, 300), (0, 0, 300, 200)), (0, 0));
}

#[test]
fn hotkeys() {
    let h = Hotkey::parse("Shift+Alt+V").unwrap();
    assert!(h.shift && h.alt && !h.ctrl && !h.win && h.key == "V");
    assert_eq!(h.to_string(), "Shift+Alt+V");
    assert_eq!((h.label(Lang::En).as_str(), h.label(Lang::It).as_str()), ("Shift+Alt+V", "Maiusc+Alt+V"));
    assert_eq!(Hotkey::parse("ctrl + space").unwrap().to_string(), "Ctrl+Space");
    assert!(Hotkey::parse("F9").is_some());
    // Without Ctrl, Alt or Win it would block an ordinary key in every program.
    for bad in ["V", "Shift+V", "", "Ctrl", "Ctrl+Foo", "Ctrl+V"] {
        assert!(Hotkey::parse(bad).is_none(), "{bad}");
    }
}
