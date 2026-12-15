//! Makes the PDF of a drawing lighter without changing what one sees. CADCraft writes coordinates with up to seven
//! digits, every filled shape as a heap of triangles and every fine dashed line as thousands of dashes: a real plan
//! weighed 77 MB (600 MB once unpacked, which is what a viewer has to read). Here the page content is read once, as
//! a stream, and written again with:
//! - coordinates to 1/100 of a point (0.0035 mm on paper);
//! - two triangles that share a side as one four-sided shape, and as a rectangle when they are one;
//! - dashes that touch, or are less than 1/100 of a point apart, as one line.
//!
//! On request it also leaves out machine codes (`8-4-4-4-12` identifiers) that some programs write all over a plan.
//! Whatever it does not know makes it give up on that page, which then stays as it was.

use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::Path;

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use lopdf::{Document, Object};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stats {
    /// Something is drawn: a path that is filled or stroked, a text, an image. False on an empty sheet.
    pub drawn: bool,
    /// Machine codes left out.
    pub codes: usize,
    /// The box around what is drawn on the page (the last one, when there are several): `[x0, y0, x1, y1]` in points,
    /// origin at the bottom left. A letter counts as a square of its size.
    pub ink: Option<[f64; 4]>,
}

fn around(ink: &mut Option<[f64; 4]>, x: f64, y: f64) {
    let b = ink.get_or_insert([x, y, x, y]);
    *b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
}

/// Rewrites the pages of `path` in place. A page it cannot read is left alone (and counts as drawn).
pub fn slim_file(path: &Path, hide_codes: bool) -> Result<Stats, String> {
    let mut doc = Document::load(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut all = Stats::default();
    let mut changed = false;
    for page in doc.get_pages().into_values().collect::<Vec<_>>() {
        let streams = doc.get_page_contents(page);
        // a page in several streams may break in the middle of anything: those are not ours
        let [id] = streams[..] else {
            all.drawn |= !streams.is_empty();
            continue;
        };
        let Ok(Object::Stream(s)) = doc.get_object_mut(id) else { continue };
        let flate = matches!(s.dict.get(b"Filter"), Ok(Object::Name(n)) if n == b"FlateDecode") && !s.dict.has(b"DecodeParms");
        let done = if flate {
            slim(BufReader::with_capacity(1 << 16, ZlibDecoder::new(&s.content[..])), hide_codes)
        } else if !s.dict.has(b"Filter") {
            slim(&s.content[..], hide_codes)
        } else {
            all.drawn = true;
            continue;
        };
        match done {
            Ok((bytes, stats)) => {
                all.drawn |= stats.drawn;
                all.codes += stats.codes;
                all.ink = stats.ink;
                if bytes.len() < s.content.len() || stats.codes > 0 {
                    s.dict.set("Filter", "FlateDecode");
                    s.set_content(bytes);
                    changed = true;
                }
            }
            Err(_) => all.drawn = true,
        }
    }
    if changed {
        doc.save(path).map_err(|e| e.to_string())?;
    }
    Ok(all)
}

/// The content rewritten and compressed.
fn slim(input: impl BufRead, hide_codes: bool) -> io::Result<(Vec<u8>, Stats)> {
    let mut w = Writer::new(BufWriter::with_capacity(1 << 16, ZlibEncoder::new(Vec::new(), Compression::new(7))), hide_codes);
    w.run(input)?;
    let bytes = w.out.into_inner().map_err(|e| e.into_error())?.finish()?;
    Ok((bytes, w.stats))
}

fn odd(what: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, what)
}

// ---------- reading ----------

struct Lexer<R> {
    r: R,
    ahead: Option<u8>,
}

impl<R: BufRead> Lexer<R> {
    fn byte(&mut self) -> io::Result<Option<u8>> {
        if let Some(b) = self.ahead.take() {
            return Ok(Some(b));
        }
        let b = self.r.fill_buf()?.first().copied();
        if b.is_some() {
            self.r.consume(1);
        }
        Ok(b)
    }

