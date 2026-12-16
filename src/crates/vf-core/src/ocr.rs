//! Reading scans with OCRoid: a scanned PDF gets an invisible text layer over its pages (so it can be searched and
//! copied from), or its words go to a text file.
//!
//! PdfCraft draws each page that has no text, `ocroid-cli --json` reads the drawing and says where every line is, and
//! the words are added to the original PDF with `lopdf`. The scan itself is never drawn again or compressed again:
//! the pages keep their pictures byte for byte.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};

use crate::job::{self, deliver, run_capture, run_command, scratch_dir};
use crate::pdfmerge::flatten_inherited;

/// Pages are drawn at this resolution, less when a page is so large that the picture would pass `MAX_SIDE` pixels.
const DPI: f64 = 200.0;
const MAX_SIDE: f64 = 4000.0;
/// A page with at least this many letters already has its text and is left alone.
const HAS_TEXT: usize = 20;
/// Pages read by one run of OCRoid: loading its models takes longer than reading a page.
const PAGES_A_RUN: usize = 6;

/// A piece of a text line: what it says and its four corners in the picture (start top, end top, end bottom, start
/// bottom, in reading direction).
#[derive(Clone, Debug, PartialEq)]
struct Piece {
    text: String,
    quad: [(f64, f64); 4],
}

/// What OCRoid read on one picture: its size in pixels and the text lines in reading order.
#[derive(Clone, Debug, Default, PartialEq)]
struct Reading {
    width: f64,
    height: f64,
    rows: Vec<Vec<Piece>>,
}

impl Reading {
    fn text(&self) -> String {
        let rows: Vec<String> = self.rows.iter().map(|r| r.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" ")).collect();
        rows.join("\n")
    }
}

/// One line of `ocroid-cli --json`.
fn parse_reading(line: &str) -> Result<Reading, String> {
    let bad = || "OCRoid gave an answer that cannot be read".to_owned();
    let v: serde_json::Value = serde_json::from_str(line).map_err(|_| bad())?;
    let mut out = Reading { width: v["width"].as_f64().ok_or_else(bad)?, height: v["height"].as_f64().ok_or_else(bad)?, rows: Vec::new() };
    for row in v["rows"].as_array().ok_or_else(bad)? {
        let mut pieces = Vec::new();
        for p in row.as_array().ok_or_else(bad)? {
            let q: Vec<f64> = p["quad"].as_array().ok_or_else(bad)?.iter().filter_map(serde_json::Value::as_f64).collect();
            if q.len() != 8 {
                return Err(bad());
            }
            pieces.push(Piece { text: p["text"].as_str().ok_or_else(bad)?.to_owned(), quad: [(q[0], q[1]), (q[2], q[3]), (q[4], q[5]), (q[6], q[7])] });
        }
        out.rows.push(pieces);
    }
    Ok(out)
}

/// Reads pictures (PNG, JPEG, TIFF, BMP, WebP) that have plain names.
fn read_pictures(ocroid: &Path, pictures: &[PathBuf], tmp: &Path) -> Result<Vec<Reading>, String> {
    let mut cmd = Command::new(ocroid);
    cmd.arg("--json").args(pictures);
    let readings = run_capture(&mut cmd, tmp)?.lines().filter(|l| !l.trim().is_empty()).map(parse_reading).collect::<Result<Vec<_>, _>>()?;
    if readings.len() != pictures.len() {
        return Err("OCRoid did not read every page".to_owned());
    }
    Ok(readings)
}

/// The part of a page that is shown, in its own coordinates, and how it is turned.
#[derive(Clone, Copy, Debug)]
struct Frame {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    /// 0, 90, 180 or 270, clockwise.
    turn: i64,
}

impl Frame {
    /// Width and height as shown.
    fn shown(&self) -> (f64, f64) {
        let (w, h) = (self.x1 - self.x0, self.y1 - self.y0);
        if self.turn % 180 == 0 { (w, h) } else { (h, w) }
    }

    /// A point of the shown page (from its top left corner, down) in the page's own coordinates.
    fn own(&self, u: f64, v: f64) -> (f64, f64) {
        match self.turn {
            90 => (self.x0 + v, self.y0 + u),
            180 => (self.x1 - u, self.y0 + v),
            270 => (self.x1 - v, self.y1 - u),
            _ => (self.x0 + u, self.y1 - v),
        }
    }
}

