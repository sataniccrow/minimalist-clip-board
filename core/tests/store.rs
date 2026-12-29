use minimalist_clip_board_core::{Content, ItemId, Lang, Store};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;

fn text(s: &str) -> Content {
    Content::Text { plain: s.into(), html: None, rtf: None }
}
fn new() -> (tempfile::TempDir, Store) {
    let d = tempfile::tempdir().unwrap();
    let s = Store::open(&d.path().join("a.db")).unwrap();
    (d, s)
}
fn labels(s: &Store, q: &str) -> Vec<String> {
    s.list(q, Lang::En).unwrap().into_iter().map(|i| i.label).collect()
}

#[test]
fn newest_first() {
    let (_d, mut s) = new();
    for (i, t) in ["A", "B", "C"].iter().enumerate() {
        s.record(&text(t), i as i64).unwrap();
    }
    assert_eq!(labels(&s, ""), ["C", "B", "A"]);
}

#[test]
fn promote_moves_to_top() {
    let (_d, mut s) = new();
    let a = s.record(&text("A"), 1).unwrap();
    s.record(&text("B"), 2).unwrap();
    s.record(&text("C"), 3).unwrap();
    s.promote(a, 4).unwrap();
    assert_eq!(labels(&s, ""), ["A", "C", "B"]);
}

#[test]
fn duplicate_is_promoted_and_keeps_newest_formats() {
    let (_d, mut s) = new();
    let a = s.record(&text("A"), 1).unwrap();
    s.record(&text("B"), 2).unwrap();
    let rich = Content::Text { plain: "A".into(), html: Some("<b>A</b>".into()), rtf: None };
    assert_eq!(s.record(&rich, 3).unwrap(), a);
    assert_eq!(labels(&s, ""), ["A", "B"]);
    assert_eq!(s.load(a).unwrap(), Some(rich));
}

#[test]
fn order_survives_clock_going_back() {
    let (_d, mut s) = new();
    s.record(&text("A"), 1000).unwrap();
    s.record(&text("B"), 10).unwrap();
    assert_eq!(labels(&s, ""), ["B", "A"]);
}

#[test]
fn formats_round_trip() {
    let (_d, mut s) = new();
    for c in [
        Content::Text { plain: "è\0fine".into(), html: Some("<i>è</i>".into()), rtf: Some(vec![0, 1, 255]) },
        Content::Image { png: vec![1, 2, 3], width: 800, height: 600 },
        Content::Files(vec![PathBuf::from(r"C:\Città nuova\a.txt"), PathBuf::from(r"D:\b")]),
    ] {
        let id = s.record(&c, 1).unwrap();
        assert_eq!(s.load(id).unwrap(), Some(c));
    }
    assert_eq!(s.load(ItemId(999)).unwrap(), None);
}

#[test]
fn without_styles_keeps_plain() {
    let c = Content::Text { plain: "A".into(), html: Some("x".into()), rtf: Some(vec![1]) };
    assert_eq!(c.without_styles(), text("A"));
    let i = Content::Image { png: vec![1], width: 1, height: 1 };
    assert_eq!(i.clone().without_styles(), i);
}

#[test]
fn search_ignores_case() {
    let (_d, mut s) = new();
    s.record(&text("Fattura 124 del 12/12"), 1).unwrap();
    s.record(&text("prima riga\necco perché"), 2).unwrap();
    assert_eq!(labels(&s, "FATTURA 124"), ["Fattura 124 del 12/12"]);
    assert_eq!(labels(&s, "PERCHÉ"), ["prima riga"]);
}

#[test]
fn search_matches_file_name() {
    let (_d, mut s) = new();
    s.record(&Content::Files(vec![PathBuf::from(r"C:\Documenti\fatture.xlsx")]), 1).unwrap();
    assert_eq!(labels(&s, "fatt"), ["fatture.xlsx"]);
}

#[test]
fn search_wildcards_are_literal() {
    let (_d, mut s) = new();
    s.record(&text("1000"), 1).unwrap();
    s.record(&text("sconto 100%"), 2).unwrap();
    assert_eq!(labels(&s, "100%"), ["sconto 100%"]);
    assert!(labels(&s, "1_00").is_empty());
}

/// (label, kind) of the newest item, in English and in Italian.
fn newest(s: &Store) -> [(String, String); 2] {
    [Lang::En, Lang::It].map(|l| {
        let i = s.list("", l).unwrap().remove(0);
        (i.label, i.kind)
    })
}

#[test]
fn labels_and_kinds() {
    let (_d, mut s) = new();
    let mut check = |c: Content, en: (&str, &str), it: (&str, &str)| {
        s.record(&c, 1).unwrap();
        assert_eq!(newest(&s), [en, it].map(|(a, b)| (a.to_string(), b.to_string())));
    };
    let files = |p: &[&str]| Content::Files(p.iter().map(PathBuf::from).collect());
    check(Content::Image { png: vec![1], width: 800, height: 600 }, ("Image, 800×600", "Image"), ("Immagine, 800×600", "Immagine"));
    check(files(&[r"C:\x\invoices.XLSX"]), ("invoices.XLSX", "Excel"), ("invoices.XLSX", "Excel"));
    check(files(&[r"C:\x\backup.7z"]), ("backup.7z", "Archive"), ("backup.7z", "Archivio"));
    check(files(&[r"C:\x\data.qwe"]), ("data.qwe", "QWE file"), ("data.qwe", "File QWE"));
    check(files(&[r"C:\x\README"]), ("README", "File"), ("README", "File"));
    check(files(&["/tmp/a.txt", "/tmp/b.txt"]), ("a.txt and 1 more", "2 files"), ("a.txt e un altro", "2 file"));
    check(files(&["/a", "/b", "/c"]), ("a and 2 more", "3 files"), ("a e altri 2", "3 file"));
    check(text("\n\n   Title  \nrest"), ("Title", ""), ("Title", ""));
    check(text("   \n "), ("(blank)", ""), ("(spazi)", ""));
    let long = "è".repeat(200);
    check(text(&"è".repeat(500)), (&long, ""), (&long, ""));
}

