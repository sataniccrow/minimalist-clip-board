use crate::Lang;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

const LABEL_CHARS: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Text { plain: String, html: Option<String>, rtf: Option<Vec<u8>> },
    Image { png: Vec<u8>, width: u32, height: u32 },
    Files(Vec<PathBuf>),
}

impl Content {
    pub fn size(&self) -> u64 {
        (match self {
            Content::Text { plain, html, rtf } => {
                plain.len() + html.as_ref().map_or(0, String::len) + rtf.as_ref().map_or(0, Vec::len)
            }
            Content::Image { png, .. } => png.len(),
            Content::Files(p) => p.iter().map(|p| p.as_os_str().len()).sum(),
        }) as u64
    }

    /// Identifies duplicates. For text only what you read counts, not the styles.
    pub fn hash(&self) -> [u8; 32] {
        let mut h = Sha256::new();
        match self {
            Content::Text { plain, .. } => {
                h.update(b"T");
                h.update(plain);
            }
            Content::Image { png, .. } => {
                h.update(b"I");
                h.update(png);
            }
            Content::Files(paths) => {
                h.update(b"F");
                for p in paths {
                    h.update(p.to_string_lossy().as_bytes());
                    h.update([0]);
                }
            }
        }
        h.finalize().into()
    }

    pub fn without_styles(self) -> Content {
        match self {
            Content::Text { plain, .. } => Content::Text { plain, html: None, rtf: None },
            other => other,
        }
    }

    /// Text shown in the list. Empty for blank text, images and files: the store
    /// builds those in the current language.
    pub(crate) fn label(&self) -> String {
        let Content::Text { plain, .. } = self else { return String::new() };
        let first = plain.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
        first.chars().take(LABEL_CHARS).collect()
    }

    /// Only what cannot be worked out later: whether it was a folder.
    pub(crate) fn stored_kind(&self) -> &'static str {
        match self {
            Content::Files(p) if p.len() == 1 && p[0].is_dir() => FOLDER,
            _ => "",
        }
    }

    pub(crate) fn search_text(&self) -> String {
        match self {
            Content::Text { plain, .. } => plain.to_lowercase(),
            Content::Image { width, height, .. } => {
                [Lang::En, Lang::It].map(|l| image_label(*width, *height, l).to_lowercase()).join("\n")
            }
            Content::Files(p) => {
                p.iter().map(|p| file_name(p).to_lowercase()).collect::<Vec<_>>().join("\n")
            }
        }
    }
}

pub(crate) const FOLDER: &str = "Folder";
/// Value written by versions with an Italian-only interface.
pub(crate) const FOLDER_BEFORE: &str = "Cartella";

pub(crate) fn image_label(width: u32, height: u32, lang: Lang) -> String {
    format!("{}, {width}×{height}", lang.pick("Image", "Immagine"))
}

pub(crate) fn files_label(paths: &[PathBuf], lang: Lang) -> String {
    let first = paths.first().map(|p| file_name(p)).unwrap_or_default();
    match (paths.len(), lang) {
        (0 | 1, _) => first,
        (2, Lang::En) => format!("{first} and 1 more"),
        (2, Lang::It) => format!("{first} e un altro"),
        (n, Lang::En) => format!("{first} and {} more", n - 1),
        (n, Lang::It) => format!("{first} e altri {}", n - 1),
    }
}

pub(crate) fn files_kind(paths: &[PathBuf], folder: bool, lang: Lang) -> String {
    match paths {
        [_] if folder => lang.pick("Folder", "Cartella").into(),
        [p] => file_kind(p, lang),
        _ => format!("{} {}", paths.len(), lang.pick("files", "file")),
    }
}

/// Accepts both separators, so Windows paths can be read everywhere.
fn file_name(p: &Path) -> String {
    let s = p.to_string_lossy();
    let t = s.trim_end_matches(['/', '\\']);
    match t.rsplit(['/', '\\']).next() {
        Some(n) if !n.is_empty() => n.into(),
        _ => s.into_owned(),
    }
}

fn file_kind(p: &Path, lang: Lang) -> String {
    let name = file_name(p);
    let ext = match name.rsplit_once('.') {
        Some((stem, e)) if !stem.is_empty() && !e.is_empty() => e.to_lowercase(),
        _ => return "File".into(),
    };
    match ext.as_str() {
        "xlsx" | "xls" | "xlsm" => "Excel",
        "docx" | "doc" => "Word",
        "pptx" | "ppt" => "PowerPoint",
        "pdf" => "PDF",
        "txt" | "md" | "log" => lang.pick("Text", "Testo"),
        "zip" | "7z" | "rar" | "gz" | "tar" => lang.pick("Archive", "Archivio"),
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" => lang.pick("Image", "Immagine"),
        "mp3" | "wav" | "flac" | "ogg" | "m4a" => "Audio",
        "mp4" | "mkv" | "avi" | "mov" | "webm" => "Video",
        "exe" | "msi" => lang.pick("Program", "Programma"),
        other => {
            let ext = other.to_uppercase();
            return lang.pick(format!("{ext} file"), format!("File {ext}"));
        }
    }
    .into()
}
