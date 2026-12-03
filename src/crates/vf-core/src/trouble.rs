//! What a person is told when a conversion fails. The engines report in English, with their own name and the paths
//! of working files in front; the known cases are said in the person's language, and the rest is shown without the
//! clutter. Only the apps' and the hub's windows use this: the command line and the MCP server keep the raw words.

use std::path::Path;

/// What kind of failure the raw message of a conversion tells.
#[derive(Debug, PartialEq)]
enum Trouble {
    /// The file has no bytes.
    Empty,
    /// It needs a password to open.
    Password,
    /// It is damaged, or not what its name says.
    Damaged,
    /// Anything else an engine said, cleaned.
    Engine(String),
    /// Our own words (already in the person's language, or already plain): shown as they are.
    Ours,
}

/// The words the engines and our readers use for a file they cannot make sense of.
const DAMAGED: [&str; 14] = [
    "not a valid zip",
    "invalid zip",
    "not a readable pdf",
    "unrecognised format",
    "unrecognized format",
    "unrecognized image format",
    "no suitable format reader",
    "not an epub",
    "not a kindle",
    "not a presentation",
    "isn't a .pst",
    "malformed data",
    "format error",
    "see the json report",
];

/// The message to show for `source`, whose conversion failed with `raw`.
pub fn explain(source: &Path, raw: &str) -> String {
    let empty = std::fs::metadata(source).is_ok_and(|m| m.is_file() && m.len() == 0);
    let kind = crate::sniff::ext_or_kind(source).to_uppercase();
    let (key, args): (&str, Vec<(&str, String)>) = match classify(empty, raw) {
        Trouble::Empty => ("err.empty", vec![]),
        Trouble::Password => ("err.password", vec![]),
        Trouble::Damaged if !kind.is_empty() => ("err.damaged", vec![("type", kind)]),
        Trouble::Damaged => ("err.engine", vec![("msg", bare(raw))]),
        Trouble::Engine(msg) => ("err.engine", vec![("msg", msg)]),
        Trouble::Ours => return raw.to_owned(),
    };
    let args: Vec<(&str, &str)> = args.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let said = crate::tf(key, &args);
    // a program without these texts keeps the raw message
    if said == key {
        return raw.to_owned();
    }
    // the apps with a password field add where to type it (`job::run_command`): keep that
    let hint = crate::t("job.password_hint");
    if key == "err.password" && raw.ends_with(&hint) { said + &hint } else { said }
}

fn classify(empty: bool, raw: &str) -> Trouble {
    let low = raw.to_lowercase();
    // cancelled, or refused for a reason that is the message itself
    if raw == crate::job::CANCELLED || low.contains("drm") {
        return Trouble::Ours;
    }
    if empty {
        return Trouble::Empty;
    }
    // "wrong password" is another thing: the person did give one
    if (low.contains("protected by a password") || low.contains("password protected") || low.contains("password-protected") || low.contains("is encrypted"))
        && !low.contains("wrong")
        && !low.contains("incorrect")
    {
        return Trouble::Password;
    }
    if DAMAGED.iter().any(|w| low.contains(w)) {
        return Trouble::Damaged;
    }
    if from_an_engine(raw) { Trouble::Engine(bare(raw)) } else { Trouble::Ours }
}

/// An engine's own line: `wordcraft-cli: …`, `codec: …`, or one that begins with the path of a file.
fn from_an_engine(raw: &str) -> bool {
    let name = raw.split(": ").next().unwrap_or_default();
    name.ends_with("craft-cli") || ["codec", "media", "unsupported audio", "unsupported media"].contains(&name) || starts_with_path(raw)
}

fn starts_with_path(s: &str) -> bool {
    let b = s.as_bytes();
    (b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')) || (s.starts_with('/') && s[1..].contains('/'))
}

/// The message without the program's name, the step it was at, and the folders of the paths in it.
fn bare(raw: &str) -> String {
    let mut s = raw;
    if let Some((name, rest)) = s.split_once(": ")
        && name.ends_with("craft-cli")
    {
        s = rest;
    }
    // `step 1 (doc_open): …`
    if s.starts_with("step ")
        && let Some((_, rest)) = s.split_once("): ")
    {
        s = rest;
    }
    let mut out = String::new();
    let mut rest = s;
    while let Some(at) = rest.char_indices().find(|(i, _)| (*i == 0 || rest[..*i].ends_with([' ', '\'', '"', '('])) && starts_with_path(&rest[*i..])).map(|(i, _)| i) {
        out.push_str(&rest[..at]);
        let path = &rest[at..];
        // a path may hold spaces: it ends at a quote, or where the message goes on after a colon
        let end = ["'", "\"", ": "].iter().filter_map(|e| path[2..].find(e).map(|i| i + 2)).min().unwrap_or(path.len());
        out.push_str(path[..end].rsplit(['\\', '/']).next().unwrap_or_default());
        rest = &path[end..];
    }
    out.push_str(rest);
    out.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_known_failures_are_recognised() {
        assert_eq!(classify(true, "wordcraft-cli: not a valid zip package"), Trouble::Empty);
        for raw in [
            "wordcraft-cli: not a valid zip package: invalid Zip archive: Could not find EOCD",
            "pdfcraft-cli: batch: one or more files failed; see the JSON report",
            "codec: unrecognized image format",
            r"C:\a\rotto.mp3: unsupported audio: core (probe): no suitable format reader found",
            "not a Kindle file (no MOBI header)",
        ] {
            assert_eq!(classify(false, raw), Trouble::Damaged, "{raw}");
        }
        assert_eq!(classify(false, "pdfcraft-cli: step 1 (doc_open): the document is protected by a password"), Trouble::Password);
        // our own refusals and already translated messages stay as they are
        for raw in ["Questo file non è un disegno DWG valido.", "This video has no sound to take.", "This book is protected by DRM.", "timeout oltre 10 minuti"] {
            assert_eq!(classify(false, raw), Trouble::Ours, "{raw}");
        }
    }

    #[test]
    fn engine_words_lose_their_name_step_and_folders() {
        assert_eq!(bare("pdfcraft-cli: step 3 (doc_save): disk full"), "disk full");
        assert_eq!(
            bare(r"gridcraft-cli: We can't open 'C:\Users\a b\Temp\x\conti 2026.xlsx': it is locked"),
            "We can't open 'conti 2026.xlsx': it is locked"
        );
        assert_eq!(bare(r"C:\Users\x\My Videos\gita.mp4: media: unsupported media"), "gita.mp4: media: unsupported media");
        assert_eq!(bare("deckcraft-cli: cannot write /home/a/out dir/p.pdf: denied"), "cannot write p.pdf: denied");
        assert_eq!(bare("exit code 3"), "exit code 3");
    }
}
