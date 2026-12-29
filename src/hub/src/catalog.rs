//! The apps the hub lists. Ready apps point at a portable build; the rest are planned converters
//! (formats still to be verified, see TODO.md).

use std::path::PathBuf;

use vf_core::i18n;

pub struct App {
    pub id: &'static str,
    pub name: &'static str,
    /// The ArtCraft engine doing the work.
    pub engine: &'static str,
    /// A second engine that travels inside the app (`inside_app` in `engines.json`).
    pub with: Option<&'static str>,
    pub color: [u8; 3],
    /// The same colour as ink on paper, for the light look (dark enough to read on white).
    pub ink: [u8; 3],
    /// Path of the exe inside a portable build: `<folder>/<exe>`. None while only planned.
    pub exe: Option<&'static str>,
    /// Whether a downloadable pack exists for it (the converters that are built, not the planned ones).
    pub pack: bool,
}

impl App {
    /// The one-line description under the name, in the chosen language.
    pub fn tagline(&self) -> String {
        i18n::t(&format!("hub.app.{}.tagline", self.id))
    }

    /// The short paragraph on the card, in the chosen language.
    pub fn blurb(&self) -> String {
        i18n::t(&format!("hub.app.{}.blurb", self.id))
    }
}

pub const APPS: &[App] = &[
    App {
        id: "dwg-to-pdf",
        name: "DWG to PDF",
        engine: "CADCraft",
        with: None,
        color: [0x3f, 0xd6, 0xb8],
        ink: [0x0b, 0x6f, 0x61],
        exe: Some("DWG2PDF-portable/DWG2PDF.exe"),
        pack: true,
    },
    App {
        id: "word-to-pdf",
        name: "Word to PDF",
        engine: "WordCraft",
        with: None,
        color: [0x2d, 0x81, 0xff],
        ink: [0x1b, 0x55, 0xb8],
        exe: Some("WORD2PDF-portable/WORD2PDF.exe"),
        pack: true,
    },
    App {
        id: "excel-to-pdf",
        name: "Excel to PDF",
        engine: "GridCraft",
        with: None,
        color: [0x4a, 0xd2, 0x7a],
        ink: [0x1d, 0x7a, 0x43],
        exe: None,
        pack: true,
    },
    App {
        id: "slides-to-pdf",
        name: "Slides to PDF",
        engine: "DeckCraft",
        with: None,
        color: [0xff, 0xc1, 0x4d],
        ink: [0x8a, 0x5a, 0x00],
        exe: None,
        pack: true,
    },
    App {
        id: "pdf-tools",
        name: "PDF Tools",
        engine: "PdfCraft",
        with: None,
        color: [0xff, 0x62, 0x59],
        ink: [0xb0, 0x2d, 0x26],
        exe: None,
        pack: true,
    },
    App {
        id: "image-converter",
        name: "Image Converter",
        engine: "PhotoCraft",
        with: None,
        color: [0xb0, 0x8c, 0xff],
        ink: [0x5b, 0x3b, 0xb0],
        exe: None,
        pack: true,
    },
    App {
        id: "vector-converter",
        name: "Vector Converter",
        engine: "VectorCraft",
        with: None,
        color: [0x8f, 0x9b, 0xff],
        ink: [0x34, 0x3f, 0xa6],
        exe: None,
        pack: true,
    },
    App {
        id: "audio-converter",
        name: "Audio Converter",
        engine: "SoundCraft",
        with: None,
        color: [0xff, 0x7a, 0xc8],
        ink: [0xa3, 0x24, 0x6f],
        exe: None,
        pack: true,
    },
    App {
        id: "video-converter",
        name: "Video Converter",
        engine: "FilmCraft",
        with: None,
        color: [0x4d, 0xc8, 0xff],
        ink: [0x0d, 0x6c, 0x99],
        exe: None,
        pack: true,
    },
    App {
        id: "ebook-converter",
        name: "E-book Converter",
        engine: "WordCraft",
        with: Some("VectorCraft"),
        color: [0xe8, 0xb0, 0x5a],
        ink: [0x85, 0x56, 0x18],
        exe: None,
        pack: true,
    },
    App {
        id: "mail-converter",
        name: "Mail Converter",
        engine: "WordCraft",
        with: Some("MailCraft"),
        color: [0xff, 0x92, 0x40],
        ink: [0xa2, 0x4a, 0x0b],
        exe: None,
        pack: true,
    },
    App {
        id: "scan-to-text",
        name: "OCRoid",
        engine: "OCRoid",
        with: Some("PdfCraft"),
        color: [0xb4, 0xe0, 0x50],
        ink: [0x4d, 0x6b, 0x0c],
        exe: None,
        pack: true,
    },
];

