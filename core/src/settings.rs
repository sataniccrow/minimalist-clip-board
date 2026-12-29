use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::path::{Path, PathBuf};
use std::io::Write;
use std::{fs, io};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub hotkey: String,
    pub plain_paste_key: String,
    pub max_items: u32,
    pub max_age_days: u32,
    pub max_total_mb: u32,
    pub max_item_mb: u32,
    /// `None` = pulizia disattivata, scritto come 0 nel file.
    #[serde(serialize_with = "zero_if_off", deserialize_with = "off_if_zero")]
    pub cleanup_every_days: Option<u32>,
    pub excluded_apps: Vec<String>,
    pub autostart: bool,
}

fn zero_if_off<S: Serializer>(v: &Option<u32>, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_u32(v.unwrap_or(0))
}
fn off_if_zero<'de, D: Deserializer<'de>>(d: D) -> Result<Option<u32>, D::Error> {
    Ok(Some(u32::deserialize(d)?).filter(|n| *n > 0))
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            hotkey: "Shift+Alt+V".into(),
            plain_paste_key: "Shift+Enter".into(),
            max_items: 500,
            max_age_days: 30,
            max_total_mb: 500,
            max_item_mb: 50,
            cleanup_every_days: Some(1),
            excluded_apps: Vec::new(),
            autostart: true,
        }
    }
}

impl Settings {
    /// Un file illeggibile non blocca il programma: si usano i valori iniziali,
    /// l'originale resta come `.bak` e il messaggio va mostrato all'utente.
    pub fn load(path: &Path) -> (Settings, Option<String>) {
        let problem = match fs::read_to_string(path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return (Settings::default(), None),
            Err(e) => e.to_string(),
            Ok(t) => match toml::from_str::<Settings>(&t) {
                Ok(s) => return (s.sane(), None),
                Err(e) => e.message().to_string(),
            },
        };
        let _ = fs::copy(path, with_suffix(path, "bak"));
        let msg = format!("Impostazioni illeggibili, uso i valori iniziali. L'originale è salvato con estensione .bak ({problem}).");
        (Settings::default(), Some(msg))
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let tmp = with_suffix(path, "tmp");
        let mut f = fs::File::create(&tmp)?;
        f.write_all(toml::to_string_pretty(self).map_err(io::Error::other)?.as_bytes())?;
        f.sync_all()?; // prima di sostituire l'originale
        drop(f);
        fs::rename(tmp, path)
    }

    fn sane(mut self) -> Self {
        for v in [&mut self.max_items, &mut self.max_age_days, &mut self.max_total_mb, &mut self.max_item_mb] {
            *v = (*v).max(1);
        }
        self
    }
}

fn with_suffix(p: &Path, s: &str) -> PathBuf {
    let mut o = p.as_os_str().to_owned();
    o.push(".");
    o.push(s);
    o.into()
}