fn resolved(doc: &Document, o: &Object) -> Option<Object> {
    let mut o = o.clone();
    // the bound only protects against a reference that leads to itself
    for _ in 0..16 {
        match o {
            Object::Reference(id) => o = doc.get_object(id).ok()?.clone(),
            other => return Some(other),
        }
    }
    None
}

fn rect(doc: &Document, page: &Dictionary, key: &[u8]) -> Option<[f64; 4]> {
    let a = resolved(doc, page.get(key).ok()?)?;
    let n: Vec<f64> = a.as_array().ok()?.iter().filter_map(|o| resolved(doc, o)?.as_float().ok().map(f64::from)).collect();
    (n.len() == 4).then(|| [n[0].min(n[2]), n[1].min(n[3]), n[0].max(n[2]), n[1].max(n[3])])
}

/// `doc` must have its inherited page attributes on the pages (`flatten_inherited`).
fn frame(doc: &Document, page: ObjectId) -> Result<Frame, String> {
    let dict = doc.get_dictionary(page).map_err(|e| e.to_string())?;
    // US Letter is what readers use when a page gives no size
    let media = rect(doc, dict, b"MediaBox").unwrap_or([0.0, 0.0, 612.0, 792.0]);
    let mut r = media;
    if let Some(c) = rect(doc, dict, b"CropBox") {
        let cut = [media[0].max(c[0]), media[1].max(c[1]), media[2].min(c[2]), media[3].min(c[3])];
        if cut[2] > cut[0] && cut[3] > cut[1] {
            r = cut;
        }
    }
    let turn = dict.get(b"Rotate").ok().and_then(|o| resolved(doc, o)).and_then(|o| o.as_float().ok()).unwrap_or(0.0);
    Ok(Frame { x0: r[0], y0: r[1], x1: r[2], y1: r[3], turn: (turn.round() as i64).rem_euclid(360) / 90 * 90 })
}

/// Roughly how wide a character is drawn, in ems: enough to put each word over its picture.
fn char_width(c: char) -> f64 {
    match c {
        'i' | 'j' | 'l' | 'I' | '.' | ',' | ';' | ':' | '\'' | '’' | '‘' | '|' | '!' | 'ì' | 'í' | 'î' | 'ï' => 0.25,
        ' ' | 'f' | 't' | 'r' | '(' | ')' | '[' | ']' | '/' | '-' | '"' | '“' | '”' => 0.32,
        'm' | 'w' | 'M' | 'W' | '%' | '@' | '—' | '…' => 0.85,
        c if c.is_uppercase() => 0.68,
        c if c as u32 >= 0x2E80 => 1.0,
        _ => 0.54,
    }
}

/// Every glyph of our font is this wide, in ems.
const GLYPH: f64 = 0.5;

fn hex(text: &str, used: &mut BTreeSet<u16>) -> String {
    let mut s = String::new();
    for unit in text.encode_utf16() {
        used.insert(unit);
        let _ = write!(s, "{unit:04X}");
    }
    s
}

/// The drawing instructions of the invisible layer. Each word gets its own place and width, so a search lights up the
/// right word; the space after it is part of it, so copied text keeps its spaces.
fn layer(reading: &Reading, frame: &Frame, used: &mut BTreeSet<u16>) -> String {
    let (w, h) = frame.shown();
    let (sx, sy) = (w / reading.width.max(1.0), h / reading.height.max(1.0));
    let mut out = String::from("q\nBT\n3 Tr\n");
    for row in &reading.rows {
        for piece in row {
            let q = piece.quad.map(|(x, y)| frame.own(x * sx, y * sy));
            let (dx, dy) = (q[2].0 - q[3].0, q[2].1 - q[3].1);
            let long = dx.hypot(dy);
            let high = (q[0].0 - q[3].0).hypot(q[0].1 - q[3].1);
            let total: f64 = piece.text.chars().map(char_width).sum();
            if long < 0.1 || high < 0.1 || total <= 0.0 {
                continue;
            }
            let (c, s) = (dx / long, dy / long);
            // the box goes from the top of the tall letters to the bottom of the low ones, with some air around
            let size = high * 0.75;
            let (bx, by) = (q[3].0 - s * high * 0.22, q[3].1 + c * high * 0.22);
            let _ = writeln!(out, "/{FONT} {size:.2} Tf");
            let mut at = 0.0;
            for word in piece.text.split_inclusive(' ') {
                let wide = word.chars().map(char_width).sum::<f64>() / total * long;
                let units = word.encode_utf16().count() as f64;
                let stretch = 100.0 * wide / (units * GLYPH * size);
                let _ = writeln!(out, "{stretch:.1} Tz {c:.5} {s:.5} {:.5} {c:.5} {:.2} {:.2} Tm <{}> Tj", -s, bx + c * at, by + s * at, hex(word, used));
                at += wide;
            }
        }
    }
    out.push_str("ET\nQ\n");
    out
}

