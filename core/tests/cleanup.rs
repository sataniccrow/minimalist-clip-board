use minimalist_clip_board_core::{cleanup_due, Content, Lang, Settings, Store};

const DAY: i64 = 86_400_000;
fn text(s: &str) -> Content {
    Content::Text { plain: s.into(), html: None, rtf: None }
}
fn new() -> (tempfile::TempDir, Store) {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(&d.path().join("a.db")).unwrap();
    (d, s)
}
fn labels(s: &Store) -> Vec<String> {
    s.list("", Lang::En).unwrap().into_iter().map(|i| i.label).collect()
}

#[test]
fn count_removes_oldest() {
    let (_d, mut s) = new();
    for (i, t) in ["1", "2", "3", "4", "5"].iter().enumerate() {
        s.record(&text(t), i as i64).unwrap();
    }
    assert_eq!(s.enforce_count(3).unwrap(), 2);
    assert_eq!(labels(&s), ["5", "4", "3"]);
}

#[test]
fn pinned_exempt() {
    let (_d, mut s) = new();
    let p = s.record(&text(&format!("pinned {}", "x".repeat(2_000_000))), 0).unwrap();
    s.set_pinned(p, true).unwrap();
    s.record(&text("B"), 99 * DAY).unwrap();
    s.enforce_count(1).unwrap();
    let set = Settings { max_age_days: 1, max_total_mb: 1, ..Default::default() };
    s.cleanup(&set, 99 * DAY).unwrap();
    assert_eq!(s.list("", Lang::En).unwrap().len(), 2);
}

#[test]
fn age_boundary() {
    let (_d, mut s) = new();
    s.record(&text("expired"), 0).unwrap();
    s.record(&text("limit"), 1).unwrap();
    assert_eq!(s.cleanup(&Settings::default(), 30 * DAY + 1).unwrap(), 1);
    assert_eq!(labels(&s), ["limit"]);
}

#[test]
fn promote_resets_age() {
    let (_d, mut s) = new();
    let a = s.record(&text("A"), 0).unwrap();
    s.promote(a, 29 * DAY).unwrap();
    s.cleanup(&Settings::default(), 58 * DAY).unwrap();
    assert_eq!(labels(&s), ["A"]);
}

#[test]
fn total_size_removes_oldest_and_shrinks_file() {
    let (d, mut s) = new();
    for i in 0..5u8 {
        s.record(&Content::Image { png: vec![i; 900_000], width: i as u32, height: 1 }, 0).unwrap();
    }
    let size = || -> u64 {
        std::fs::read_dir(d.path()).unwrap().map(|f| f.unwrap().metadata().unwrap().len()).sum()
    };
    let before = size();
    let set = Settings { max_total_mb: 2, ..Default::default() };
    assert_eq!(s.cleanup(&set, 1).unwrap(), 3);
    assert_eq!(labels(&s), ["Image, 4×1", "Image, 3×1"]);
    assert!(before > 4_500_000 && size() < 2_500_000, "{before} -> {}", size());
}

#[test]
fn due() {
    let h = DAY / 24;
    assert!(cleanup_due(None, 5, Some(1)));
    assert!(!cleanup_due(Some(0), 23 * h, Some(1)));
    assert!(cleanup_due(Some(0), 24 * h, Some(1)));
    assert!(!cleanup_due(Some(0), 24 * h, Some(7)));
    assert!(!cleanup_due(None, 5, None));
}

#[test]
fn due_once_after_long_off() {
    let (_d, mut s) = new();
    let now = 10 * DAY;
    assert!(cleanup_due(Some(0), now, Some(1)));
    s.cleanup(&Settings::default(), now).unwrap();
    assert!(!cleanup_due(s.last_cleanup().unwrap(), now + 1, Some(1)));
}

/// Clock set ahead and then corrected: cleanup must not stay stuck for years
/// nor delete what appears to be "in the future".
#[test]
fn clock_back() {
    let (_d, mut s) = new();
    s.record(&text("future"), 900 * DAY).unwrap();
    assert!(cleanup_due(Some(900 * DAY), 10 * DAY, Some(1)));
    assert_eq!(s.cleanup(&Settings::default(), 10 * DAY).unwrap(), 0);
    assert!(!cleanup_due(s.last_cleanup().unwrap(), 10 * DAY + 1, Some(1)));
}

#[test]
fn clear_keeps_pinned() {
    let (_d, mut s) = new();
    let a = s.record(&text("A"), 0).unwrap();
    s.record(&text("B"), 0).unwrap();
    s.set_pinned(a, true).unwrap();
    s.clear().unwrap();
    assert_eq!(labels(&s), ["A"]);
}

#[test]
fn clear_all_removes_pinned_too_and_leaves_nothing_on_disk() {
    let (d, mut s) = new();
    let a = s.record(&text("SEGRETO-FISSATO"), 0).unwrap();
    s.record(&text("SEGRETO-NORMALE"), 0).unwrap();
    s.set_pinned(a, true).unwrap();
    s.clear_all().unwrap();
    assert!(labels(&s).is_empty());
    assert!(!on_disk(&d, "SEGRETO"));
    s.record(&text("new"), 1).unwrap();
    assert_eq!(labels(&s), ["new"]);
}

fn on_disk(d: &tempfile::TempDir, what: &str) -> bool {
    std::fs::read_dir(d.path()).unwrap().any(|f| {
        let b = std::fs::read(f.unwrap().path()).unwrap();
        b.windows(what.len()).any(|w| w == what.as_bytes())
    })
}

/// Someone who deletes a password expects it to be unreadable on disk.
#[test]
fn deleted_items_leave_nothing_on_disk() {
    let (d, mut s) = new();
    let a = s.record(&text("SEGRETO-UNO"), 0).unwrap();
    assert!(on_disk(&d, "SEGRETO-UNO"));
    s.delete(a).unwrap();
    assert!(!on_disk(&d, "SEGRETO-UNO"));
    s.record(&text("SEGRETO-DUE"), 0).unwrap();
    s.record(&text("other"), 0).unwrap();
    s.enforce_count(1).unwrap();
    assert!(!on_disk(&d, "SEGRETO-DUE"));
}