    fn need(&mut self) -> io::Result<u8> {
        self.byte()?.ok_or_else(|| odd("the content ends too soon"))
    }

    fn string(&mut self, out: &mut Vec<u8>) -> io::Result<()> {
        let mut depth = 1;
        while depth > 0 {
            let b = self.need()?;
            out.push(b);
            match b {
                b'\\' => out.push(self.need()?),
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ => {}
            }
        }
        Ok(())
    }

    /// The next token into `out`: a number, a name, a string, a whole array or dictionary, an operator. False at the end.
    fn token(&mut self, out: &mut Vec<u8>) -> io::Result<bool> {
        out.clear();
        let first = loop {
            match self.byte()? {
                None => return Ok(false),
                Some(b) if space(b) => {}
                Some(b) => break b,
            }
        };
        out.push(first);
        match first {
            b'(' => self.string(out)?,
            b'[' | b'<' => {
                let mut open = 1;
                while open > 0 {
                    let b = self.need()?;
                    out.push(b);
                    match b {
                        b'(' => self.string(out)?,
                        b'[' | b'<' => open += 1,
                        b']' | b'>' => open -= 1,
                        b'%' => return Err(odd("a comment")),
                        _ => {}
                    }
                }
            }
            b'%' | b')' | b']' | b'>' | b'{' | b'}' => return Err(odd("a token out of place")),
            _ => loop {
                match self.byte()? {
                    None => break,
                    Some(b) if space(b) => break,
                    Some(b) if b"()<>[]{}/%".contains(&b) => {
                        self.ahead = Some(b);
                        break;
                    }
                    Some(b) => out.push(b),
                }
            },
        }
        Ok(true)
    }
}

fn space(b: u8) -> bool {
    matches!(b, b' ' | b'\n' | b'\r' | b'\t' | 0 | 12)
}

// ---------- paths ----------

/// Hundredths of a point.
type P = (i64, i64);

#[derive(Clone, Debug, PartialEq)]
enum Seg {
    L(P),
    C(P, P, P),
}

#[derive(Clone, Debug, PartialEq)]
enum Sub {
    Path { start: P, segs: Vec<Seg>, closed: bool },
    Rect(i64, i64, i64, i64),
}

fn cross(a: P, b: P, c: P) -> i128 {
    (b.0 - a.0) as i128 * (c.1 - a.1) as i128 - (b.1 - a.1) as i128 * (c.0 - a.0) as i128
}

impl Sub {
    /// The corners, when all its sides are straight.
    fn corners(&self) -> Option<Vec<P>> {
        let Sub::Path { start, segs, .. } = self else { return None };
        let mut v = Vec::with_capacity(segs.len() + 1);
        v.push(*start);
        for s in segs {
            match s {
                Seg::L(p) => v.push(*p),
                Seg::C(..) => return None,
            }
        }
        // the side back to the start is the filling's own
        if v.len() > 3 && v.last() == v.first() {
            v.pop();
        }
        Some(v)
    }
}

/// Adds `s` to a path that will be filled (nonzero rule).
fn add_filled(subs: &mut Vec<Sub>, s: Sub) {
    if subs.last() == Some(&s) {
        return;
    }
    if let Some(new) = s.corners()
        && let [a, c, d] = new[..]
        && let Some(old) = subs.last().and_then(Sub::corners)
        && let [a0, b, c0] = old[..]
        && (a0, c0) == (a, c)
    {
        let (one, two) = (cross(a, b, c), cross(a, c, d));
        // the same way round: side by side, never one over the other
        if (one > 0 && two > 0) || (one < 0 && two < 0) {
            subs.pop();
            let across = a.1 == b.1 && b.0 == c.0 && c.1 == d.1 && d.0 == a.0;
            let upright = a.0 == b.0 && b.1 == c.1 && c.0 == d.0 && d.1 == a.1;
            subs.push(if across || upright {
                Sub::Rect(a.0.min(c.0), a.1.min(c.1), (a.0 - c.0).abs(), (a.1 - c.1).abs())
            } else {
                Sub::Path { start: a, segs: vec![Seg::L(b), Seg::L(c), Seg::L(d)], closed: true }
            });
            return;
        }
    }
    subs.push(s);
}

