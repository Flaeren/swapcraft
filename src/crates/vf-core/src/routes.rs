//! What voidflare can convert: every route says which extensions it takes, what it makes and which engine
//! does it. The drop panel offers the routes matching the dropped file. Merge, split, OCR and the other
//! options stay in the apps; routes run with the apps' default settings.

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, mpsc};

use crate::dwg::{self, SheetOptions};
use crate::ebook::{self, Kind};
use crate::engine::{CADCRAFT, DECKCRAFT, Engine, FILMCRAFT, GRIDCRAFT, PDFCRAFT, PHOTOCRAFT, SOUNDCRAFT, VECTORCRAFT, WORDCRAFT};
use crate::job::{self, Event, Item, Spec, Task};
use crate::mail;
use crate::pdf::{self, Export};

#[derive(Clone, Copy)]
pub enum Job {
    /// `<engine> convert in out`.
    Engine(Engine, &'static str),
    /// SoundCraft writing this format at the source's bit depth (16-bit stays 16-bit; see [`audio_depth`]).
    Audio(&'static str),
    /// `ebook::convert`: Rust reads and writes EPUB, Kindle, text and HTML; WordCraft makes PDF and DOCX and reads
    /// word processor files. WordCraft is optional for the formats Rust handles alone.
    Ebook(Kind),
    /// `sheet::convert` (GridCraft): a CSV read as meant first, one CSV per sheet of a workbook.
    Sheet(&'static str),
    /// `film::convert`: the output type and the export settings (`key=value`).
    Film(&'static str, &'static [&'static str]),
    /// `mail::convert` on a message (`.eml`) or a mailbox (`.mbox`): WordCraft only for PDF.
    Mail(mail::Kind),
    /// `mail::convert` on an Outlook data file: MailCraft opens it; the result is a folder (one file per mail
    /// folder) except for the calendar and the contacts.
    Pst(mail::Kind),
    /// `data::convert`: JSON, YAML, TOML and CSV into one another, in Rust, with no engine.
    Data(&'static str),
    PdfExport(Export),
    /// A picture as a one-page PDF (PdfCraft, and PhotoCraft first for the types PdfCraft does not read).
    ImagePdf,
    /// `ocr::convert`: the words of a photo or a scanned picture (OCRoid).
    Ocr(&'static str),
    DwgMerged,
    DwgWhole,
}

pub struct Route {
    pub from: &'static [&'static str],
    /// What the button says.
    pub label: &'static str,
    /// The app that has more options for this conversion.
    pub app: &'static str,
    pub job: Job,
}

const DOCS: &[&str] = &["docx", "doc", "rtf", "odt"];
/// `numbers` is Apple Numbers: read by `iwork.rs` into CSV files, which then take the same road as any CSV.
const SHEETS: &[&str] = &["xlsx", "csv", "tsv", "numbers"];
const SLIDES: &[&str] = &["pptx", "deckcraft"];
/// Kindle files (read, never written) and the EPUB.
const KINDLE: &[&str] = &["azw3", "azw", "mobi", "prc", "kf8"];
const BOOKS: &[&str] = &["epub", "azw3", "azw", "mobi", "prc", "kf8"];
/// What becomes an EPUB: text, web pages, Markdown and word processor files.
const TO_EPUB: &[&str] = &["txt", "html", "htm", "xhtml", "md", "docx", "doc", "odt", "rtf"];
/// Text, web pages and Markdown: the e-book converter lays them out as a PDF or a Word file too (word processor
/// files already have their own PDF route through WordCraft).
const PLAIN: &[&str] = &["txt", "html", "htm", "xhtml", "md"];
/// Structured data (see [`crate::data`]); CSV is a sheet too, so it takes both roads.
const DATA: &[&str] = crate::data::EXTS;
/// What FilmCraft decodes (its README): MP4/MOV, Matroska/WebM, AVI, MPEG program and transport streams, MXF, Ogg.
pub const VIDEO_EXTS: &[&str] = &["mp4", "m4v", "mov", "mkv", "webm", "avi", "mpg", "mpeg", "ts", "mts", "m2ts", "mxf", "ogv"];
/// What SoundCraft reads (its `convert --help`). Video containers (mp4, mkv, webm) are left to the video converter.
pub const AUDIO_EXTS: &[&str] = &["wav", "wave", "bwf", "rf64", "aif", "aiff", "aifc", "flac", "mp3", "mp2", "mp1", "ogg", "oga", "m4a", "m4b", "aac", "adts", "caf"];
/// What PhotoCraft reads and writes (checked one by one with the real engine, see the `image_formats` test).
/// `heic` and `heif` (iPhone photos) are only read: PhotoCraft does not write them, so they are never an offered
/// target (no route has that label). Checked on a real iPhone photo, see `real_heic_photo_converts`.
pub const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "tif", "tiff", "bmp", "gif", "tga", "ico", "psd", "exr", "hdr", "dds", "dpx", "pnm", "ppm", "qoi", "heic", "heif"];

/// Vector drawings VectorCraft reads (checked with the real engine, see the `vector_formats` test). PDF is left to
/// PDF Tools.
pub const VECTOR_EXTS: &[&str] = &["svg", "svgz", "ai", "eps", "dxf", "emf", "wmf"];

pub const ROUTES: &[Route] = &[
    Route { from: DOCS, label: "PDF", app: "word-to-pdf", job: Job::Engine(WORDCRAFT, "pdf") },
    Route { from: SHEETS, label: "PDF", app: "excel-to-pdf", job: Job::Sheet("pdf") },
    Route { from: SHEETS, label: "Excel (XLSX)", app: "excel-to-pdf", job: Job::Sheet("xlsx") },
    Route { from: SHEETS, label: "CSV", app: "excel-to-pdf", job: Job::Sheet("csv") },
    Route { from: SLIDES, label: "PDF", app: "slides-to-pdf", job: Job::Engine(DECKCRAFT, "pdf") },
    Route { from: &["pdf"], label: "Word (DOCX)", app: "pdf-tools", job: Job::PdfExport(Export::Docx) },
    Route { from: &["pdf"], label: "PowerPoint (PPTX)", app: "pdf-tools", job: Job::PdfExport(Export::Pptx) },
    Route { from: &["pdf"], label: "HTML", app: "pdf-tools", job: Job::PdfExport(Export::Html) },
    Route { from: &["pdf"], label: "RTF", app: "pdf-tools", job: Job::PdfExport(Export::Rtf) },
    Route { from: &["pdf"], label: "Text (TXT)", app: "pdf-tools", job: Job::PdfExport(Export::Txt) },
    Route { from: &["pdf"], label: "PNG pictures", app: "pdf-tools", job: Job::PdfExport(Export::Png { dpi: 150 }) },
    Route { from: &["pdf"], label: "JPG pictures", app: "pdf-tools", job: Job::PdfExport(Export::Jpeg { dpi: 150 }) },
    Route { from: IMAGE_EXTS, label: "PNG", app: "image-converter", job: Job::Engine(PHOTOCRAFT, "png") },
    Route { from: IMAGE_EXTS, label: "JPG", app: "image-converter", job: Job::Engine(PHOTOCRAFT, "jpg") },
    Route { from: IMAGE_EXTS, label: "WebP", app: "image-converter", job: Job::Engine(PHOTOCRAFT, "webp") },
    Route { from: IMAGE_EXTS, label: "TIFF", app: "image-converter", job: Job::Engine(PHOTOCRAFT, "tif") },
    Route { from: IMAGE_EXTS, label: "BMP", app: "image-converter", job: Job::Engine(PHOTOCRAFT, "bmp") },
    Route { from: IMAGE_EXTS, label: "GIF", app: "image-converter", job: Job::Engine(PHOTOCRAFT, "gif") },
    Route { from: IMAGE_EXTS, label: "ICO", app: "image-converter", job: Job::Engine(PHOTOCRAFT, "ico") },
    Route { from: IMAGE_EXTS, label: "PDF", app: "image-converter", job: Job::ImagePdf },
    Route { from: crate::ocr::PICTURES, label: "Text (TXT)", app: "scan-to-text", job: Job::Ocr("txt") },
    Route { from: AUDIO_EXTS, label: "WAV", app: "audio-converter", job: Job::Audio("wav") },
    Route { from: AUDIO_EXTS, label: "FLAC", app: "audio-converter", job: Job::Audio("flac") },
    Route { from: AUDIO_EXTS, label: "AIFF", app: "audio-converter", job: Job::Audio("aiff") },
    // SoundCraft decodes, the Vorbis encoder in `vorbis.rs` writes (neither engine writes OGG)
    Route { from: AUDIO_EXTS, label: "OGG (Vorbis)", app: "audio-converter", job: Job::Audio("ogg") },
    // FilmCraft (it comes with Video Converter) writes the lossy formats SoundCraft does not.
    Route { from: AUDIO_EXTS, label: "MP3", app: "audio-converter", job: Job::Film("mp3", &["format=mp3"]) },
    Route { from: AUDIO_EXTS, label: "M4A (AAC)", app: "audio-converter", job: Job::Film("m4a", &["format=aac"]) },
    Route { from: VIDEO_EXTS, label: "MP4 (H.264)", app: "video-converter", job: Job::Film("mp4", &["format=h264", "bitrateMode=crf", "crf=23"]) },
    Route { from: VIDEO_EXTS, label: "MOV (ProRes)", app: "video-converter", job: Job::Film("mov", &["format=prores"]) },
    // FilmCraft gives the pictures and the sound, `webm.rs` encodes (AV1 with rav1e, Vorbis) and writes the WebM
    Route { from: VIDEO_EXTS, label: "WebM (AV1)", app: "video-converter", job: Job::Film("webm", &[]) },
    Route { from: VIDEO_EXTS, label: "GIF", app: "video-converter", job: Job::Film("gif", &["format=gif", "audio=false"]) },
    Route { from: VIDEO_EXTS, label: "WAV (sound)", app: "video-converter", job: Job::Film("wav", &["format=wav"]) },
    Route { from: VIDEO_EXTS, label: "MP3 (sound)", app: "video-converter", job: Job::Film("mp3", &["format=mp3"]) },
    Route { from: VIDEO_EXTS, label: "OGG (sound)", app: "video-converter", job: Job::Film("ogg", &[]) },
    Route { from: BOOKS, label: "Text (TXT)", app: "ebook-converter", job: Job::Ebook(Kind::Txt) },
    Route { from: BOOKS, label: "HTML", app: "ebook-converter", job: Job::Ebook(Kind::Html) },
    Route { from: BOOKS, label: "PDF", app: "ebook-converter", job: Job::Ebook(Kind::Pdf) },
    Route { from: BOOKS, label: "Word (DOCX)", app: "ebook-converter", job: Job::Ebook(Kind::Docx) },
    Route { from: KINDLE, label: "EPUB", app: "ebook-converter", job: Job::Ebook(Kind::Epub) },
    Route { from: TO_EPUB, label: "EPUB", app: "ebook-converter", job: Job::Ebook(Kind::Epub) },
    Route { from: PLAIN, label: "PDF", app: "ebook-converter", job: Job::Ebook(Kind::Pdf) },
    Route { from: PLAIN, label: "Word (DOCX)", app: "ebook-converter", job: Job::Ebook(Kind::Docx) },
    Route { from: &["eml", "mbox", "mbx"], label: "PDF", app: "mail-converter", job: Job::Mail(mail::Kind::Pdf) },
    Route { from: &["mbox", "mbx"], label: "EML messages", app: "mail-converter", job: Job::Mail(mail::Kind::Eml) },
    Route { from: &["eml"], label: "MBOX", app: "mail-converter", job: Job::Mail(mail::Kind::Mbox) },
    Route { from: &["pst"], label: "PDF", app: "mail-converter", job: Job::Pst(mail::Kind::Pdf) },
    Route { from: &["pst"], label: "EML messages", app: "mail-converter", job: Job::Pst(mail::Kind::Eml) },
    Route { from: &["pst"], label: "MBOX", app: "mail-converter", job: Job::Pst(mail::Kind::Mbox) },
    Route { from: &["pst"], label: "Calendar (ICS)", app: "mail-converter", job: Job::Pst(mail::Kind::Ics) },
    Route { from: &["pst"], label: "Contacts (VCF)", app: "mail-converter", job: Job::Pst(mail::Kind::Vcf) },
    Route { from: VECTOR_EXTS, label: "PDF", app: "vector-converter", job: Job::Engine(VECTORCRAFT, "pdf") },
    Route { from: VECTOR_EXTS, label: "SVG", app: "vector-converter", job: Job::Engine(VECTORCRAFT, "svg") },
    Route { from: VECTOR_EXTS, label: "PNG", app: "vector-converter", job: Job::Engine(VECTORCRAFT, "png") },
    Route { from: VECTOR_EXTS, label: "DXF", app: "vector-converter", job: Job::Engine(VECTORCRAFT, "dxf") },
    // No app has more options for these: `app` names none of the installed ones.
    Route { from: DATA, label: "JSON", app: "data", job: Job::Data("json") },
    Route { from: DATA, label: "YAML", app: "data", job: Job::Data("yaml") },
    Route { from: DATA, label: "TOML", app: "data", job: Job::Data("toml") },
    Route { from: &["json", "yaml", "yml", "toml"], label: "CSV", app: "data", job: Job::Data("csv") },
    Route { from: &["dwg"], label: "PDF · sheets, merged", app: "dwg-to-pdf", job: Job::DwgMerged },
    Route { from: &["dwg"], label: "PDF · whole drawing", app: "dwg-to-pdf", job: Job::DwgWhole },
];

/// The file's extension in lower case or, when it has none, the kind its content shows (see [`crate::sniff`]).
pub fn ext_of(path: &Path) -> String {
    crate::sniff::ext_or_kind(path)
}

/// Indices of the routes that take files of this extension.
pub fn targets(ext: &str) -> Vec<usize> {
    let same = canonical(ext);
    (0..ROUTES.len()).filter(|&i| ROUTES[i].from.contains(&ext) && !is_same_format(&ROUTES[i], same)).collect()
}

/// `jpeg` is `jpg`, `tiff` is `tif`, `ppm` is `pnm`: the names one format goes by.
fn canonical(ext: &str) -> &str {
    match ext {
        "jpeg" => "jpg",
        "tiff" => "tif",
        "ppm" => "pnm",
        "aif" => "aiff",
        "wave" => "wav",
        "yml" => "yaml",
        other => other,
    }
}

/// A route that would write the format the file already is (a PNG "converted" to PNG) is not offered.
fn is_same_format(route: &Route, source: &str) -> bool {
    match route.job {
        Job::Engine(_, out) | Job::Film(out, _) | Job::Audio(out) | Job::Sheet(out) | Job::Data(out) => out == source,
        Job::Ebook(kind) => kind.ext() == source,
        _ => false,
    }
}

/// Every extension some route takes.
pub fn known_exts() -> Vec<&'static str> {
    let mut all: Vec<&str> = ROUTES.iter().flat_map(|r| r.from.iter().copied()).collect();
    all.sort_unstable();
    all.dedup();
    all
}

impl Job {
    fn engine(self) -> Engine {
        match self {
            Job::Ebook(_) | Job::Mail(_) | Job::Pst(_) => WORDCRAFT,
            Job::Engine(e, _) => e,
            // never looked for: data needs no engine (see `engine_for` and `available`)
            Job::Sheet(_) | Job::Data(_) => GRIDCRAFT,
            Job::Audio(_) => SOUNDCRAFT,
            Job::Film(..) => FILMCRAFT,
            Job::PdfExport(_) | Job::ImagePdf => PDFCRAFT,
            Job::Ocr(_) => crate::engine::OCROID,
            Job::DwgMerged | Job::DwgWhole => CADCRAFT,
        }
    }
}

/// Converts one file with a route, and returns the file it wrote. Used by the hub's worker thread, the
/// command line and the MCP server alike, so all three do exactly the same thing.
pub fn run_route(route: &Route, src: &Path, out_dir: &Path, note: &dyn Fn(String)) -> Result<PathBuf, String> {
    let cli = engine_for(route.job)?;
    crate::sniff::with_extension(src, |s| run_with(route.job, cli, s, out_dir, note))
}

/// The engine program a job drives. E-book and mail jobs can do much without WordCraft, so for them a missing
/// engine is an empty path, and the conversion itself says when it needs the engine (mail finds MailCraft itself).
fn engine_for(job: Job) -> Result<PathBuf, String> {
    if matches!(job, Job::Data(_)) {
        return Ok(PathBuf::new());
    }
    let engine = job.engine();
    match engine.find() {
        Some(p) => Ok(p),
        None if matches!(job, Job::Ebook(_) | Job::Mail(_) | Job::Pst(_)) => Ok(PathBuf::new()),
        None => Err(format!("The {} engine was not found next to this app or on this PC.", engine.folder)),
    }
}

fn run_with(job: Job, cli: PathBuf, source: &Path, out_dir: &Path, note: &dyn Fn(String)) -> Result<PathBuf, String> {
    match job {
        Job::Engine(_, out_ext) => {
            let spec = Spec { cli, out_ext: out_ext.to_owned(), extra_args: vec![], env: vec![] };
            job::convert_one_noted(&spec, source, out_dir, note)
        }
        Job::Audio("ogg") => {
            let spec = Spec { cli, out_ext: "ogg".to_owned(), extra_args: vec![], env: vec![] };
            crate::audio::convert(&spec, source, out_dir)
        }
        Job::Audio(out_ext) => {
            let depth = audio_depth(&cli, source, out_ext);
            let spec = Spec { cli, out_ext: out_ext.to_owned(), extra_args: vec!["--bit-depth".into(), depth.into()], env: vec![] };
            job::convert_one_noted(&spec, source, out_dir, note)
        }
        Job::Ebook(kind) => {
            let spec = Spec { cli, out_ext: kind.ext().to_owned(), extra_args: vec![], env: vec![] };
            ebook::convert(&spec, source, out_dir)
        }
        Job::Mail(kind) | Job::Pst(kind) => {
            let spec = Spec { cli, out_ext: kind.ext().to_owned(), extra_args: vec![], env: vec![] };
            mail::convert(&spec, source, out_dir)
        }
        Job::Sheet(out_ext) => {
            let spec = Spec { cli, out_ext: out_ext.to_owned(), extra_args: vec![], env: vec![] };
            crate::sheet::convert_noted(&spec, source, out_dir, note)
        }
        Job::Film(out_ext, args) => {
            let spec = Spec { cli, out_ext: out_ext.to_owned(), extra_args: args.iter().map(|a| (*a).to_owned()).collect(), env: vec![] };
            crate::film::convert(&spec, source, out_dir)
        }
        Job::Data(out_ext) => crate::data::convert(source, out_ext, out_dir, note),
        Job::PdfExport(what) => pdf::export(&cli, source, what, out_dir),
        Job::ImagePdf => pdf::from_image(&cli, PHOTOCRAFT.find().as_deref(), source, out_dir),
        Job::Ocr(out_ext) => {
            let spec = Spec { cli, out_ext: out_ext.to_owned(), extra_args: vec![], env: vec![] };
            crate::ocr::convert_noted(&spec, source, out_dir, note)
        }
        Job::DwgMerged => dwg::convert_sheets(&cli, source, out_dir, SheetOptions { include_model: false, merge: true, hide_codes: false }, note),
        Job::DwgWhole => dwg::convert_whole(&cli, source, out_dir, 420.0, true, false, "A3", note),
    }
}

/// The bit depth to write so a conversion keeps the source's resolution: SoundCraft alone writes 24-bit
/// whatever it reads, which makes a 16-bit file half again as big for nothing. 8 and 16-bit sources stay 16-bit,
/// compressed audio (MP3, OGG, AAC) 16-bit, a float WAV becomes a float WAV, anything else (24, 32-bit) 24-bit. When `info` cannot read
/// the file the engine's default stands and the conversion itself reports the problem.
fn audio_depth(cli: &Path, source: &Path, out_ext: &str) -> &'static str {
    let mut cmd = std::process::Command::new(cli);
    cmd.arg("info").arg("--compact").arg(source);
    cmd.stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let format = cmd
        .output()
        .ok()
        .and_then(|o| serde_json::from_slice::<serde_json::Value>(&o.stdout).ok())
        .and_then(|v| v["sample_format"].as_str().map(str::to_owned))
        .unwrap_or_default();
    depth_for(&format, out_ext)
}

fn depth_for(sample_format: &str, out_ext: &str) -> &'static str {
    match sample_format {
        // MP3, OGG, AAC... say "Compressed": they never held more than CD resolution worth keeping
        "Int8" | "UInt8" | "Int16" | "Compressed" => "16",
        f if f.starts_with("Float") && matches!(out_ext, "wav" | "wave") => "32f",
        _ => "24",
    }
}

/// Starts converting `files` (beside each source) on a worker thread. Fails at once when the route's
/// engine cannot be found.
pub fn start(route: &Route, files: Vec<PathBuf>, tx: mpsc::Sender<Event>, cancel: Arc<AtomicBool>) -> Result<(), String> {
    let cli = engine_for(route.job)?;
    let job = route.job;
    let items = files
        .into_iter()
        .map(|src| {
            let label = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let out_dir = job::out_dir_for(&job::Destination::Beside, &src);
            let (cli, source) = (cli.clone(), src.clone());
            let run: Task = Box::new(move |note| crate::sniff::with_extension(&source, |s| run_with(job, cli, s, &out_dir, note)));
            Item { label, source: src, run }
        })
        .collect();
    job::spawn_tasks(items, tx, cancel);
    Ok(())
}

/// The catalog key that translates a route's label: `route.` and the label in lower case with every run of other
/// characters as `_` ("PDF · sheets, merged" → `route.pdf_sheets_merged`).
pub fn label_key(label: &str) -> String {
    let mut slug = String::new();
    for c in label.chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('_') {
            slug.push('_');
        }
    }
    format!("route.{}", slug.trim_end_matches('_'))
}

/// A route's label in the current language, for people: the hub's catalog has `route.*` keys for the labels with
/// words in them ("PDF · sheets, merged"); plain format names, and any program without that catalog (the CLI, the
/// MCP server), keep the English label.
pub fn shown_label(label: &str) -> String {
    let key = label_key(label);
    let s = crate::i18n::t(&key);
    if s == key { label.to_owned() } else { s }
}

/// A short id for a route, stable for scripts: the target format in lower case (`pdf`, `docx`, `png`,
/// `dwg-pdf-sheets`...). Two routes of one source never share an id.
pub fn route_id(route: &Route) -> String {
    match route.job {
        Job::Engine(_, ext) | Job::Film(ext, _) | Job::Audio(ext) | Job::Sheet(ext) | Job::Data(ext) | Job::Ocr(ext) => ext.to_owned(),
        Job::Ebook(kind) => kind.ext().to_owned(),
        Job::Mail(kind) | Job::Pst(kind) => kind.ext().to_owned(),
        Job::PdfExport(Export::Docx) => "docx".into(),
        Job::PdfExport(Export::Pptx) => "pptx".into(),
        Job::PdfExport(Export::Html) => "html".into(),
        Job::PdfExport(Export::Rtf) => "rtf".into(),
        Job::PdfExport(Export::Txt) => "txt".into(),
        Job::PdfExport(Export::Png { .. }) => "png".into(),
        Job::PdfExport(Export::Jpeg { .. }) => "jpg".into(),
        Job::ImagePdf => "pdf".into(),
        Job::DwgMerged => "pdf-sheets".into(),
        Job::DwgWhole => "pdf-whole".into(),
    }
}

/// The extension of the file a route writes, or `None` when it writes a folder (one picture per PDF page).
pub fn output_ext(route: &Route) -> Option<&'static str> {
    match route.job {
        Job::Engine(_, ext) | Job::Film(ext, _) | Job::Audio(ext) | Job::Sheet(ext) | Job::Data(ext) | Job::Ocr(ext) => Some(ext),
        Job::Ebook(kind) => Some(kind.ext()),
        // a folder of messages; for a .pst a folder of files, one per mail folder
        Job::Mail(mail::Kind::Eml) | Job::Pst(mail::Kind::Pdf | mail::Kind::Eml | mail::Kind::Mbox) => None,
        Job::Mail(kind) | Job::Pst(kind) => Some(kind.ext()),
        Job::PdfExport(Export::Png { .. } | Export::Jpeg { .. }) => None,
        Job::PdfExport(what) => Some(what.ext()),
        Job::ImagePdf | Job::DwgMerged | Job::DwgWhole => Some("pdf"),
    }
}

