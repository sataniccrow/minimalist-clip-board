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

    /// Identifica i duplicati. Per il testo conta solo ciò che si legge, non gli stili.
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

    pub(crate) fn label(&self) -> String {
        match self {
            Content::Text { plain, .. } => plain
                .lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map_or_else(|| "(spazi)".into(), |l| l.chars().take(LABEL_CHARS).collect()),
            Content::Image { width, height, .. } => format!("Immagine, {width}×{height}"),
            Content::Files(paths) => {
                let first = paths.first().map(|p| file_name(p)).unwrap_or_default();
                match paths.len() {
                    0 | 1 => first,
                    2 => format!("{first} e un altro"),
                    n => format!("{first} e altri {}", n - 1),
                }
            }
        }
    }

    pub(crate) fn kind(&self) -> String {
        match self {
            Content::Text { .. } => String::new(),
            Content::Image { .. } => "Immagine".into(),
            Content::Files(p) if p.len() == 1 => file_kind(&p[0]),
            Content::Files(p) => format!("{} file", p.len()),
        }
    }

    pub(crate) fn search_text(&self) -> String {
        match self {
            Content::Text { plain, .. } => plain.to_lowercase(),
            Content::Image { .. } => self.label().to_lowercase(),
            Content::Files(p) => {
                p.iter().map(|p| file_name(p).to_lowercase()).collect::<Vec<_>>().join("\n")
            }
        }
    }
}

/// Accetta entrambi i separatori, perché i percorsi Windows si leggano ovunque.
fn file_name(p: &Path) -> String {
    let s = p.to_string_lossy();
    let t = s.trim_end_matches(['/', '\\']);
    match t.rsplit(['/', '\\']).next() {
        Some(n) if !n.is_empty() => n.into(),
        _ => s.into_owned(),
    }
}

fn file_kind(p: &Path) -> String {
    if p.is_dir() {
        return "Cartella".into();
    }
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
        "txt" | "md" | "log" => "Testo",
        "zip" | "7z" | "rar" | "gz" | "tar" => "Archivio",
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "svg" => "Immagine",
        "mp3" | "wav" | "flac" | "ogg" | "m4a" => "Audio",
        "mp4" | "mkv" | "avi" | "mov" | "webm" => "Video",
        "exe" | "msi" => "Programma",
        other => return format!("File {}", other.to_uppercase()),
    }
    .into()
}