/// Where a straight run along an axis is going: (1,0), (-1,0), (0,1), (0,-1).
fn heading(a: P, b: P) -> Option<(i64, i64)> {
    match (b.0 - a.0, b.1 - a.1) {
        (x, 0) if x != 0 => Some((x.signum(), 0)),
        (0, y) if y != 0 => Some((0, y.signum())),
        _ => None,
    }
}

/// Adds `s` to a path that will be stroked with round ends and round corners.
fn add_stroked(subs: &mut Vec<Sub>, s: Sub) {
    if subs.last() == Some(&s) {
        return;
    }
    if let Sub::Path { start, segs, closed: false } = &s
        && let [Seg::L(end)] = segs[..]
        && let Some(Sub::Path { start: first, segs: before, closed: false }) = subs.last_mut()
        && let Some(Seg::L(last)) = before.last().cloned()
    {
        let from = match before.len() {
            1 => *first,
            n => match before[n - 2] {
                Seg::L(p) | Seg::C(_, _, p) => p,
            },
        };
        let way = heading(from, last);
        // the next dash of the same straight line, a hundredth of a point away at most
        let ahead = |w: (i64, i64)| {
            let gap = ((start.0 - last.0) * w.0, (start.1 - last.1) * w.1);
            (gap.0 + gap.1) <= 1 && (gap.0 + gap.1) >= 0 && (w.0 == 0 || start.1 == last.1) && (w.1 == 0 || start.0 == last.0)
        };
        if way.is_some_and(|w| ahead(w) && (heading(*start, end) == Some(w) || *start == end)) {
            if let Some(Seg::L(p)) = before.last_mut() {
                *p = end;
            }
            return;
        }
        if *start == last {
            if end != last {
                before.push(Seg::L(end));
            }
            return;
        }
    }
    subs.push(s);
}

// ---------- writing ----------

#[derive(Clone, Copy)]
struct State {
    /// From this space to the page.
    to_page: [f64; 6],
    /// The space is scaled here: a hundredth of a unit may be a lot.
    scaled: bool,
    round_cap: bool,
    round_join: bool,
    dashed: bool,
}

impl Default for State {
    fn default() -> Self {
        Self { to_page: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], scaled: false, round_cap: false, round_join: false, dashed: false }
    }
}