#[test]
fn folder_kind() {
    let (d, mut s) = new();
    s.record(&Content::Files(vec![d.path().to_path_buf()]), 1).unwrap();
    assert_eq!(newest(&s).map(|i| i.1), ["Folder", "Cartella"]);
}

#[test]
fn images_are_found_in_both_languages() {
    let (_d, mut s) = new();
    s.record(&Content::Image { png: vec![1], width: 800, height: 600 }, 1).unwrap();
    for q in ["image", "Immagine", "800×600"] {
        assert_eq!(labels(&s, q), ["Image, 800×600"], "{q}");
    }
}

/// Histories written when the interface was only in Italian follow the current language too.
#[test]
fn history_from_italian_only_version() {
    let (d, mut s) = new();
    s.record(&Content::Files(vec![PathBuf::from(r"C:\Photos")]), 1).unwrap();
    s.record(&Content::Image { png: vec![1], width: 8, height: 6 }, 2).unwrap();
    drop(s);
    let p = d.path().join("a.db");
    let db = rusqlite::Connection::open(&p).unwrap();
    db.execute_batch(
        "UPDATE items SET label='Immagine, 8×6', kind='Immagine', search='immagine, 8×6' WHERE width IS NOT NULL;
         UPDATE items SET label='Photos', kind='Cartella' WHERE paths IS NOT NULL;",
    )
    .unwrap();
    drop(db);
    let s = Store::open(&p).unwrap();
    let got = |l| s.list("", l).unwrap().into_iter().map(|i| (i.label, i.kind)).collect::<Vec<_>>();
    assert_eq!(got(Lang::En), [("Image, 8×6".into(), "Image".into()), ("Photos".into(), "Folder".to_string())]);
    assert_eq!(got(Lang::It), [("Immagine, 8×6".into(), "Immagine".into()), ("Photos".into(), "Cartella".to_string())]);
    assert_eq!((labels(&s, "image").len(), labels(&s, "immagine").len()), (1, 1));
}

#[test]
fn delete_removes_only_that_item() {
    let (_d, mut s) = new();
    let a = s.record(&text("A"), 1).unwrap();
    s.record(&text("B"), 2).unwrap();
    s.delete(a).unwrap();
    assert_eq!(labels(&s, ""), ["B"]);
}

#[test]
fn reopen_keeps_items() {
    let (d, mut s) = new();
    let a = s.record(&text("A"), 1).unwrap();
    s.record(&text("B"), 2).unwrap();
    s.set_pinned(a, true).unwrap();
    drop(s);
    let s = Store::open(&d.path().join("a.db")).unwrap();
    let got: Vec<_> = s.list("", Lang::En).unwrap().into_iter().map(|i| (i.label, i.pinned)).collect();
    assert_eq!(got, [("B".to_string(), false), ("A".to_string(), true)]);
}

/// Child process of `survives_kill`: confirms each item after saving it.
#[test]
#[ignore]
fn child_writer() {
    let Ok(db) = std::env::var("APPUNTI_DB") else { return };
    let mut s = Store::open(db.as_ref()).unwrap();
    let mut err = std::io::stderr();
    for i in 0.. {
        s.record(&text(&format!("item {i} {}", "x".repeat(5000))), i).unwrap();
        writeln!(err, "OK {i}").unwrap();
    }
}

#[test]
fn survives_kill() {
    let d = tempfile::tempdir().unwrap();
    let db = d.path().join("a.db");
    for _ in 0..5 {
        let mut child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "child_writer", "--ignored", "--nocapture"])
            .env("APPUNTI_DB", &db)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut out = BufReader::new(child.stderr.take().unwrap()).lines();
        let mut last = 0;
        for l in out.by_ref() {
            if let Some(n) = l.unwrap().strip_prefix("OK ") {
                last = n.parse().unwrap();
                if last >= 60 { break }
            }
        }
        child.kill().unwrap();
        child.wait().unwrap();
        let s = Store::open(&db).unwrap();
        assert!(s.is_intact().unwrap());
        assert!(s.list("", Lang::En).unwrap().len() as i64 > last);
    }
}

/// A partly damaged file opens, but then every operation fails:
/// it must be detected when opening, or it would look like an empty history.
#[test]
fn damaged_file_is_reported_at_open() {
    let (d, mut s) = new();
    for i in 0..200 {
        s.record(&text(&format!("{i} {}", "x".repeat(3000))), i).unwrap();
    }
    drop(s);
    let p = d.path().join("a.db");
    let mut b = std::fs::read(&p).unwrap();
    let n = b.len();
    b[8192..n / 2].fill(0xAB);
    std::fs::write(&p, b).unwrap();
    assert!(Store::open(&p).err().unwrap().is_corrupt());

    std::fs::write(&p, "non è un database, ma è abbastanza lungo da sembrare qualcosa".repeat(50)).unwrap();
    assert!(Store::open(&p).err().unwrap().is_corrupt());
    // A folder in place of the file is an error, but not a damaged history.
    assert!(!Store::open(d.path()).err().unwrap().is_corrupt());
}
