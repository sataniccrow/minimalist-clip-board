use minimalist_clip_board_core::*;
use std::cell::RefCell;
use std::io;
use std::rc::Rc;

#[derive(Default)]
struct State {
    clip: Option<Content>,
    own: bool,
    sensitive: bool,
    source: Option<String>,
    paste: Option<PasteError>,
    calls: Vec<String>,
}
#[derive(Clone, Default)]
struct Fake(Rc<RefCell<State>>);

impl Platform for Fake {
    fn read(&self, max: u64) -> io::Result<Read> {
        let mut s = self.0.borrow_mut();
        s.calls.push("read".into());
        Ok(match &s.clip {
            _ if s.sensitive => Read::Sensitive,
            _ if s.own => Read::Own,
            Some(c) if c.size() > max => Read::TooLarge,
            Some(c) => Read::Content(c.clone()),
            None => Read::Unsupported,
        })
    }
    fn write(&self, c: &Content) -> io::Result<()> {
        let mut s = self.0.borrow_mut();
        s.calls.push("write".into());
        s.clip = Some(c.clone());
        s.own = true;
        Ok(())
    }
    fn source_app(&self) -> Option<String> {
        self.0.borrow().source.clone()
    }
    fn paste_into(&self, t: Target) -> Result<(), PasteError> {
        let mut s = self.0.borrow_mut();
        s.calls.push(format!("paste {}", t.0));
        s.paste.map_or(Ok(()), Err)
    }
}

fn rich(s: &str) -> Content {
    Content::Text { plain: s.into(), html: Some(format!("<b>{s}</b>")), rtf: Some(vec![7]) }
}
fn new(set: Settings) -> (tempfile::TempDir, Fake, Controller<Fake>) {
    let d = tempfile::tempdir().unwrap();
    let f = Fake::default();
    let c = Controller::new(Store::open(&d.path().join("a.db")).unwrap(), set, f.clone());
    (d, f, c)
}
fn copy(f: &Fake, c: &mut Controller<Fake>, v: Content) -> bool {
    f.0.borrow_mut().clip = Some(v);
    f.0.borrow_mut().own = false;
    c.on_clipboard_change(1).unwrap()
}
fn labels(c: &Controller<Fake>) -> Vec<String> {
    c.store().list("", Lang::En).unwrap().into_iter().map(|i| i.label).collect()
}

#[test]
fn choose_writes_then_pastes_and_promotes() {
    let (_d, f, mut c) = new(Settings::default());
    copy(&f, &mut c, rich("A"));
    copy(&f, &mut c, rich("B"));
    let a = c.store().list("A", Lang::En).unwrap()[0].id;
    f.0.borrow_mut().calls.clear();
    assert_eq!(c.choose(a, false, Some(Target(5)), 2).unwrap(), Outcome::Pasted);
    assert_eq!(f.0.borrow().calls, ["write", "paste 5"]);
    assert_eq!(f.0.borrow().clip, Some(rich("A")));
    assert_eq!(labels(&c), ["A", "B"]);
}

#[test]
fn plain_paste_does_not_touch_the_original() {
    let (_d, f, mut c) = new(Settings::default());
    copy(&f, &mut c, rich("A"));
    let a = c.store().list("", Lang::En).unwrap()[0].id;
    c.choose(a, true, Some(Target(5)), 2).unwrap();
    assert_eq!(f.0.borrow().clip, Some(Content::Text { plain: "A".into(), html: None, rtf: None }));
    assert!(!c.on_clipboard_change(3).unwrap());
    assert_eq!(c.store().load(a).unwrap(), Some(rich("A")));
    assert_eq!(labels(&c), ["A"]);
}

#[test]
fn failed_paste_leaves_item_on_clipboard() {
    let (_d, f, mut c) = new(Settings::default());
    copy(&f, &mut c, rich("A"));
    let a = c.store().list("", Lang::En).unwrap()[0].id;
    f.0.borrow_mut().paste = Some(PasteError::Elevated);
    assert_eq!(c.choose(a, false, Some(Target(5)), 2).unwrap(), Outcome::LeftOnClipboard(Some(PasteError::Elevated)));
    assert_eq!(f.0.borrow().clip, Some(rich("A")));
    assert_eq!(c.choose(a, false, None, 2).unwrap(), Outcome::LeftOnClipboard(None));
}

#[test]
fn missing_file_changes_nothing() {
    let (d, f, mut c) = new(Settings::default());
    let p = d.path().join("doc.txt");
    std::fs::write(&p, "x").unwrap();
    copy(&f, &mut c, Content::Files(vec![d.path().into(), p.clone()]));
    let id = c.store().list("", Lang::En).unwrap()[0].id;
    std::fs::remove_file(p).unwrap();
    copy(&f, &mut c, rich("other"));
    f.0.borrow_mut().calls.clear();
    assert_eq!(c.choose(id, false, Some(Target(5)), 2).unwrap(), Outcome::Missing);
    assert!(f.0.borrow().calls.is_empty());
    assert_eq!(labels(&c)[0], "other");
}

#[test]
fn excluded_app_is_not_even_read() {
    let (_d, f, mut c) = new(Settings { excluded_apps: vec!["KeePass.exe".into()], ..Default::default() });
    f.0.borrow_mut().source = Some("keepass.EXE".into());
    assert!(!copy(&f, &mut c, rich("secret")));
    assert!(labels(&c).is_empty() && f.0.borrow().calls.is_empty());
}

#[test]
fn sensitive_and_too_large_are_skipped() {
    let (_d, f, mut c) = new(Settings { max_item_mb: 1, ..Default::default() });
    assert!(!copy(&f, &mut c, rich(&"x".repeat(1_100_000))));
    f.0.borrow_mut().sensitive = true;
    assert!(!copy(&f, &mut c, rich("secret")));
    assert!(labels(&c).is_empty());
}

#[test]
fn count_limit_applies_to_each_copy() {
    let (_d, f, mut c) = new(Settings { max_items: 2, ..Default::default() });
    for t in ["1", "2", "3"] {
        copy(&f, &mut c, rich(t));
    }
    assert_eq!(labels(&c), ["3", "2"]);
}

#[test]
fn tick_cleans_once_a_day() {
    let day = 86_400_000;
    let (_d, f, mut c) = new(Settings::default());
    copy(&f, &mut c, rich("old"));
    assert!(c.tick(40 * day).unwrap());
    assert!(labels(&c).is_empty());
    assert!(!c.tick(40 * day + 1).unwrap());
}