impl State {
    fn page(&self, x: f64, y: f64) -> (f64, f64) {
        let m = &self.to_page;
        (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
    }

    /// `cm`: the space given by `a` inside this one.
    fn enter(&mut self, a: [f64; 6]) {
        let m = self.to_page;
        let (e, f) = self.page(a[4], a[5]);
        self.to_page =
            [a[0] * m[0] + a[1] * m[2], a[0] * m[1] + a[1] * m[3], a[2] * m[0] + a[3] * m[2], a[2] * m[1] + a[3] * m[3], e, f];
        self.scaled = true;
    }
}

fn parse(a: &[u8]) -> io::Result<f64> {
    let x: Option<f64> = std::str::from_utf8(a).ok().and_then(|s| s.parse().ok());
    x.filter(|x| x.abs() < 1e12).ok_or_else(|| odd("not a number"))
}

/// One letter as CADCraft writes it: `q … cm … BT … Tj ET Q`, with nothing else inside.
#[derive(Default)]
struct Letter {
    bytes: Vec<u8>,
    /// The size and the direction (the first four numbers of `cm`).
    size: Option<[f64; 4]>,
    glyph: Vec<u8>,
}

struct Writer<W: Write> {
    out: W,
    hide_codes: bool,
    stats: Stats,
    state: State,
    stack: Vec<State>,
    subs: Vec<Sub>,
    open: Option<(P, Vec<Seg>)>,
    at: P,
    clip: Option<&'static [u8]>,
    /// The box around a path in a scaled space, until it is painted.
    far: Option<[f64; 4]>,
    /// The letter being read, and the state to go back to.
    letter: Option<Letter>,
    letters: Vec<Letter>,
    line: Vec<u8>,
}

/// Where the hyphens of a code are.
const HYPHENS: [usize; 4] = [8, 13, 18, 23];
const CODE: usize = 36;

/// Are these 36 letters an `8-4-4-4-12` code? The font's own numbers are all there is, and they are enough: the same
/// sign in the four places, nowhere else, and at most 16 (22 in mixed case) different ones around it.
fn is_code(l: &[Letter]) -> bool {
    let hyphen = &l[HYPHENS[0]].glyph;
    let mut kinds: Vec<&[u8]> = Vec::new();
    for (i, x) in l.iter().enumerate() {
        // turned letters differ in the last digit
        let alike = matches!((x.size, l[0].size), (Some(a), Some(b)) if a.iter().zip(b).all(|(a, b)| (a - b).abs() <= 1e-3 * b.abs().max(1.0)));
        if !alike || (x.glyph == *hyphen) != HYPHENS.contains(&i) {
            return false;
        }
        if x.glyph != *hyphen && !kinds.contains(&&x.glyph[..]) {
            kinds.push(&x.glyph);
        }
    }
    (4..=22).contains(&kinds.len())
}

impl<W: Write> Writer<W> {
    fn new(out: W, hide_codes: bool) -> Self {
        Self {
            out,
            hide_codes,
            stats: Stats::default(),
            state: State::default(),
            stack: Vec::new(),
            subs: Vec::new(),
            open: None,
            at: (0, 0),
            clip: None,
            far: None,
            letter: None,
            letters: Vec::new(),
            line: Vec::new(),
        }
    }

    fn run(&mut self, input: impl BufRead) -> io::Result<()> {
        let mut lexer = Lexer { r: input, ahead: None };
        let mut args: Vec<Vec<u8>> = Vec::new();
        let mut n = 0;
        loop {
            if args.len() == n {
                args.push(Vec::new());
            }
            if !lexer.token(&mut args[n])? {
                break;
            }
            let t = &args[n];
            let operator = (t[0].is_ascii_alphabetic() || t[0] == b'\'' || t[0] == b'"') && !matches!(&t[..], b"true" | b"false" | b"null");
            if operator {
                let op = std::mem::take(&mut args[n]);
                self.operator(&args[..n], &op)?;
                args[n] = op;
                n = 0;
            } else {
                n += 1;
                if n > 64 {
                    return Err(odd("too many values"));
                }
            }
        }
        if n > 0 || self.open.is_some() || !self.subs.is_empty() || !self.stack.is_empty() {
            return Err(odd("the content ends in the middle"));
        }
        self.flush_letters()?;
        self.out.flush()
    }

    fn verbatim(args: &[Vec<u8>], op: &[u8], to: &mut Vec<u8>) {
        for a in args {
            to.extend_from_slice(a);
            to.push(b' ');
        }
        to.extend_from_slice(op);
        to.push(b'\n');
    }