/// The name of our font in a page's resources.
const FONT: &str = "OCRoidText";

/// A TrueType font with two glyphs: an empty one and a plain box as tall as a line. The box is never drawn (`3 Tr`),
/// but it must be there: readers built on PDFium (Chrome, Edge) take a letter's place from its shape, and with an empty
/// one they lose the words of turned pages and light up a hairline instead of the word.
fn box_font() -> Vec<u8> {
    let be16 = |v: &[u16]| v.iter().flat_map(|n| n.to_be_bytes()).collect::<Vec<u8>>();
    let mut head = be16(&[1, 0, 1, 0, 0, 0, 0x5F0F, 0x3CF5, 0, 1000]);
    head.extend([0u8; 16]); // created, modified
    head.extend(be16(&[0, 0xFF38, 500, 800, 0, 8, 2, 0, 0]));
    let hhea = be16(&[1, 0, 800, 0xFF38, 0, 500, 0, 0, 500, 1, 0, 0, 0, 0, 0, 0, 0, 1]);
    let maxp = be16(&[1, 0, 2, 4, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0]);
    // one width for both glyphs, then the second one's left side
    let hmtx = be16(&[500, 0, 0]);
    // one outline from (0, -200) to (500, 800): its box, its last point, no instructions, four points on the line and
    // the steps from one to the next (first across, then up)
    let mut glyf = be16(&[1, 0, 0xFF38, 500, 800, 3, 0]);
    glyf.extend([1u8; 4]);
    glyf.extend(be16(&[0, 0, 500, 0, 0xFF38, 1000, 0, 0xFC18]));
    // in pairs of bytes: the first glyph has none, the second has them all
    let loca = be16(&[0, 0, (glyf.len() / 2) as u16]);
    let tables: [(&[u8; 4], Vec<u8>); 6] = [(b"glyf", glyf), (b"head", head), (b"hhea", hhea), (b"hmtx", hmtx), (b"loca", loca), (b"maxp", maxp)];
    let sum = |d: &[u8]| d.chunks(4).fold(0u32, |a, c| a.wrapping_add(u32::from_be_bytes([c[0], *c.get(1).unwrap_or(&0), *c.get(2).unwrap_or(&0), *c.get(3).unwrap_or(&0)])));
    let mut font = be16(&[1, 0, 6, 64, 2, 32]);
    let mut at = 12 + 16 * tables.len();
    let mut body = Vec::new();
    for (tag, data) in &tables {
        font.extend(*tag);
        font.extend(sum(data).to_be_bytes());
        font.extend((at as u32).to_be_bytes());
        font.extend((data.len() as u32).to_be_bytes());
        body.extend(data);
        body.resize(body.len().next_multiple_of(4), 0);
        at = 12 + 16 * tables.len() + body.len();
    }
    font.extend(body);
    font
}

/// What each code of the font means: the code of a character is its UTF-16 value.
fn to_unicode(used: &BTreeSet<u16>) -> String {
    let mut s = String::from(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n/CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n",
    );
    let codes: Vec<u16> = used.iter().copied().collect();
    for block in codes.chunks(100) {
        let _ = writeln!(s, "{} beginbfchar", block.len());
        for c in block {
            let _ = writeln!(s, "<{c:04X}> <{c:04X}>");
        }
        s.push_str("endbfchar\n");
    }
    s.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend\n");
    s
}

