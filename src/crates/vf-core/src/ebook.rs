//! E-book conversions as the apps, the command line and the MCP server see them: a file in, a new file out.
//!
//! EPUB and Kindle files (AZW3, AZW, MOBI, PRC) are read in Rust (`epub.rs`, `mobi.rs`); so are text and HTML.
//! Word processor files and Markdown go through WordCraft to HTML first. EPUB, text and HTML are written in
//! Rust; PDF and DOCX are made by WordCraft from the book's HTML. Books with DRM are refused.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::drawing;
use crate::engine;
use crate::epub::{self, Book};
use crate::job::{self, Spec};
use crate::mobi;
use crate::pdfmerge;

/// Files read straight into a book, no engine needed.
pub const KINDLE_EXTS: &[&str] = &["azw3", "azw", "mobi", "prc", "kf8"];
/// Files that come to a book through WordCraft (word processor files and Markdown).
pub const WORDCRAFT_EXTS: &[&str] = &["docx", "doc", "odt", "rtf", "md"];
/// Everything the e-book converter takes.
pub const SOURCE_EXTS: &[&str] = &["epub", "azw3", "azw", "mobi", "prc", "kf8", "txt", "html", "htm", "xhtml", "md", "docx", "doc", "odt", "rtf"];

/// What a conversion makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Epub,
    Txt,
    Html,
    Pdf,
    Docx,
}

impl Kind {
    pub fn ext(self) -> &'static str {
        match self {
            Kind::Epub => "epub",
            Kind::Txt => "txt",
            Kind::Html => "html",
            Kind::Pdf => "pdf",
            Kind::Docx => "docx",
        }
    }

    pub fn from_ext(ext: &str) -> Option<Kind> {
        [Kind::Epub, Kind::Txt, Kind::Html, Kind::Pdf, Kind::Docx].into_iter().find(|k| k.ext() == ext)
    }

    /// Whether WordCraft is needed to make it.
    pub fn needs_wordcraft(self) -> bool {
        matches!(self, Kind::Pdf | Kind::Docx)
    }
}

fn lower_ext(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).map(str::to_lowercase).unwrap_or_default()
}

/// Text file bytes as text: UTF-8 (with or without a byte-order mark), else Windows-1252.
fn text_from_bytes(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(s) => s.trim_start_matches('\u{feff}').to_owned(),
        Err(_) => bytes.iter().map(|&b| char::from(b)).collect(),
    }
}

fn wordcraft_to_html(cli: &Path, src: &Path, tmp: &Path) -> Result<PathBuf, String> {
    if cli.as_os_str().is_empty() {
        return Err("The WordCraft engine is needed to read this kind of file, and it was not found.".to_owned());
    }
    // a plain name inside the scratch folder, so accents and odd spaces never reach the engine
    let input = tmp.join(format!("in.{}", lower_ext(src)));
    fs::copy(src, &input).map_err(|e| e.to_string())?;
    let out = tmp.join("in.html");
    let mut cmd = Command::new(cli);
    cmd.arg("convert").arg(&input).arg(&out);
    job::run_command(&mut cmd, tmp)?;
    if out.is_file() { Ok(out) } else { Err("the engine finished but wrote no file".to_owned()) }
}

/// Reads any supported file into a book. `tmp` is a scratch folder for the engine; `wordcraft` may be empty
/// when only Rust-read formats are used.
pub fn load(src: &Path, wordcraft: &Path, tmp: &Path) -> Result<Book, String> {
    let ext = lower_ext(src);
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("Book").to_owned();
    let bytes = |p: &Path| fs::read(p).map_err(|e| format!("{}: {e}", p.display()));
    match ext.as_str() {
        "epub" => epub::read_epub(&bytes(src)?),
        e if KINDLE_EXTS.contains(&e) => mobi::read_mobi(&bytes(src)?),
        "txt" => Ok(epub::from_text(&text_from_bytes(&bytes(src)?), &stem)),
        "html" | "htm" | "xhtml" => Ok(epub::from_html(&text_from_bytes(&bytes(src)?), src.parent(), &stem)),
        e if WORDCRAFT_EXTS.contains(&e) => {
            let html = wordcraft_to_html(wordcraft, src, tmp)?;
            let mut book = epub::from_html(&text_from_bytes(&bytes(&html)?), Some(tmp), &stem);
            // a document's title is its file name unless the document said something better
            if book.title.is_empty() || book.title == "in" {
                book.title = stem;
            }
            Ok(book)
        }
        other => Err(format!("an e-book converter does not read .{other} files")),
    }
}