    fn operator(&mut self, args: &[Vec<u8>], op: &[u8]) -> io::Result<()> {
        match op {
            b"BI" => return Err(odd("an image in the content")),
            b"q" => self.stack.push(self.state),
            b"Q" => self.state = self.stack.pop().ok_or_else(|| odd("one Q too many"))?,
            b"cm" => {
                if args.len() != 6 {
                    return Err(odd("a cm with the wrong values"));
                }
                let mut v = [0.0; 6];
                for (to, a) in v.iter_mut().zip(args) {
                    *to = parse(a)?;
                }
                self.state.enter(v);
            }
            b"J" => self.state.round_cap = args.first().is_some_and(|a| a == b"1"),
            b"j" => self.state.round_join = args.first().is_some_and(|a| a == b"1"),
            b"d" => self.state.dashed = args.first().is_none_or(|a| a.iter().any(u8::is_ascii_digit)),
            // the graphics state may carry any of the above
            b"gs" => (self.state.round_cap, self.state.round_join) = (false, false),
            b"Tj" | b"TJ" | b"'" | b"\"" | b"Do" | b"sh" | b"f" | b"F" | b"f*" | b"S" | b"s" | b"B" | b"B*" | b"b" | b"b*" => {
                self.stats.drawn = true;
                if matches!(op, b"Tj" | b"TJ" | b"'" | b"\"" | b"Do") {
                    for (x, y) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                        let (x, y) = self.state.page(x, y);
                        around(&mut self.stats.ink, x, y);
                    }
                } else if let Some(b) = self.far.take() {
                    around(&mut self.stats.ink, b[0], b[1]);
                    around(&mut self.stats.ink, b[2], b[3]);
                }
            }
            b"n" => self.far = None,
            b"m" | b"l" | b"c" | b"v" | b"y" if self.state.scaled => {
                for p in args.chunks_exact(2) {
                    let (x, y) = self.state.page(parse(&p[0])?, parse(&p[1])?);
                    around(&mut self.far, x, y);
                }
            }
            b"re" if self.state.scaled && args.len() == 4 => {
                let (x, y, w, h) = (parse(&args[0])?, parse(&args[1])?, parse(&args[2])?, parse(&args[3])?);
                for (x, y) in [(x, y), (x + w, y), (x, y + h), (x + w, y + h)] {
                    let (x, y) = self.state.page(x, y);
                    around(&mut self.far, x, y);
                }
            }
            _ => {}
        }
        if self.hide_codes && self.letter_operator(args, op)? {
            return Ok(());
        }
        if !self.state.scaled && self.path_operator(args, op)? {
            return Ok(());
        }
        self.line.clear();
        Self::verbatim(args, op, &mut self.line);
        self.out.write_all(&self.line)
    }

    // ---------- machine codes ----------

    /// Keeps letters aside until the text they make is complete. True when the operator was taken.
    fn letter_operator(&mut self, args: &[Vec<u8>], op: &[u8]) -> io::Result<bool> {
        if op == b"q" {
            self.give_up_letter()?;
            let mut l = Letter::default();
            Self::verbatim(args, op, &mut l.bytes);
            self.letter = Some(l);
            return Ok(true);
        }
        let Some(l) = &mut self.letter else {
            self.flush_letters()?;
            return Ok(false);
        };
        match op {
            b"cm" if l.size.is_none() && args.len() == 6 => l.size = Some([parse(&args[0])?, parse(&args[1])?, parse(&args[2])?, parse(&args[3])?]),
            b"Tj" if l.glyph.is_empty() && args.len() == 1 => l.glyph.clone_from(&args[0]),
            b"rg" | b"g" | b"k" | b"BT" | b"ET" | b"Tr" | b"Tf" | b"Tm" => {}
            b"Q" if !l.glyph.is_empty() => {
                Self::verbatim(args, op, &mut l.bytes);
                self.letters.extend(self.letter.take());
                if self.letters.len() > 100_000 {
                    self.flush_letters()?;
                }
                return Ok(true);
            }
            _ => {
                self.give_up_letter()?;
                return Ok(false);
            }
        }
        Self::verbatim(args, op, &mut l.bytes);
        Ok(true)
    }

    /// What was being read is not a letter after all.
    fn give_up_letter(&mut self) -> io::Result<()> {
        if let Some(l) = self.letter.take() {
            self.flush_letters()?;
            self.out.write_all(&l.bytes)?;
        }
        Ok(())
    }

