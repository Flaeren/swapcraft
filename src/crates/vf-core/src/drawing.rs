//! EPUB pages that are SVG drawings, drawn by VectorCraft for the PDF (see `ENGINE-WORKAROUNDS.md`). A drawing is
//! made self-contained first (its pictures inside it, nothing else it names is ever opened), the book's fonts are
//! handed to the engine under the names they really have, and all pages are drawn in one run.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde_json::json;

use crate::epub::base64_encode;
use crate::job;

/// A font the book carries: the name its style sheet gives it, and the file.
#[derive(Clone, Debug)]
pub struct BookFont {
    pub css_name: String,
    pub data: Vec<u8>,
}

/// A long book of drawings takes under a second a page; this only stops a hung engine.
const LIMIT: Duration = Duration::from_secs(60 * 60);

fn find_from(haystack: &str, needle: &str, from: usize) -> Option<usize> {
    // ASCII lowering keeps byte positions
    haystack.as_bytes()[from..].windows(needle.len()).position(|w| w.eq_ignore_ascii_case(needle.as_bytes())).map(|i| from + i)
}

/// Takes out every stretch from `open` up to and including `close`.
fn without_stretches(text: &str, open: &str, close: &str) -> String {
    let mut out = String::new();
    let mut at = 0;
    while let Some(start) = find_from(text, open, at) {
        out.push_str(&text[at..start]);
        at = find_from(text, close, start + open.len()).map_or(text.len(), |end| end + close.len());
    }
    out.push_str(&text[at..]);
    out
}