fn packed(dict: Dictionary, data: Vec<u8>) -> Stream {
    let mut s = Stream::new(dict, data);
    // smaller when it can be, right all the same when it cannot
    let _ = s.compress();
    s
}

fn add_font(doc: &mut Document, used: &BTreeSet<u16>) -> ObjectId {
    let data = box_font();
    let file = doc.add_object(packed(dictionary! { "Length1" => data.len() as i64 }, data));
    let descriptor = doc.add_object(dictionary! {
        "Type" => "FontDescriptor", "FontName" => "OCRoidText", "Flags" => 5, "FontBBox" => vec![0.into(), (-200).into(), 500.into(), 800.into()],
        "ItalicAngle" => 0, "Ascent" => 800, "Descent" => -200, "CapHeight" => 800, "StemV" => 80, "FontFile2" => file,
    });
    // every code draws the second glyph: the first one means "missing" to a reader
    let glyphs = doc.add_object(packed(Dictionary::new(), [0u8, 1].repeat(0x1_0000)));
    let cid = doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "OCRoidText", "DW" => (GLYPH * 1000.0) as i64, "FontDescriptor" => descriptor, "CIDToGIDMap" => glyphs,
        "CIDSystemInfo" => dictionary! { "Registry" => Object::string_literal("Adobe"), "Ordering" => Object::string_literal("Identity"), "Supplement" => 0 },
    });
    let meaning = doc.add_object(packed(Dictionary::new(), to_unicode(used).into_bytes()));
    doc.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type0", "BaseFont" => "OCRoidText", "Encoding" => "Identity-H", "DescendantFonts" => vec![cid.into()], "ToUnicode" => meaning,
    })
}

/// Adds `content` after what the page draws, with our font at hand. Streams and resources shared with other pages are
/// not touched: the page gets its own list and its own dictionaries.
fn add_to_page(doc: &mut Document, page: ObjectId, font: ObjectId, content: String) -> Result<(), String> {
    let dict = doc.get_dictionary(page).map_err(|e| e.to_string())?.clone();
    let mut streams: Vec<Object> = match dict.get(b"Contents") {
        Ok(Object::Reference(id)) => match doc.get_object(*id) {
            Ok(Object::Array(a)) => a.clone(),
            _ => vec![Object::Reference(*id)],
        },
        Ok(Object::Array(a)) => a.clone(),
        _ => Vec::new(),
    };
    // what the page leaves behind (a scale, a clip) must not move our text
    streams.insert(0, doc.add_object(Stream::new(Dictionary::new(), b"q\n".to_vec())).into());
    streams.push(doc.add_object(packed(Dictionary::new(), format!("\nQ\n{content}").into_bytes())).into());
    let sub = |d: &Dictionary, key: &[u8]| d.get(key).ok().and_then(|o| resolved(doc, o)).and_then(|o| o.as_dict().ok().cloned()).unwrap_or_default();
    let mut resources = sub(&dict, b"Resources");
    let mut fonts = sub(&resources, b"Font");
    fonts.set(FONT, font);
    resources.set("Font", fonts);
    let Ok(Object::Dictionary(target)) = doc.get_object_mut(page) else { return Err("a page cannot be changed".to_owned()) };
    target.set("Contents", streams);
    target.set("Resources", resources);
    Ok(())
}

/// The text each page already has, as PdfCraft finds it.
fn page_texts(pdfcraft: &Path, input: &Path, tmp: &Path, pages: usize) -> Result<Vec<String>, String> {
    let mut cmd = Command::new(pdfcraft);
    cmd.arg("text").arg(input);
    let mut texts: Vec<String> = run_capture(&mut cmd, tmp)?.split('\x0c').map(str::to_owned).collect();
    texts.resize(pages, String::new());
    Ok(texts)
}

fn has_text(text: &str) -> bool {
    text.chars().filter(|c| c.is_alphanumeric()).take(HAS_TEXT).count() == HAS_TEXT
}

