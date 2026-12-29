use minimalist_clip_board_core::{Lang, Settings};

#[test]
fn defaults() {
    let s = Settings::default();
    assert_eq!((s.hotkey.as_str(), s.plain_paste_key.as_str()), ("Shift+Alt+V", "Shift+Enter"));
    assert_eq!((s.max_items, s.max_age_days, s.max_total_mb, s.max_item_mb), (500, 30, 500, 50));
    assert_eq!(s.cleanup_every_days, Some(1));
    assert_eq!(s.language, Lang::En);
    assert!(s.excluded_apps.is_empty() && s.autostart);
}

#[test]
fn round_trip_including_cleanup_off() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("impostazioni.toml");
    let s = Settings { language: Lang::It, cleanup_every_days: None, max_items: 42, excluded_apps: vec!["keepass.exe".into()], ..Default::default() };
    s.save(&p).unwrap();
    assert_eq!(Settings::load(&p), (s, None));
}

#[test]
fn missing_file_and_missing_keys_use_defaults() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("i.toml");
    assert_eq!(Settings::load(&p), (Settings::default(), None));
    std::fs::write(&p, "max_items = 7").unwrap();
    assert_eq!(Settings::load(&p), (Settings { max_items: 7, ..Default::default() }, None));
}

#[test]
fn corrupt_settings() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("i.toml");
    std::fs::write(&p, "max_items = [[[").unwrap();
    let (s, msg) = Settings::load(&p);
    assert_eq!(s, Settings::default());
    assert!(msg.is_some());
    assert_eq!(std::fs::read_to_string(d.path().join("i.toml.bak")).unwrap(), "max_items = [[[");
}

/// A zero typed by hand would empty the history at every copy.
#[test]
fn zero_limits_are_raised_to_one() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("i.toml");
    std::fs::write(&p, "max_items=0\nmax_age_days=0\nmax_total_mb=0\nmax_item_mb=0\ncleanup_every_days=0").unwrap();
    let (s, _) = Settings::load(&p);
    assert_eq!((s.max_items, s.max_age_days, s.max_total_mb, s.max_item_mb, s.cleanup_every_days), (1, 1, 1, 1, None));
}

/// A language this version does not know must not reset the other settings.
#[test]
fn unknown_language_falls_back_to_english() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("i.toml");
    std::fs::write(&p, "language=\"fr\"\nmax_items=7").unwrap();
    assert_eq!(Settings::load(&p), (Settings { max_items: 7, ..Default::default() }, None));
    std::fs::write(&p, "language=\"IT\"").unwrap();
    assert_eq!(Settings::load(&p).0.language, Lang::It);
}