/// The route taking files of `ext` that makes `to` (a [`route_id`], or its label as a fallback).
pub fn find_route(ext: &str, to: &str) -> Option<&'static Route> {
    let to = to.trim().trim_start_matches('.').to_lowercase();
    targets(ext).into_iter().map(|i| &ROUTES[i]).find(|r| route_id(r) == to)
}

/// Whether this PC has what the route needs to convert a `from_ext` file: the engine it drives (WordCraft, PdfCraft...),
/// found the way `run_route` finds it. The e-book and mail jobs work without WordCraft for the formats Rust handles
/// alone, so they only need it for PDF, DOCX and the word processor files they read. Lets a program grey a format out
/// before anyone drops a file on it instead of failing afterwards.
pub fn available(route: &Route, from_ext: &str) -> bool {
    let wordcraft = || WORDCRAFT.find().is_some();
    match route.job {
        Job::Ebook(kind) => !(kind.needs_wordcraft() || ebook::WORDCRAFT_EXTS.contains(&from_ext)) || wordcraft(),
        Job::Mail(kind) => kind != mail::Kind::Pdf || wordcraft(),
        Job::Pst(kind) => crate::engine::MAILCRAFT.find().is_some() && (kind != mail::Kind::Pdf || wordcraft()),
        Job::Data(_) => true,
        other => other.engine().find().is_some(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With `VOIDFLARE_TEST_HEIC` (an iPhone photo) and PhotoCraft: PNG keeps the pixels' size and the colour profile.
    #[test]
    fn real_heic_photo_converts() {
        let (Some(path), Some(cli)) = (std::env::var_os("VOIDFLARE_TEST_HEIC"), PHOTOCRAFT.find()) else { return };
        let size = |f: &Path| {
            let out = std::process::Command::new(&cli).arg("info").arg(f).output().unwrap();
            let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
            (v["width"].as_u64().unwrap(), v["height"].as_u64().unwrap())
        };
        let dir = crate::job::scratch_dir().unwrap();
        let route = find_route("heic", "PNG").expect("a HEIC photo can become a PNG");
        let out = run_route(route, Path::new(&path), &dir, &|_| {}).unwrap();
        let png = std::fs::read(&out).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        assert_eq!(size(&out), size(Path::new(&path)), "same pixels, upright as the phone saved them");
        assert!(png.windows(4).any(|w| w == b"iCCP"), "the colour profile (Display P3 on an iPhone) travels");
        assert!(find_route("heic", "HEIC").is_none() && targets("heic").len() == 8, "read only: the 7 picture formats and PDF");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn every_route_has_an_extension_and_a_target() {
        for r in ROUTES {
            assert!(!r.from.is_empty() && !r.label.is_empty());
        }
        assert_eq!(targets("pdf").len(), 7);
        assert_eq!(targets("dwg").len(), 2);
        assert_eq!(targets("docx").len(), 2, "pdf and epub");
        assert_eq!(targets("png").len(), 8, "every picture format but itself, PDF, and the words in it");
        assert_eq!(targets("jpeg").len(), 8);
        assert!(find_route("png", "pdf").is_some() && find_route("webp", "pdf").is_some(), "a picture can become a PDF");
        assert_eq!(targets("mp3").len(), 5, "an mp3 can become wav, flac, aiff, m4a or ogg");
        assert_eq!(targets("wav").len(), 5, "a wav is already a wav");
        assert_eq!(targets("aif").len(), 5);
        assert!(find_route("ogg", "mp3").is_some() && find_route("flac", "m4a").is_some(), "lossy audio from FilmCraft");
        assert_eq!(targets("epub").len(), 4, "txt, html, pdf, docx");
        assert_eq!(targets("azw3").len(), 5, "and an epub");
        assert_eq!(targets("txt").len(), 3, "epub, pdf and docx");
        assert_eq!(targets("html").len(), 3);
        assert!(find_route("md", "pdf").is_some());
        assert_eq!(targets("mkv").len(), 7, "mp4, mov, gif, webm and the sound as wav, mp3 or ogg");
        assert_eq!(targets("mp4").len(), 6, "an mp4 is already an mp4");
        assert!(find_route("mp4", "webm").is_some() && find_route("mp4", "ogg").is_some() && find_route("flac", "ogg").is_some());
        assert_eq!(targets("json").len(), 3, "yaml, toml, csv");
        assert_eq!(targets("yml").len(), 3, "a .yml is already a yaml: json, toml, csv");
        assert_eq!(targets("csv").iter().filter(|&&i| ROUTES[i].app == "data").count(), 3, "json, yaml, toml");
        assert!(!targets("jpeg").iter().any(|&i| route_id(&ROUTES[i]) == "jpg"), "a .jpeg is already a jpg");
        assert_eq!(targets("eps").len(), 4, "pdf, svg, png, dxf");
        assert_eq!(targets("svg").len(), 3, "an svg is already an svg");
        assert_eq!(targets("dxf").len(), 3);
        assert!(targets("xyz").is_empty());
        assert_eq!(targets("eml").len(), 2, "pdf and mbox");
        assert_eq!(targets("mbox").len(), 2, "pdf and eml messages");
        assert_eq!(targets("pst").len(), 5, "pdf, eml, mbox, calendar, contacts");
        assert!(output_ext(find_route("pst", "pdf").unwrap()).is_none(), "one PDF per mail folder, in a folder");
        assert_eq!(output_ext(find_route("eml", "pdf").unwrap()), Some("pdf"));
        assert_eq!(targets("xlsx").len(), 2, "pdf and csv");
        assert_eq!(targets("csv").len(), 5, "pdf and xlsx, and json, yaml or toml data");
        assert_eq!(targets("tsv").len(), 3);
    }

    #[test]
    fn audio_keeps_the_source_bit_depth() {
        assert_eq!(depth_for("Int16", "flac"), "16");
        assert_eq!(depth_for("UInt8", "wav"), "16");
        assert_eq!(depth_for("Compressed", "wav"), "16", "an mp3 (sample_format seen on a real file)");
        assert_eq!(depth_for("Int24", "flac"), "24");
        assert_eq!(depth_for("Float32", "wav"), "32f");
        assert_eq!(depth_for("Float32", "flac"), "24", "FLAC has no float samples");
        assert_eq!(depth_for("", "aiff"), "24", "unreadable: the engine's own default");
    }

    #[test]
    fn route_ids_are_unique_per_source() {
        for ext in known_exts() {
            let mut ids: Vec<String> = targets(ext).into_iter().map(|i| route_id(&ROUTES[i])).collect();
            let n = ids.len();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), n, "two routes of .{ext} share an id");
        }
        assert!(find_route("docx", "PDF").is_some());
        assert!(find_route("pdf", ".docx").is_some());
        assert!(find_route("pdf", "epub").is_none());
    }

    /// A 16x8 24-bit BMP, written by hand so the test needs no image library.
    fn tiny_bmp() -> Vec<u8> {
        let (w, h) = (16u32, 8u32);
        let row = (w * 3).div_ceil(4) * 4;
        let size = 54 + row * h;
        let mut b = Vec::new();
        b.extend_from_slice(b"BM");
        b.extend_from_slice(&size.to_le_bytes());
        b.extend_from_slice(&[0, 0, 0, 0]);
        b.extend_from_slice(&54u32.to_le_bytes());
        b.extend_from_slice(&40u32.to_le_bytes());
        b.extend_from_slice(&w.to_le_bytes());
        b.extend_from_slice(&h.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&24u16.to_le_bytes());
        b.extend_from_slice(&[0; 24]);
        for y in 0..h {
            for x in 0..w {
                b.extend_from_slice(&[(x * 16) as u8, (y * 30) as u8, 200]);
            }
            b.extend(std::iter::repeat_n(0u8, (row - w * 3) as usize));
        }
        b
    }

    /// Every picture format the app offers is written by the real PhotoCraft and read back (to BMP) (skipped when
    /// PhotoCraft is not installed or bundled).
    #[test]
    fn image_formats() {
        if PHOTOCRAFT.find().is_none() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("vf_image_formats_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("foto città.bmp");
        std::fs::write(&src, tiny_bmp()).unwrap();
        for i in targets("bmp") {
            let route = &ROUTES[i];
            if matches!(route.job, Job::Ocr(_)) {
                // this picture has no words in it: that is said, and no empty file is left
                if route.job.engine().find().is_some() {
                    assert_eq!(run_route(route, &src, &dir, &|_| {}).unwrap_err(), "no text was found");
                }
                continue;
            }
            let out = run_route(route, &src, &dir, &|_| {}).unwrap_or_else(|e| panic!("bmp -> {}: {e}", route.label));
            assert!(std::fs::metadata(&out).unwrap().len() > 0, "{}", route.label);
            if ext_of(&out) == "pdf" {
                // a picture as a PDF page: the file must be a PDF; there is no way back to a picture here
                assert!(std::fs::read(&out).unwrap().starts_with(b"%PDF-"), "bmp -> PDF is not a PDF");
                continue;
            }
            let back_route = find_route(&ext_of(&out), "bmp").unwrap_or_else(|| panic!("no route from {}", out.display()));
            let back = run_route(back_route, &out, &dir.join("back"), &|_| {}).unwrap_or_else(|e| panic!("{} -> bmp: {e}", route.label));
            assert!(back.is_file());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A mono 16-bit 8 kHz WAV of a 440 Hz tone, written by hand.
    fn tiny_wav() -> Vec<u8> {
        let rate = 8000u32;
        let samples: Vec<i16> = (0..rate / 2).map(|n| ((n as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 12000.0) as i16).collect();
        let data_len = (samples.len() * 2) as u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data_len).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&[1, 0, 1, 0]);
        b.extend_from_slice(&rate.to_le_bytes());
        b.extend_from_slice(&(rate * 2).to_le_bytes());
        b.extend_from_slice(&[2, 0, 16, 0]);
        b.extend_from_slice(b"data");
        b.extend_from_slice(&data_len.to_le_bytes());
        for s in samples {
            b.extend_from_slice(&s.to_le_bytes());
        }
        b
    }

    /// WAV to FLAC, AIFF, MP3 and M4A with the real engines, and each back to WAV (skipped without SoundCraft; MP3
    /// and M4A skipped without FilmCraft).
    #[test]
    fn audio_formats() {
        if SOUNDCRAFT.find().is_none() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("vf_audio_formats_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("suono città.wav");
        std::fs::write(&src, tiny_wav()).unwrap();
        for i in targets("wav") {
            let route = &ROUTES[i];
            if matches!(route.job, Job::Film(..)) && FILMCRAFT.find().is_none() {
                continue;
            }
            let out = run_route(route, &src, &dir, &|_| {}).unwrap_or_else(|e| panic!("wav -> {}: {e}", route.label));
            assert!(std::fs::metadata(&out).unwrap().len() > 100, "{}", route.label);
            let back = find_route(&ext_of(&out), "wav").unwrap();
            let again = run_route(back, &out, &dir.join("back"), &|_| {}).unwrap_or_else(|e| panic!("{} -> wav: {e}", route.label));
            assert!(again.is_file());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every vector format the app takes is made by the real VectorCraft from a small SVG and read back (skipped
    /// without VectorCraft). `svgz` is only read, so it is made here by the engine's own export.
    #[test]
    fn vector_formats() {
        let Some(cli) = VECTORCRAFT.find() else { return };
        let dir = std::env::temp_dir().join(format!("vf_vector_formats_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("disegno città.svg");
        let svg = br##"<svg xmlns="http://www.w3.org/2000/svg" width="100mm" height="60mm" viewBox="0 0 100 60"><rect x="5" y="5" width="40" height="30" fill="none" stroke="#f00"/><circle cx="70" cy="30" r="20" fill="#06c"/></svg>"##;
        std::fs::write(&src, svg).unwrap();
        for i in targets("svg") {
            let route = &ROUTES[i];
            let out = run_route(route, &src, &dir, &|_| {}).unwrap_or_else(|e| panic!("svg -> {}: {e}", route.label));
            assert!(std::fs::metadata(&out).unwrap().len() > 100, "{}", route.label);
        }
        for ext in ["ai", "eps", "emf", "wmf", "svgz"] {
            let made = dir.join(format!("fatto.{ext}"));
            let spec = Spec { cli: cli.clone(), out_ext: ext.to_owned(), extra_args: vec![], env: vec![] };
            let file = job::convert_one(&spec, &src, &dir).unwrap_or_else(|e| panic!("svg -> {ext}: {e}"));
            std::fs::rename(file, &made).unwrap();
            let out = run_route(find_route(ext, "pdf").unwrap(), &made, &dir, &|_| {}).unwrap_or_else(|e| panic!("{ext} -> pdf: {e}"));
            assert!(std::fs::read(&out).unwrap().starts_with(b"%PDF-"), "{ext}");
        }
        let dxf = run_route(find_route("svg", "dxf").unwrap(), &src, &dir, &|_| {}).unwrap();
        let back = run_route(find_route("dxf", "svg").unwrap(), &dxf, &dir.join("back"), &|_| {}).unwrap();
        assert!(std::fs::read_to_string(back).unwrap().contains("<path"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn extensions_are_lower_case() {
        assert_eq!(ext_of(Path::new("A.DOCX")), "docx");
        assert_eq!(ext_of(Path::new("noext")), "");
    }
}