/// Draws and reads the pages in `todo` (number from 1, size as shown in points), a few runs side by side.
fn read_pages(pdfcraft: &Path, ocroid: &Path, input: &Path, tmp: &Path, todo: &[(usize, (f64, f64))], note: &dyn Fn(String)) -> Result<BTreeMap<usize, Reading>, String> {
    let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
    let runs: Vec<_> = todo.chunks(PAGES_A_RUN).collect();
    let workers = (cores / 2).clamp(1, 4).min(runs.len());
    let cancel = job::cancel_flag();
    let next = AtomicUsize::new(0);
    let done: Mutex<(BTreeMap<usize, Reading>, Option<String>)> = Mutex::default();
    let (tell, told) = std::sync::mpsc::channel::<usize>();
    std::thread::scope(|scope| {
        for _ in 0..workers {
            let (cancel, tell) = (cancel.clone(), tell.clone());
            let (runs, next, done) = (&runs, &next, &done);
            scope.spawn(move || {
                if let Some(flag) = &cancel {
                    job::watch_cancel(flag);
                }
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(run) = runs.get(i) else { break };
                    if done.lock().unwrap().1.is_some() {
                        break;
                    }
                    match read_run(pdfcraft, ocroid, input, &tmp.join(format!("run{i}")), run) {
                        Ok(readings) => {
                            let mut d = done.lock().unwrap();
                            d.0.extend(run.iter().map(|(n, _)| *n).zip(readings));
                            let _ = tell.send(d.0.len());
                        }
                        Err(e) => {
                            done.lock().unwrap().1.get_or_insert(e);
                        }
                    }
                }
            });
        }
        drop(tell);
        for n in told {
            // a short document needs no running count
            if todo.len() > PAGES_A_RUN {
                note(format!("{n}/{}", todo.len()));
            }
        }
    });
    let (readings, failed) = done.into_inner().unwrap();
    match failed {
        Some(e) => Err(e),
        None => Ok(readings),
    }
}

fn read_run(pdfcraft: &Path, ocroid: &Path, input: &Path, tmp: &Path, run: &[(usize, (f64, f64))]) -> Result<Vec<Reading>, String> {
    fs::create_dir_all(tmp).map_err(|e| e.to_string())?;
    let mut pictures = Vec::new();
    for (n, (w, h)) in run {
        let dpi = DPI.min(MAX_SIDE * 72.0 / w.max(*h).max(1.0)).max(1.0).floor();
        let picture = tmp.join(format!("{n}.png"));
        let mut cmd = Command::new(pdfcraft);
        cmd.arg("render").arg(input).arg("--page").arg(n.to_string()).arg("--dpi").arg(dpi.to_string()).arg("--out").arg(&picture);
        run_command(&mut cmd, tmp)?;
        pictures.push(picture);
    }
    let readings = read_pictures(ocroid, &pictures, tmp)?;
    // a page's picture can take 20 MB: gone as soon as it is read
    let _ = fs::remove_dir_all(tmp);
    Ok(readings)
}

fn with_scratch<T>(f: impl FnOnce(&Path) -> Result<T, String>) -> Result<T, String> {
    let tmp = scratch_dir().map_err(|e| e.to_string())?;
    let result = f(&tmp);
    let _ = fs::remove_dir_all(&tmp);
    result
}

fn open(input: &Path) -> Result<Document, String> {
    let mut doc = Document::load(input).map_err(|e| e.to_string())?;
    if doc.is_encrypted() {
        return Err("this PDF is protected with a password: take the protection off first".to_owned());
    }
    flatten_inherited(&mut doc);
    Ok(doc)
}

/// What the pages of `doc` say: the text they have, or what OCRoid reads on them.
enum PageText {
    Own(String),
    Read(Reading),
}

fn all_pages(pdfcraft: &Path, ocroid: &Path, input: &Path, tmp: &Path, doc: &Document, note: &dyn Fn(String)) -> Result<Vec<(ObjectId, Frame, PageText)>, String> {
    let pages: Vec<ObjectId> = doc.get_pages().into_values().collect();
    let frames = pages.iter().map(|p| frame(doc, *p)).collect::<Result<Vec<_>, _>>()?;
    let texts = page_texts(pdfcraft, input, tmp, pages.len())?;
    let todo: Vec<(usize, (f64, f64))> = (0..pages.len()).filter(|&i| !has_text(&texts[i])).map(|i| (i + 1, frames[i].shown())).collect();
    let mut readings = read_pages(pdfcraft, ocroid, input, tmp, &todo, note)?;
    Ok(pages.into_iter().zip(frames).zip(texts).enumerate().map(|(i, ((p, f), t))| (p, f, readings.remove(&(i + 1)).map_or(PageText::Own(t), PageText::Read))).collect())
}