/// WordCraft lays `html` out into `target`.
fn lay_out(wordcraft: &Path, html: &str, tmp: &Path, target: &Path) -> Result<(), String> {
    let page = tmp.join("book.html");
    fs::write(&page, html).map_err(|e| e.to_string())?;
    let mut cmd = Command::new(wordcraft);
    cmd.arg("convert").arg(&page).arg(target);
    job::run_command(&mut cmd, tmp)
}

/// The PDF of a book with drawn pages: WordCraft makes the book with a stand-in for each drawing, VectorCraft draws
/// them, and each drawing takes the place of its stand-in.
fn with_drawings(wordcraft: &Path, vectorcraft: &Path, book: &Book, tmp: &Path, target: &Path) -> Result<(), String> {
    let (plain, drawings) = book.with_placeholders();
    let laid = tmp.join("laid.pdf");
    lay_out(wordcraft, &plain.to_html(), tmp, &laid)?;
    let pages = drawing::render(vectorcraft, &drawings, &book.fonts, tmp)?;
    let marks: Vec<String> = (0..pages.len()).map(epub::placeholder).collect();
    pdfmerge::put_drawings(&laid, &marks, &pages, target)
}

/// Converts one file. `spec.cli` is WordCraft (may be empty when the job needs none), `spec.out_ext` the target.
pub fn convert(spec: &Spec, src: &Path, out_dir: &Path) -> Result<PathBuf, String> {
    let kind = Kind::from_ext(&spec.out_ext).ok_or_else(|| format!("the e-book converter does not make .{} files", spec.out_ext))?;
    if lower_ext(src) == kind.ext() {
        return Err(format!("this is already a .{} file", kind.ext()));
    }
    let tmp = job::scratch_dir().map_err(|e| e.to_string())?;
    let result = run_in(&tmp, kind, spec, src, out_dir);
    let _ = fs::remove_dir_all(&tmp);
    result
}