    fn flush_letters(&mut self) -> io::Result<()> {
        let letters = std::mem::take(&mut self.letters);
        let mut i = 0;
        while i < letters.len() {
            if letters.get(i..i + CODE).is_some_and(is_code) {
                self.stats.codes += 1;
                i += CODE;
            } else {
                self.out.write_all(&letters[i].bytes)?;
                i += 1;
            }
        }
        Ok(())
    }

    // ---------- paths ----------

    fn path_operator(&mut self, args: &[Vec<u8>], op: &[u8]) -> io::Result<bool> {
        let want = match op {
            b"m" | b"l" => 2,
            b"c" => 6,
            b"v" | b"y" | b"re" => 4,
            b"h" | b"W" | b"W*" | b"f" | b"F" | b"f*" | b"S" | b"s" | b"B" | b"B*" | b"b" | b"b*" | b"n" => 0,
            _ => return Ok(false),
        };
        if args.len() != want {
            return Err(odd("a path operator with the wrong values"));
        }
        let mut v = [0i64; 6];
        for (to, a) in v.iter_mut().zip(args) {
            *to = (parse(a)? * 100.0).round() as i64;
        }
        let (a, b, c) = ((v[0], v[1]), (v[2], v[3]), (v[4], v[5]));
        match op {
            b"m" => {
                self.finish_sub(false);
                self.open = Some((a, Vec::new()));
                self.at = a;
            }
            b"l" => self.seg(Seg::L(a), a),
            b"c" => self.seg(Seg::C(a, b, c), c),
            b"v" => self.seg(Seg::C(self.at, a, b), b),
            b"y" => self.seg(Seg::C(a, b, b), b),
            b"re" => {
                self.finish_sub(false);
                self.subs.push(Sub::Rect(a.0, a.1, b.0, b.1));
                self.at = a;
            }
            b"h" => self.finish_sub(true),
            b"W" => self.clip = Some(b"W"),
            b"W*" => self.clip = Some(b"W*"),
            _ => {
                self.finish_sub(false);
                self.paint(op)?;
            }
        }
        Ok(true)
    }

    fn seg(&mut self, s: Seg, end: P) {
        // after `h` a path goes on from where it started
        let at = self.at;
        self.open.get_or_insert_with(|| (at, Vec::new())).1.push(s);
        self.at = end;
    }

    fn finish_sub(&mut self, closed: bool) {
        if let Some((start, segs)) = self.open.take() {
            if closed {
                self.at = start;
            }
            self.subs.push(Sub::Path { start, segs, closed });
        }
    }

    fn paint(&mut self, op: &[u8]) -> io::Result<()> {
        let mut subs = std::mem::take(&mut self.subs);
        let fill = matches!(op, b"f" | b"F") && self.clip.is_none();
        let stroke = op == b"S" && self.clip.is_none() && self.state.round_cap && self.state.round_join && !self.state.dashed;
        if fill || stroke {
            let mut merged = Vec::with_capacity(subs.len());
            for s in subs.drain(..) {
                if fill { add_filled(&mut merged, s) } else { add_stroked(&mut merged, s) }
            }
            subs = merged;
        }
        if op != b"n" {
            self.ink_of(&subs);
        }
        for s in &subs {
            self.line.clear();
            let o = &mut self.line;
            match s {
                Sub::Rect(x, y, w, h) => {
                    point(o, (*x, *y));
                    point(o, (*w, *h));
                    o.extend_from_slice(b"re\n");
                }
                Sub::Path { start, segs, closed } => {
                    point(o, *start);
                    o.extend_from_slice(b"m\n");
                    for g in segs {
                        match g {
                            Seg::L(p) => {
                                point(o, *p);
                                o.extend_from_slice(b"l\n");
                            }
                            Seg::C(a, b, c) => {
                                point(o, *a);
                                point(o, *b);
                                point(o, *c);
                                o.extend_from_slice(b"c\n");
                            }
                        }
                    }
                    // a filled shape closes by itself
                    if *closed && !fill {
                        o.extend_from_slice(b"h\n");
                    }
                }
            }
            self.out.write_all(o)?;
        }
        if let Some(c) = self.clip.take() {
            self.out.write_all(c)?;
            self.out.write_all(b"\n")?;
        }
        self.out.write_all(op)?;
        self.out.write_all(b"\n")
    }
}