/// Makes a scanned PDF searchable with OCRoid. An app folder from before OCRoid has only PdfCraft, whose OCR knows
/// English alone: it is still used there.
pub fn make_searchable(pdfcraft: &Path, src: &Path, out_dir: &Path, note: &dyn Fn(String)) -> Result<PathBuf, String> {
    match crate::engine::OCROID.find() {
        Some(ocroid) => searchable(pdfcraft, &ocroid, src, out_dir, note),
        None => crate::pdf::batch(pdfcraft, src, crate::pdf::Pass::Ocr, out_dir),
    }
}

/// A scanned PDF with its words over the pages, invisible: `<name> (OCR).pdf`. Pages that already have text are left
/// as they are.
pub fn searchable(pdfcraft: &Path, ocroid: &Path, src: &Path, out_dir: &Path, note: &dyn Fn(String)) -> Result<PathBuf, String> {
    with_scratch(|tmp| {
        let input = tmp.join("in.pdf");
        fs::copy(src, &input).map_err(|e| format!("{}: {e}", src.display()))?;
        let mut doc = open(&input)?;
        let pages = all_pages(pdfcraft, ocroid, &input, tmp, &doc, note)?;
        let mut used = BTreeSet::new();
        let layers: Vec<(ObjectId, String)> = pages
            .iter()
            .filter_map(|(id, frame, text)| match text {
                PageText::Read(r) if !r.rows.is_empty() => Some((*id, layer(r, frame, &mut used))),
                _ => None,
            })
            .collect();
        let out = tmp.join("out.pdf");
        if layers.is_empty() {
            fs::copy(&input, &out).map_err(|e| e.to_string())?;
        } else {
            let font = add_font(&mut doc, &used);
            for (page, content) in layers {
                add_to_page(&mut doc, page, font, content)?;
            }
            let mut file = std::io::BufWriter::new(fs::File::create(&out).map_err(|e| e.to_string())?);
            doc.save_modern(&mut file).map_err(|e| e.to_string())?;
            std::io::Write::flush(&mut file).map_err(|e| e.to_string())?;
        }
        deliver(&out, out_dir, &format!("{} (OCR).pdf", src.file_stem().unwrap_or_default().to_string_lossy()))
    })
}

/// The words of a scanned PDF in a text file, one blank line between pages.
pub fn pdf_text(pdfcraft: &Path, ocroid: &Path, src: &Path, out_dir: &Path, note: &dyn Fn(String)) -> Result<PathBuf, String> {
    with_scratch(|tmp| {
        let input = tmp.join("in.pdf");
        fs::copy(src, &input).map_err(|e| format!("{}: {e}", src.display()))?;
        let doc = open(&input)?;
        let pages = all_pages(pdfcraft, ocroid, &input, tmp, &doc, note)?;
        let text: Vec<String> = pages
            .iter()
            .map(|(_, _, t)| match t {
                PageText::Own(t) => t.trim().to_owned(),
                PageText::Read(r) => r.text(),
            })
            .collect();
        write_text(&text.join("\n\n"), tmp, src, out_dir)
    })
}

/// What the OCRoid app takes: scanned PDFs and pictures.
pub const SOURCE_EXTS: &[&str] = &["pdf", "png", "jpg", "jpeg", "tif", "tiff", "bmp", "webp"];

/// One scan or photo into `spec.out_ext` (`txt`, or `pdf` for a searchable PDF); `spec.cli` is OCRoid. PdfCraft is
/// needed for everything but a picture's text.
pub fn convert(spec: &crate::job::Spec, src: &Path, out_dir: &Path) -> Result<PathBuf, String> {
    convert_noted(spec, src, out_dir, &|_| {})
}

