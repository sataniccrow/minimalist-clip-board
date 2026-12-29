use minimalist_clip_board_core::{Content, ItemId, Store};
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
    s.list(q).unwrap().into_iter().map(|i| i.label).collect()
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

#[test]
fn labels_and_kinds() {
    let (_d, mut s) = new();
    let mut kind = |c: Content| {
        s.record(&c, 1).unwrap();
        let i = s.list("").unwrap().remove(0);
        (i.label, i.kind)
    };
    let file = |p: &str| Content::Files(vec![PathBuf::from(p)]);
    assert_eq!(kind(Content::Image { png: vec![1], width: 800, height: 600 }).0, "Immagine, 800×600");
    assert_eq!(kind(file(r"C:\x\fatture.XLSX")), ("fatture.XLSX".into(), "Excel".into()));
    assert_eq!(kind(file(r"C:\x\backup.7z")).1, "Archivio");
    assert_eq!(kind(file(r"C:\x\dati.qwe")).1, "File QWE");
    assert_eq!(kind(file(r"C:\x\LEGGIMI")).1, "File");
    assert_eq!(kind(Content::Files(vec!["/tmp/a.txt".into(), "/tmp/b.txt".into()])).0, "a.txt e un altro");
    assert_eq!(kind(Content::Files(vec!["/a".into(), "/b".into(), "/c".into()])).0, "a e altri 2");
    assert_eq!(kind(text("\n\n   Titolo  \nresto")).0, "Titolo");
    assert_eq!(kind(text("   \n ")).0, "(spazi)");
    assert_eq!(kind(text(&"è".repeat(500))).0.chars().count(), 200);
}

#[test]
fn folder_kind() {
    let (d, mut s) = new();
    s.record(&Content::Files(vec![d.path().to_path_buf()]), 1).unwrap();
    assert_eq!(s.list("").unwrap()[0].kind, "Cartella");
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
    let got: Vec<_> = s.list("").unwrap().into_iter().map(|i| (i.label, i.pinned)).collect();
    assert_eq!(got, [("B".to_string(), false), ("A".to_string(), true)]);
}

/// Processo figlio di `survives_kill`: conferma ogni elemento dopo averlo salvato.
#[test]
#[ignore]
fn child_writer() {
    let Ok(db) = std::env::var("APPUNTI_DB") else { return };
    let mut s = Store::open(db.as_ref()).unwrap();
    let mut err = std::io::stderr();
    for i in 0.. {
        s.record(&text(&format!("elemento {i} {}", "x".repeat(5000))), i).unwrap();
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
        assert!(s.list("").unwrap().len() as i64 > last);
    }
}

/// Un file rovinato solo in parte si apre, ma poi ogni operazione fallisce:
/// va riconosciuto all'apertura, o sembrerebbe una cronologia vuota.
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
    // Una cartella al posto del file è un errore, ma non una cronologia rovinata.
    assert!(!Store::open(d.path()).err().unwrap().is_corrupt());
}