impl<W: Write> Writer<W> {
    fn ink_of(&mut self, subs: &[Sub]) {
        let mut add = |p: P| around(&mut self.stats.ink, p.0 as f64 / 100.0, p.1 as f64 / 100.0);
        for s in subs {
            match s {
                Sub::Rect(x, y, w, h) => {
                    add((*x, *y));
                    add((x + w, y + h));
                }
                Sub::Path { start, segs, .. } => {
                    add(*start);
                    for g in segs {
                        match g {
                            Seg::L(p) => add(*p),
                            Seg::C(a, b, c) => [*a, *b, *c].into_iter().for_each(&mut add),
                        }
                    }
                }
            }
        }
    }
}

fn point(o: &mut Vec<u8>, p: P) {
    number(o, p.0);
    number(o, p.1);
}

/// Hundredths as a plain decimal, with a space after.
fn number(o: &mut Vec<u8>, v: i64) {
    let (sign, n) = (if v < 0 { "-" } else { "" }, v.unsigned_abs());
    let (whole, cents) = (n / 100, n % 100);
    let _ = match cents {
        0 => write!(o, "{sign}{whole} "),
        c if c % 10 == 0 => write!(o, "{sign}{whole}.{} ", c / 10),
        c => write!(o, "{sign}{whole}.{c:02} "),
    };
}