/// [`convert`] that counts the pages read through `note`.
pub fn convert_noted(spec: &crate::job::Spec, src: &Path, out_dir: &Path, note: &dyn Fn(String)) -> Result<PathBuf, String> {
    let is_pdf = src.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    let pdfcraft = || crate::engine::PDFCRAFT.find().ok_or_else(|| "The PdfCraft engine was not found next to this app or on this PC.".to_owned());
    match (spec.out_ext.as_str(), is_pdf) {
        ("txt", true) => pdf_text(&pdfcraft()?, &spec.cli, src, out_dir, note),
        ("txt", false) => picture_text(&spec.cli, src, out_dir),
        ("pdf", true) => searchable(&pdfcraft()?, &spec.cli, src, out_dir, note),
        ("pdf", false) => with_scratch(|tmp| {
            let pdfcraft = pdfcraft()?;
            let page = crate::pdf::from_image(&pdfcraft, crate::engine::PHOTOCRAFT.find().as_deref(), src, tmp)?;
            searchable(&pdfcraft, &spec.cli, &page, out_dir, note)
        }),
        (other, _) => Err(format!("OCRoid does not write .{other} files")),
    }
}

/// The picture types OCRoid opens by itself.
pub const PICTURES: &[&str] = &["png", "jpg", "jpeg", "tif", "tiff", "bmp", "webp"];

/// The words of a photo or of a scanned picture in a text file.
pub fn picture_text(ocroid: &Path, src: &Path, out_dir: &Path) -> Result<PathBuf, String> {
    with_scratch(|tmp| {
        let picture = tmp.join(format!("in.{}", src.extension().unwrap_or_default().to_string_lossy().to_lowercase()));
        fs::copy(src, &picture).map_err(|e| format!("{}: {e}", src.display()))?;
        let reading = read_pictures(ocroid, &[picture], tmp)?.remove(0);
        write_text(&reading.text(), tmp, src, out_dir)
    })
}