/// The drawing with nothing outside it: `picture` turns a reference into the file's type and bytes; a reference it
/// does not know (a web address, a file of this PC) is emptied. References inside the drawing (`#id`) stay.
pub fn self_contained(svg: &str, picture: &mut dyn FnMut(&str) -> Option<(&'static str, Vec<u8>)>) -> String {
    // style sheet instructions and a DOCTYPE (which can declare entities) are not needed to draw
    let svg = without_stretches(&without_stretches(svg, "<?xml-stylesheet", "?>"), "<!DOCTYPE", ">");
    let svg = without_stretches(&svg, "@import", ";");
    // `href="…"`, `xlink:href='…'`, `src="…"`
    let mut out = String::new();
    let mut at = 0;
    loop {
        let next = ["href", "src"].iter().filter_map(|n| find_from(&svg, n, at).map(|i| (i, i + n.len()))).min();
        let Some((_, after)) = next else { break };
        let rest = &svg[after..];
        let value = rest.trim_start().strip_prefix('=').map(str::trim_start).and_then(|r| {
            let quote = r.chars().next().filter(|c| matches!(c, '"' | '\''))?;
            let body = &r[1..];
            body.find(quote).map(|end| (svg.len() - body.len(), end))
        });
        let Some((from, length)) = value else {
            out.push_str(&svg[at..after]);
            at = after;
            continue;
        };
        out.push_str(&svg[at..from]);
        let old = &svg[from..from + length];
        // a picture that is itself a drawing is left out: it would come in without being made self-contained
        if old.starts_with('#') || (old.starts_with("data:image/") && !old.starts_with("data:image/svg")) {
            out.push_str(old);
        } else if let Some((mime, data)) = picture(old).filter(|(mime, _)| !mime.contains("svg")) {
            out.push_str(&format!("data:{mime};base64,{}", base64_encode(&data)));
        }
        at = from + length;
    }
    out.push_str(&svg[at..]);
    // `url(...)` in styles: only a place inside the drawing may be named
    let mut clean = String::new();
    let mut at = 0;
    while let Some(open) = find_from(&out, "url(", at) {
        let inside = out[open + 4..].trim_start_matches([' ', '"', '\'']);
        clean.push_str(&out[at..open]);
        clean.push_str(if inside.starts_with('#') { "url(" } else { "none(" });
        at = open + 4;
    }
    clean.push_str(&out[at..]);
    clean
}

/// `@font-face` rules of a style sheet: (family name, address of the file).
pub fn font_faces(css: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(open) = find_from(css, "@font-face", at) {
        let Some(start) = css[open..].find('{').map(|i| open + i + 1) else { break };
        let end = css[start..].find('}').map_or(css.len(), |i| start + i);
        let block = &css[start..end];
        at = end;
        let unquoted = |s: &str| s.trim().trim_matches(['"', '\'']).to_owned();
        let family = block.split(';').find_map(|d| d.split_once(':').filter(|(p, _)| p.trim().eq_ignore_ascii_case("font-family")).map(|(_, v)| unquoted(v)));
        let file = find_from(block, "url(", 0).and_then(|u| block[u + 4..].split_once(')')).map(|(v, _)| unquoted(v));
        if let (Some(family), Some(file)) = (family, file) {
            out.push((family, file));
        }
    }
    out
}

/// What a font file calls itself: family, italic, weight.
fn real_name(data: &[u8]) -> Option<(String, bool, u16)> {
    let face = ttf_parser::Face::parse(data, 0).ok()?;
    let name = |id: u16| face.names().into_iter().filter(|n| n.name_id == id).find_map(|n| n.to_string());
    let family = name(ttf_parser::name_id::TYPOGRAPHIC_FAMILY).or_else(|| name(ttf_parser::name_id::FAMILY))?;
    (!family.contains(['\'', '"', ';', '<', '>', '&', '{', '}'])).then(|| (family, face.is_italic(), face.weight().to_number()))
}

/// The engine does not read `@font-face`: every place that asks for a book font by the sheet's name asks for the
/// font's own family, slant and weight instead.
pub fn renamed_fonts(svg: &str, names: &[(String, String, bool, u16)]) -> String {
    let mut out = svg.to_owned();
    for (css_name, family, italic, weight) in names {
        let slant = if *italic { "italic" } else { "normal" };
        let declaration = format!("font-family:'{family}';font-style:{slant};font-weight:{weight}");
        for quote in ["", "'", "\""] {
            for end in [";", "}", "\"", "'"] {
                let old = format!("font-family:{quote}{css_name}{quote}{end}");
                // inside `style="…"` the value must not close the attribute
                out = out.replace(&old, &format!("{declaration}{end}"));
            }
            if !quote.is_empty() {
                out = out.replace(&format!("font-family={quote}{css_name}{quote}"), &format!("font-family={quote}{family}{quote}"));
            }
        }
    }
    out
}

/// Draws each of `drawings` into its own one-page PDF in `tmp`, in one run of VectorCraft.
pub fn render(cli: &Path, drawings: &[&str], fonts: &[BookFont], tmp: &Path) -> Result<Vec<PathBuf>, String> {
    let io = |e: std::io::Error| e.to_string();
    let font_dir = tmp.join("fonts");
    fs::create_dir_all(&font_dir).map_err(io)?;
    let mut names = Vec::new();
    for (i, font) in fonts.iter().enumerate() {
        let Some((family, italic, weight)) = real_name(&font.data) else { continue };
        let kind = if font.data.starts_with(b"OTTO") { "otf" } else { "ttf" };
        fs::write(font_dir.join(format!("f{i}.{kind}")), &font.data).map_err(io)?;
        names.push((font.css_name.clone(), family, italic, weight));
    }
    let mut script = Vec::new();
    if !names.is_empty() {
        script.push(json!({ "command": "prefs.set", "params": { "key": "fontsFolder", "value": font_dir.to_string_lossy() } }));
    }
    let mut pages = Vec::new();
    for (i, svg) in drawings.iter().enumerate() {
        let (page, out) = (tmp.join(format!("page{i}.svg")), tmp.join(format!("page{i}.pdf")));
        fs::write(&page, renamed_fonts(svg, &names)).map_err(io)?;
        script.push(json!({ "command": "file.open", "params": { "path": page.to_string_lossy() } }));
        script.push(json!({ "command": "document.export", "params": { "path": out.to_string_lossy() } }));
        script.push(json!({ "command": "file.close" }));
        pages.push(out);
    }
    let script_file = tmp.join("draw.jsonl");
    fs::write(&script_file, script.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")).map_err(io)?;
    let mut cmd = Command::new(cli);
    // nothing of this run is kept in the user's VectorCraft settings
    cmd.arg("run").arg("--commands").arg(&script_file).env("VECTORCRAFT_NO_PREFS", "1");
    job::run_command_for(&mut cmd, tmp, LIMIT)?;
    match pages.iter().all(|p| p.is_file()) {
        true => Ok(pages),
        false => Err("VectorCraft finished but did not draw every page".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_opens_nothing_outside_itself() {
        let svg = "<?xml version=\"1.0\"?><?xml-stylesheet href=\"s.css\"?><!DOCTYPE svg><svg viewBox=\"0 0 1 1\"><style>@import \"x.css\";.a{fill:url(#g);filter:url( 'http://x/y')}</style>\
            <image xlink:href=\"../Image/c.png\"/><image href = 'file:///C:/secret.png'/><use href=\"#g\"/><a href=\"http://example.com\">x</a></svg>";
        let out = self_contained(svg, &mut |r| (r == "../Image/c.png").then(|| ("image/png", b"PNG".to_vec())));
        assert!(out.contains("xlink:href=\"data:image/png;base64,UE5H\"") && out.contains("<use href=\"#g\"/>") && out.contains("url(#g)"), "{out}");
        for gone in ["secret", "example.com", "http://x", "s.css", "x.css", "DOCTYPE"] {
            let left = out.replace("none( 'http://x/y')", "");
            assert!(!left.contains(gone), "{gone}: {out}");
        }
        assert!(out.contains("viewBox=\"0 0 1 1\""), "{out}");
    }

    #[test]
    fn a_drawing_inside_a_drawing_does_not_get_in() {
        let svg = "<svg><image href=\"data:image/svg+xml;base64,AAAA\"/><image href=\"in.svg\"/><image href=\"data:image/png;base64,BBBB\"/></svg>";
        let out = self_contained(svg, &mut |_| Some(("image/svg+xml", b"<svg/>".to_vec())));
        assert_eq!(out, "<svg><image href=\"\"/><image href=\"\"/><image href=\"data:image/png;base64,BBBB\"/></svg>");
    }

    #[test]
    fn the_sheets_font_names_become_the_fonts_own() {
        let css = "@font-face {\n\tfont-family:Gara-Italic-08;\n\tfont-style:normal;\n\tsrc:url(../Font/i.otf);\n}\n@font-face{font-family:'B C';src:url(\"b.ttf\") format('truetype')}";
        assert_eq!(font_faces(css), [("Gara-Italic-08".to_owned(), "../Font/i.otf".to_owned()), ("B C".to_owned(), "b.ttf".to_owned())]);
        let names = [("Gara-Italic-08".to_owned(), "Garamond Pro".to_owned(), true, 400)];
        let out = renamed_fonts(".a{font-family:Gara-Italic-08;size:1}<t style=\"font-family:Gara-Italic-08\" font-family=\"Gara-Italic-08\"/>", &names);
        assert_eq!(
            out,
            ".a{font-family:'Garamond Pro';font-style:italic;font-weight:400;size:1}<t style=\"font-family:'Garamond Pro';font-style:italic;font-weight:400\" font-family=\"Garamond Pro\"/>"
        );
    }
}