/// Is one of the fonts of this PDF called `name` (its PostScript name, behind the `ABCDEF+` of a subset)?
pub fn uses_font(path: &Path, name: &str) -> bool {
    let Ok(doc) = Document::load(path) else { return false };
    doc.objects.values().any(|o| {
        o.as_dict().and_then(|d| d.get(b"BaseFont")).and_then(Object::as_name).is_ok_and(|n| {
            let n = String::from_utf8_lossy(n);
            n.rsplit('+').next() == Some(name)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    fn run(content: &str, hide: bool) -> (String, Stats) {
        let (bytes, stats) = slim(content.as_bytes(), hide).expect("read");
        let mut text = String::new();
        ZlibDecoder::new(&bytes[..]).read_to_string(&mut text).unwrap();
        (text.replace('\n', " ").trim().to_owned(), stats)
    }

    #[test]
    fn triangles_become_rectangles_and_four_sided_shapes() {
        let two = "0 0 m 10.00123 0 l 10.0049 5 l h 0 0 m 10.004 5 l 0 5 l h f";
        assert_eq!(run(two, false).0, "0 0 10 5 re f");
        let slanted = "0 0 m 10 1 l 11 6 l h 0 0 m 11 6 l 1 5 l h f";
        assert_eq!(run(slanted, false).0, "0 0 m 10 1 l 11 6 l 1 5 l f");
        // one over the other: they must stay two, the shape they make together is another one
        let folded = "0 0 m 10 0 l 10 5 l h 0 0 m 10 5 l 9 0 l h f";
        assert_eq!(run(folded, false).0.matches(" m").count(), 2);
        // stroked, the side they share is a line one sees
        assert_eq!(run("0 0 m 9 0 l 9 5 l h 0 0 m 9 5 l 0 5 l h S", false).0.matches('h').count(), 2);
    }

    #[test]
    fn touching_dashes_become_one_line_and_distant_ones_stay() {
        let dashes = "1 J 1 j 10 5 m 9.995 5 l 9.993 5 m 9.98 5 l 9.97 5 m 9.96 5 l S";
        assert_eq!(run(dashes, false).0, "1 J 1 j 10 5 m 9.96 5 l S");
        let apart = "1 J 1 j 10 5 m 9 5 l 8 5 m 7 5 l S";
        assert_eq!(run(apart, false).0, apart);
        let corner = "1 J 1 j 0 0 m 5 0 l 5 0 m 5 5 l S";
        assert_eq!(run(corner, false).0, "1 J 1 j 0 0 m 5 0 l 5 5 l S");
        // square ends show where a line stops
        let square = "0 0 m 5 0 l 5 0 m 5 5 l S";
        assert_eq!(run(square, false).0, square);
    }

    #[test]
    fn scaled_space_clips_and_texts_are_left_as_they_are() {
        for same in ["q 900 0 0 900 1 2 cm 0.00123 0.5 m 1 1 l S Q", "0 0 m 5 0 l 5 5 l h W n", "BT /F1 1 Tf (a\\) \\(b) Tj [(x) -12.345 (y)] TJ ET", "/OC /oc0 BDC EMC"] {
            assert_eq!(run(same, false).0, same);
            assert_eq!(run(same, true).0, same);
        }
        assert!(slim(&b"BI /W 1 ID x EI"[..], false).is_err());
        assert!(slim(&b"Q"[..], false).is_err());
    }

    #[test]
    fn an_empty_sheet_is_told_from_a_drawn_one() {
        assert!(!run("q 18 18 m 99 18 l 99 99 l h W n Q", false).1.drawn);
        assert!(run("0 0 m 1 1 l S", false).1.drawn);
        assert!(run("BT (a) Tj ET", false).1.drawn);
    }

    #[test]
    fn the_box_around_the_ink_follows_the_spaces_and_skips_the_clip() {
        let ink = |s: &str| run(s, false).1.ink;
        assert_eq!(ink("0 0 m 900 0 l 900 900 l h W n"), None);
        assert_eq!(ink("0 0 m 900 900 l W n 10 20 m 30 5 l S"), Some([10.0, 5.0, 30.0, 20.0]));
        assert_eq!(ink("q 2 0 0 -2 10 100 cm BT (a) Tj ET Q"), Some([10.0, 98.0, 12.0, 100.0]));
        assert_eq!(ink("q 1 0 0 1 5 5 cm q 10 0 0 10 1 1 cm 0 0 1 2 re f Q Q 0 0 m 1 1 l n"), Some([6.0, 6.0, 16.0, 26.0]));
    }

    #[test]
    fn machine_codes_go_only_when_asked_and_the_texts_around_stay() {
        let letters = |s: &str| -> String {
            s.chars().enumerate().map(|(i, c)| format!("q 5.00000{} 0 0 -5 {i} 7 cm 1 0 0 rg BT 0 Tr /f0 1 Tf 1 0 0 -1 0 0 Tm ({c}) Tj ET Q ", i % 3)).collect()
        };
        let code = "1f2e3d4c-5b6a-4978-8a9b-0c1d2e3f4a5b";
        let page = format!("{}{}{}0 0 m 5 5 l S", letters("DR1-2"), letters(code), letters("B-9"));
        let (kept, none) = run(&page, false);
        assert_eq!((kept.matches("Tj").count(), none.codes), (5 + 36 + 3, 0));
        let (text, stats) = run(&page, true);
        assert_eq!((text.matches("Tj").count(), stats.codes), (5 + 3, 1));
        assert!(text.contains("(D) Tj") && text.contains("(9) Tj") && text.ends_with("0 0 m 5 5 l S"), "{text}");
        // a long name with hyphens elsewhere is not a code
        assert_eq!(run(&letters("CONVEYOR-LINE-NORTH-WEST-STATION-0042-A"), true).1.codes, 0);
    }
}