fn write_text(text: &str, tmp: &Path, src: &Path, out_dir: &Path) -> Result<PathBuf, String> {
    if text.trim().is_empty() {
        return Err("no text was found".to_owned());
    }
    let out = tmp.join("out.txt");
    fs::write(&out, format!("{}\n", text.trim_end())).map_err(|e| e.to_string())?;
    deliver(&out, out_dir, &format!("{}.txt", src.file_stem().unwrap_or_default().to_string_lossy()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINE: &str = r#"{"file":"a.png","width":400,"height":200,"rotation":0,"text":"","rows":[[{"text":"Città è","score":0.99,"quad":[100,50,300,50,300,70,100,70]}]]}"#;

    #[test]
    fn a_reading_is_taken_from_the_json_and_a_broken_one_is_an_error() {
        let r = parse_reading(LINE).unwrap();
        assert_eq!((r.width, r.height, r.text().as_str()), (400.0, 200.0, "Città è"));
        assert_eq!(r.rows[0][0].quad[2], (300.0, 70.0));
        assert!(parse_reading("{}").is_err() && parse_reading("nope").is_err());
    }

    /// The four turns of a page 200 x 100 whose own origin is at (10, 20): the shown top left corner is each time
    /// another corner of the page.
    #[test]
    fn the_corners_of_a_turned_page_are_where_they_belong() {
        for (turn, corner, shown) in [(0, (10.0, 120.0), (200.0, 100.0)), (90, (10.0, 20.0), (100.0, 200.0)), (180, (210.0, 20.0), (200.0, 100.0)), (270, (210.0, 120.0), (100.0, 200.0))] {
            let f = Frame { x0: 10.0, y0: 20.0, x1: 210.0, y1: 120.0, turn };
            assert_eq!(f.own(0.0, 0.0), corner, "{turn}");
            assert_eq!(f.shown(), shown, "{turn}");
        }
    }

    #[test]
    fn the_box_font_is_a_font_and_its_letters_have_a_height() {
        let data = box_font();
        let face = ttf_parser::Face::parse(&data, 0).expect("a valid TrueType font");
        assert_eq!((face.number_of_glyphs(), face.units_per_em()), (2, 1000));
        assert_eq!(face.glyph_hor_advance(ttf_parser::GlyphId(1)), Some(500));
        assert!(face.glyph_bounding_box(ttf_parser::GlyphId(0)).is_none());
        assert_eq!(face.glyph_bounding_box(ttf_parser::GlyphId(1)), Some(ttf_parser::Rect { x_min: 0, y_min: -200, x_max: 500, y_max: 800 }));
    }

    /// Two pages share their resources and their drawing: only the one that gets the layer changes.
    #[test]
    fn a_page_gets_the_layer_and_its_neighbour_is_left_alone() {
        let mut doc = Document::with_version("1.5");
        let pages_id = doc.new_object_id();
        let shared = doc.add_object(dictionary! { "ProcSet" => vec!["PDF".into()] });
        let draw = doc.add_object(Stream::new(Dictionary::new(), b"0.5 0 0 0.5 0 0 cm".to_vec()));
        let page = |doc: &mut Document| doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages_id, "MediaBox" => vec![0.into(), 0.into(), 200.into(), 100.into()], "Resources" => shared, "Contents" => draw });
        let (a, b) = (page(&mut doc), page(&mut doc));
        doc.objects.insert(pages_id, dictionary! { "Type" => "Pages", "Kids" => vec![a.into(), b.into()], "Count" => 2 }.into());
        let catalog = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
        doc.trailer.set("Root", catalog);

        let mut used = BTreeSet::new();
        let content = layer(&parse_reading(LINE).unwrap(), &frame(&doc, a).unwrap(), &mut used);
        assert!(content.contains("3 Tr"), "invisible");
        assert!(content.contains(" 50.00 67.20 Tm"), "the line starts at x 50, a little above its lower edge (y 65): {content}");
        let font = add_font(&mut doc, &used);
        add_to_page(&mut doc, a, font, content).unwrap();

        let contents = |doc: &Document, p| doc.get_dictionary(p).unwrap().get(b"Contents").unwrap().clone();
        assert_eq!(contents(&doc, a).as_array().unwrap().len(), 3);
        assert_eq!(contents(&doc, b), Object::Reference(draw));
        assert!(!doc.get_dictionary(shared).unwrap().has(b"Font"));
        assert_eq!(doc.get_object(draw).unwrap().as_stream().unwrap().content, b"0.5 0 0 0.5 0 0 cm");
    }

    #[test]
    fn real_engines_read_a_photo_and_a_scan_into_text_and_pdf() {
        use crate::engine::{OCROID, PDFCRAFT, WORDCRAFT};
        use crate::job::{Spec, convert_one};
        let (Some(ocroid), Some(pdfcraft), Some(wordcraft)) = (OCROID.find(), PDFCRAFT.find(), WORDCRAFT.find()) else { return };
        let dir = std::env::temp_dir().join("vf_ocroid_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let rtf = dir.join("foto.rtf");
        fs::write(&rtf, br"{\rtf1\ansi\deff0\fs40 Perch\'e9 la citt\'e0 dorme ancora.\par}").unwrap();
        let pdf = convert_one(&Spec { cli: wordcraft, out_ext: "pdf".into(), extra_args: vec![], env: vec![] }, &rtf, &dir).expect("a page");
        let photo = dir.join("foto.png");
        let mut cmd = Command::new(&pdfcraft);
        cmd.arg("render").arg(&pdf).arg("--page").arg("1").arg("--dpi").arg("150").arg("--out").arg(&photo);
        run_command(&mut cmd, &dir).expect("its picture");
        // a scan: a page that is only the picture
        let scan = crate::pdf::from_image(&pdfcraft, crate::engine::PHOTOCRAFT.find().as_deref(), &photo, &dir.join("scan")).expect("a scan");

        let out = dir.join("out");
        let spec = |ext: &str| Spec { cli: ocroid.clone(), out_ext: ext.into(), extra_args: vec![], env: vec![] };
        for src in [&photo, &scan] {
            let text = fs::read_to_string(convert(&spec("txt"), src, &out).expect("text")).unwrap();
            assert!(text.contains("Perch\u{e9} la citt\u{e0} dorme"), "{}: {text}", src.display());
            let searchable = convert(&spec("pdf"), src, &out).expect("searchable pdf");
            let found = fs::read_to_string(crate::pdf::export(&pdfcraft, &searchable, crate::pdf::Export::Txt, &out).expect("its text")).unwrap();
            assert!(found.contains("Perch\u{e9}") && found.contains("citt\u{e0}"), "{}: {found}", src.display());
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