/// The app that wears the "special" band: part of the suite, but born outside it, with a life of its own.
pub const SPECIAL: &str = "scan-to-text";

/// Looks for the portable build next to the hub (`apps/<folder>/<exe>`), or, in the source tree,
/// in the app's own `dist` folder.
pub fn locate(app: &App) -> Option<PathBuf> {
    let here = std::env::current_exe().ok()?;
    let rust_exe = vf_core::platform::exe(app.id);
    for base in here.parent()?.ancestors() {
        // Rust apps: `apps/<id>/<id>.exe` (`<id>` on Linux; in the source tree, the cargo release folder).
        let mut candidates = vec![base.join("apps").join(app.id).join(&rust_exe), base.join("target").join("release").join(&rust_exe)];
        // Python apps: `apps/<folder>/<exe>` or the app's own `dist` folder.
        if let Some(rel) = app.exe {
            candidates.push(base.join("apps").join(rel));
            candidates.push(base.join("legacy").join(app.id).join("dist").join(rel));
        }
        if let Some(found) = candidates.into_iter().find(|c| c.is_file()) {
            return Some(found);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    const CATALOG: &str = include_str!("../assets/hub.tsv");

    /// Every key the hub's code asks for, found in the sources, must be in the catalog in all five languages,
    /// and every catalog key must be used (so a removed text does not linger untranslated).
    #[test]
    fn the_hub_catalog_is_complete_and_matches_the_code() {
        assert!(i18n::gaps(CATALOG).is_empty(), "missing translations: {:?}", i18n::gaps(CATALOG));
        let keys: Vec<&str> = CATALOG.lines().skip(1).filter_map(|l| l.split('\t').next()).collect();
        // the route labels are shared with the drop bar, so they are in the windows' common catalog
        let shared: Vec<&str> = vf_ui::shell::SHELL_CATALOG.lines().skip(1).filter_map(|l| l.split('\t').next()).collect();
        // catalog.rs last: the split('"') below has one quote, which would shift every file after it
        let sources = [include_str!("main.rs"), include_str!("settings.rs"), include_str!("recipes.rs"), include_str!("menu.rs"), include_str!("whatsnew.rs"), include_str!("catalog.rs")].join("\n");
        let mut used: Vec<String> = Vec::new();
        for part in sources.split('"').skip(1).step_by(2) {
            if ["hub.", "rec.", "menu.", "tray."].iter().any(|p| part.starts_with(p)) && !part.ends_with(".rs") && !part.ends_with('.') && part.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) {
                used.push(part.to_owned());
            }
        }
        // built with format! in recipes.rs
        for kind in vf_core::recipe::Step::KINDS {
            used.push(format!("rec.step_{kind}"));
        }
        for level in vf_core::recipe::Level::ALL {
            used.push(format!("rec.level_{}", level.word()));
        }
        // built with format! in whatsnew.rs
        used.extend((1..=12).map(|m| format!("hub.month_{m}")));
        for app in APPS {
            used.push(format!("hub.app.{}.tagline", app.id));
            used.push(format!("hub.app.{}.blurb", app.id));
        }
        // route labels with words in them are translated (`routes::shown_label`); product names stay as they are
        const NAMES: [&str; 6] = ["Word (DOCX)", "PowerPoint (PPTX)", "MOV (ProRes)", "Excel (XLSX)", "OGG (Vorbis)", "WebM (AV1)"];
        for r in vf_core::routes::ROUTES {
            let words = r.label.split(|c: char| !c.is_ascii_alphabetic()).any(|w| w.len() > 1 && w.chars().any(|c| c.is_ascii_lowercase()) && w != "WebP");
            if words && !NAMES.contains(&r.label) {
                let key = vf_core::routes::label_key(r.label);
                if !used.contains(&key) {
                    used.push(key);
                }
            }
        }
        for key in &used {
            // the app keys are built with format!, so the placeholder form is not a real key
            if key.contains('{') {
                continue;
            }
            assert!(keys.contains(&key.as_str()) || (key.starts_with("route.") && shared.contains(&key.as_str())), "the code asks for {key}, which is not in hub.tsv");
        }
        for key in keys {
            // `key@linux` is the Linux wording of `key` (i18n::t picks it there): used when its key is
            let base = key.strip_suffix("@linux").unwrap_or(key);
            assert!(used.iter().any(|u| u == base), "{key} is in hub.tsv but no code uses it");
        }
    }
}