fn run_in(tmp: &Path, kind: Kind, spec: &Spec, src: &Path, out_dir: &Path) -> Result<PathBuf, String> {
    // text, web pages and Markdown made into a PDF or a Word file are documents, not books
    let document = matches!(kind, Kind::Pdf | Kind::Docx) && matches!(lower_ext(src).as_str(), "txt" | "html" | "htm" | "xhtml" | "md");
    let book = if document && lower_ext(src) == "txt" {
        let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("Document");
        epub::from_text_lines(&text_from_bytes(&fs::read(src).map_err(|e| format!("{}: {e}", src.display()))?), stem)
    } else {
        load(src, &spec.cli, tmp)?
    };
    let target = tmp.join(format!("out.{}", kind.ext()));
    let io = |e: std::io::Error| e.to_string();
    match kind {
        Kind::Epub => fs::write(&target, book.to_epub()?).map_err(io)?,
        Kind::Txt => fs::write(&target, book.to_text()).map_err(io)?,
        Kind::Html => fs::write(&target, book.to_html()).map_err(io)?,
        Kind::Pdf | Kind::Docx => {
            if spec.cli.as_os_str().is_empty() {
                return Err("The WordCraft engine is needed to make this, and it was not found.".to_owned());
            }
            // pages that are drawings are drawn by VectorCraft; without it, or if it fails, their words are laid out
            let drawn = kind == Kind::Pdf && book.chapters.iter().any(|c| c.drawing.is_some());
            let vector = if drawn { engine::VECTORCRAFT.find() } else { None };
            let done = match vector {
                Some(vector) => match with_drawings(&spec.cli, &vector, &book, tmp, &target) {
                    Err(e) if e == job::CANCELLED => return Err(e),
                    result => result.is_ok(),
                },
                None => false,
            };
            if !done {
                lay_out(&spec.cli, &if document { book.to_document_html() } else { book.to_html() }, tmp, &target)?;
            }
        }
    }
    if !target.is_file() {
        return Err("the conversion finished but wrote no file".to_owned());
    }
    let stem = src.file_stem().and_then(|s| s.to_str()).unwrap_or("book");
    job::deliver(&target, out_dir, &format!("{stem}.{}", kind.ext()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_and_extensions() {
        assert_eq!(Kind::from_ext("epub"), Some(Kind::Epub));
        assert_eq!(Kind::from_ext("azw3"), None, "AZW3 is read, never written");
        assert!(Kind::Pdf.needs_wordcraft() && !Kind::Epub.needs_wordcraft());
    }

    #[test]
    fn text_files_in_old_encodings_are_read() {
        assert_eq!(text_from_bytes("caff\u{e8}".as_bytes()), "caff\u{e8}");
        assert_eq!(text_from_bytes(b"caff\xe8"), "caff\u{e8}", "Windows-1252 / Latin-1");
        assert_eq!(text_from_bytes(b"\xef\xbb\xbfhi"), "hi");
    }

    /// With the real WordCraft (skipped without it): a book becomes PDF and Word, a Word file and a Markdown
    /// file become EPUBs, and the words survive the round trip.
    #[test]
    fn real_engine_pdf_docx_and_back() {
        let Some(cli) = crate::engine::WORDCRAFT.find() else { return };
        let dir = std::env::temp_dir().join(format!("vf_ebook_engine_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let spec = |ext: &str| Spec { cli: cli.clone(), out_ext: ext.into(), extra_args: vec![], env: vec![] };
        let src = dir.join("Libro di prova.txt");
        fs::write(&src, "Il caff\u{e8} della sera.\n\nSeconda pagina con t\u{e8} e citt\u{e0}.\n").unwrap();
        let epub_path = convert(&spec("epub"), &src, &dir).unwrap();
        let pdf = convert(&spec("pdf"), &epub_path, &dir).expect("epub -> pdf");
        let docx = convert(&spec("docx"), &epub_path, &dir).expect("epub -> docx");
        assert!(fs::metadata(&pdf).unwrap().len() > 500 && fs::metadata(&docx).unwrap().len() > 500);
        let words = |p: &Path| -> Vec<String> {
            let t = fs::read_to_string(p).unwrap().to_lowercase();
            t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_owned).collect()
        };
        // Word -> EPUB -> text keeps the words
        let back_epub = convert(&spec("epub"), &docx, &dir.join("b")).expect("docx -> epub");
        let back_txt = convert(&spec("txt"), &back_epub, &dir.join("b")).expect("epub -> txt");
        let (w, original) = (words(&back_txt), words(&convert(&spec("txt"), &epub_path, &dir.join("o")).unwrap()));
        for needed in ["caff\u{e8}", "sera", "citt\u{e0}"] {
            assert!(w.iter().any(|x| x == needed), "{needed} survived docx -> epub: {w:?}");
        }
        assert!(original.iter().any(|x| x == "seconda"));
        // Markdown -> EPUB
        let md = dir.join("Note.md");
        fs::write(&md, "# Titolo\n\nUn paragrafo con **grassetto**.\n").unwrap();
        let md_epub = convert(&spec("epub"), &md, &dir.join("m")).expect("md -> epub");
        let md_txt = convert(&spec("txt"), &md_epub, &dir.join("m")).unwrap();
        let text = fs::read_to_string(md_txt).unwrap();
        assert!(text.contains("Un paragrafo con grassetto."), "{text:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    /// With the real WordCraft and VectorCraft (skipped without them): a drawn page between two pages of text is
    /// drawn where it stands, and a link that jumps over it still opens the right page.
    #[test]
    fn real_engines_draw_an_svg_page_in_its_place() {
        let (Some(wordcraft), Some(_)) = (crate::engine::WORDCRAFT.find(), engine::VECTORCRAFT.find()) else { return };
        let dir = std::env::temp_dir().join(format!("vf_drawn_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("drawn.epub");
        let mut z = zip::ZipWriter::new(fs::File::create(&src).unwrap());
        let page = |body: &str| format!("<html><body>{body}</body></html>");
        for (name, data) in [
            ("META-INF/container.xml", "<container><rootfiles><rootfile full-path=\"p.opf\"/></rootfiles></container>".to_owned()),
            (
                "p.opf",
                "<package><metadata><dc:title>Drawn</dc:title></metadata><manifest><item id=\"a\" href=\"a.xhtml\" media-type=\"application/xhtml+xml\"/>\
                 <item id=\"d\" href=\"d.svg\" media-type=\"image/svg+xml\"/><item id=\"b\" href=\"b.xhtml\" media-type=\"application/xhtml+xml\"/></manifest>\
                 <spine><itemref idref=\"a\"/><itemref idref=\"d\"/><itemref idref=\"b\"/></spine></package>"
                    .to_owned(),
            ),
            ("a.xhtml", page("<h1>Drawn</h1><p><a href=\"b.xhtml\">go to the end</a></p>")),
            ("d.svg", "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"300\" height=\"400\"><rect x=\"10\" y=\"10\" width=\"100\" height=\"50\" fill=\"#c00\"/><text x=\"20\" y=\"200\" font-size=\"20\">DRAWNWORDS</text></svg>".to_owned()),
            ("b.xhtml", page("<p>THEEND</p>")),
        ] {
            z.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            std::io::Write::write_all(&mut z, data.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        let spec = Spec { cli: wordcraft, out_ext: "pdf".into(), extra_args: vec![], env: vec![] };
        let pdf = convert(&spec, &src, &dir.join("o")).expect("epub -> pdf");
        let doc = lopdf::Document::load(&pdf).unwrap();
        let pages: Vec<lopdf::ObjectId> = doc.get_pages().into_values().collect();
        assert_eq!(pages.len(), 3);
        // the drawing kept its own size: it was drawn, not laid out as words
        let size = doc.get_dictionary(pages[1]).unwrap().get(b"MediaBox").unwrap().as_array().unwrap().iter().map(|o| o.as_float().unwrap().round() as i32).collect::<Vec<_>>();
        assert_eq!(size, [0, 0, 300, 400], "VectorCraft makes one point of each unit of the drawing");
        let bytes = fs::read(&pdf).unwrap();
        assert!(!bytes.windows(16).any(|w| w == b"swapcraft.invali"), "the stand-in is gone");
        // the link of page 1 still names page 3
        let deref = |o: &lopdf::Object| match o {
            lopdf::Object::Reference(id) => doc.get_object(*id).unwrap().clone(),
            other => other.clone(),
        };
        let annots = deref(doc.get_dictionary(pages[0]).unwrap().get(b"Annots").expect("the link is there"));
        let link = deref(&annots.as_array().unwrap()[0]);
        let dict = link.as_dict().unwrap();
        let dest = match dict.get(b"Dest") {
            Ok(d) => deref(d),
            Err(_) => deref(deref(dict.get(b"A").unwrap()).as_dict().unwrap().get(b"D").unwrap()),
        };
        assert_eq!(dest.as_array().expect("a direct destination")[0].as_reference().unwrap(), pages[2]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn text_to_epub_to_text_without_any_engine() {
        let dir = std::env::temp_dir().join(format!("vf_ebook_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("Il mio libro \u{e0}.txt");
        fs::write(&src, "Una riga\ncontinua.\n\nSeconda: caff\u{e8} & t\u{e8}.\n").unwrap();
        let spec = |ext: &str| Spec { cli: PathBuf::new(), out_ext: ext.into(), extra_args: vec![], env: vec![] };
        let epub_path = convert(&spec("epub"), &src, &dir).expect("txt -> epub");
        let html = convert(&spec("html"), &epub_path, &dir).expect("epub -> html");
        assert!(fs::read_to_string(&html).unwrap().contains("caff\u{e8} &amp; t\u{e8}"));
        let txt = convert(&spec("txt"), &epub_path, &dir.join("o")).expect("epub -> txt");
        let text = fs::read_to_string(&txt).unwrap();
        assert!(text.contains("Una riga continua.\n\nSeconda: caff\u{e8} & t\u{e8}."), "{text:?}");
        assert!(convert(&spec("epub"), &epub_path, &dir).unwrap_err().contains("already"));
        assert!(convert(&spec("pdf"), &epub_path, &dir).unwrap_err().contains("WordCraft"), "PDF needs the engine");
        assert!(convert(&spec("azw3"), &src, &dir).is_err(), "AZW3 is never written");
        let _ = fs::remove_dir_all(&dir);
    }
}
