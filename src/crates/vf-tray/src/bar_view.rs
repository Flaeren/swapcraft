//! What the drop bar looks like: its sizes, the view of the state it draws and the bitmap. Nothing here touches
//! a window or the system, so every platform draws the same bar and a test can render it to a PNG.

use crate::texts::{t, tf};
use tiny_skia::{Color, FillRule, GradientStop, LinearGradient, Paint, Pixmap, Point, SpreadMode, Stroke, StrokeDash, Transform};

use crate::draw::{self as gfx, FAINT, INK, LINE, STRONG, VIOLET};
use crate::offer::{CHIP_BASE, Offer, Slot};

// logical (96 dpi) sizes, multiplied by the monitor's scale
/// The bar with buttons of the least width: longer names make the buttons, and the bar, wider (`View::slot_w`).
pub const BAR_W: f32 = SLOT_X + SLOT_W + 12.0;
pub const SLOT_X: f32 = 64.0;
pub const SLOT_W: f32 = 134.0;
/// A name on a button: its size, the room on either side of it, and the gap before the word on the right.
const LABEL_PX: f32 = 12.5;
const LABEL_PAD: f32 = 14.0;
const WORD_GAP: f32 = 8.0;
pub const SLOT_H: f32 = 34.0;
pub const SLOT_GAP: f32 = 8.0;
pub const TITLE_H: f32 = 26.0;
pub const TITLE_GAP: f32 = 14.0;
/// The least width of a format in the open list (`View::chip_w`).
pub const CHIP_W: f32 = 112.0;
pub const CHIP_H: f32 = 30.0;
pub const CHIP_GAP: f32 = 8.0;
/// Extra width when the "More" list is open, with formats of the least width: [ramp 40][2 columns of formats][gap] then
/// the slots.
pub const PANEL_W: f32 = 224.0;
pub const PANEL_X: f32 = 40.0;
/// The "Hide bar" button under the formats, and the gap before it.
pub const HIDE_H: f32 = 28.0;
pub const HIDE_GAP: f32 = 16.0;
/// The hot id of the "Hide bar" button (above every format and chip id).
pub const HIDE_HOT: i32 = 9000;
/// How long the pointer must rest on "Hide bar" (dragging) for the bar to go away.
pub const HIDE_DWELL_MS: u32 = 1500;
/// Where the bar thins out around the dragged files: the hole is clear up to `SMOKE_CLEAR` and fades to the full bar
/// at `SMOKE_FAR` (logical px); it only appears further than `SMOKE_MARGIN` from a button and is complete at
/// `SMOKE_MARGIN + SMOKE_RAMP`.
pub const SMOKE_CLEAR: f32 = 34.0;
pub const SMOKE_FAR: f32 = 120.0;
pub const SMOKE_MARGIN: f32 = 10.0;
pub const SMOKE_RAMP: f32 = 22.0;
/// What a format shows in place of its extension when its engine is not on this PC.
pub fn missing_word() -> String {
    t("tray.chip_missing")
}

// ---------- layout and drawing ----------

/// Everything the drawing and the hit test need, copied out of the state.
#[derive(Clone)]
pub struct View {
    pub scale: f32,
    pub h: i32,
    pub hot: i32,
    pub offer: Offer,
    pub expanded: bool,
    pub pick: bool,
    pub accepted: Option<usize>,
    /// The panel holds the "one PDF or several" choice instead of the "More" list.
    pub choice: bool,
    /// How far the pointer has rested on "Hide bar" (0..1), for its progress bar.
    pub hide_progress: f32,
    /// While files are dragged over a part of the bar with no button: where the pointer is in the bitmap, so the bar
    /// thins out around it like smoke and the desktop shows through.
    pub smoke: Option<(f32, f32)>,
}

/// The small word on the right of a format's button: the type of file it writes, unless the name says it already
/// ("JPG", "Text (TXT)": it would only take room from the name), or that its engine is missing.
fn word(slot: &Slot) -> String {
    if !slot.available {
        missing_word()
    } else if slot.ext.is_empty() || slot.label.to_lowercase().contains(&slot.ext.to_lowercase()) {
        String::new()
    } else {
        format!(".{}", slot.ext)
    }
}

/// The room a name needs on one line, in either weight (the button under the pointer is bolder), with `word` beside it.
fn needs(px: f32, label: &str, word: &str) -> f32 {
    let f = gfx::fonts();
    let name = gfx::text_width(&f.semi, px, 0.0, label).max(gfx::text_width(&f.inter, px, 0.0, label));
    let word = if word.is_empty() { 0.0 } else { WORD_GAP + gfx::text_width(&f.plex, 10.0, 0.0, word) };
    (name + word + 2.0 * LABEL_PAD + 1.0).ceil()
}

impl View {
    /// How wide the buttons are: every name fits whole, in every language.
    pub fn slot_w(&self) -> f32 {
        let hide = needs(12.0, &t("tray.hide_bar"), "");
        self.offer.slots.iter().enumerate().map(|(i, s)| needs(LABEL_PX, &s.label, &self.slot_word(i, s))).fold(SLOT_W.max(hide), f32::max)
    }
    /// The same for the formats of the open list.
    pub fn chip_w(&self) -> f32 {
        self.offer.more.iter().map(|s| needs(LABEL_PX, &s.label, &word(s))).fold(CHIP_W, f32::max)
    }
    fn slot_word(&self, i: usize, slot: &Slot) -> String {
        if self.offer.is_more_slot(i) && slot.available { "\u{203a}".to_owned() } else { word(slot) }
    }
    pub fn extra(&self) -> f32 {
        if self.expanded { PANEL_W + 2.0 * (self.chip_w() - CHIP_W) } else { 0.0 }
    }
    /// The width without the open list.
    pub fn bar_w(&self) -> f32 {
        BAR_W + self.slot_w() - SLOT_W
    }
    pub fn width_px(&self) -> i32 {
        ((self.bar_w() + self.extra()) * self.scale).round() as i32
    }
    /// Whether the "Hide bar" button is there (not while "started" shows: the bar leaves by itself).
    pub fn has_hide(&self) -> bool {
        self.accepted.is_none()
    }
    fn slots_height(&self) -> f32 {
        let n = self.offer.slots.len();
        n as f32 * SLOT_H + (n.max(1) - 1) as f32 * SLOT_GAP
    }
    pub fn first_slot_y(&self) -> f32 {
        let hide = if self.has_hide() { HIDE_GAP + HIDE_H } else { 0.0 };
        let total = TITLE_H + TITLE_GAP + self.slots_height() + hide;
        (self.h as f32 - total * self.scale) / 2.0 + (TITLE_H + TITLE_GAP) * self.scale
    }
    pub fn title_top(&self) -> f32 {
        self.first_slot_y() - (TITLE_H + TITLE_GAP) * self.scale
    }
    pub fn slot_box(&self, i: usize) -> (f32, f32, f32, f32) {
        ((self.extra() + SLOT_X) * self.scale, self.first_slot_y() + i as f32 * (SLOT_H + SLOT_GAP) * self.scale, self.slot_w() * self.scale, SLOT_H * self.scale)
    }
    /// The "Hide bar" button, under the last format.
    pub fn hide_box(&self) -> (f32, f32, f32, f32) {
        ((self.extra() + SLOT_X) * self.scale, self.first_slot_y() + (self.slots_height() + HIDE_GAP) * self.scale, self.slot_w() * self.scale, HIDE_H * self.scale)
    }
    /// Every box that answers the pointer, in the bitmap: the formats, the open list and "Hide bar".
    pub fn buttons(&self) -> Vec<(f32, f32, f32, f32)> {
        let mut out: Vec<_> = (0..self.offer.slots.len()).map(|i| self.slot_box(i)).collect();
        if self.expanded {
            out.extend((0..self.offer.more.len()).map(|k| self.chip_box(k)));
        }
        if self.has_hide() {
            out.push(self.hide_box());
        }
        out
    }
    pub fn chip_box(&self, k: usize) -> (f32, f32, f32, f32) {
        let (col, row, w) = ((k % 2) as f32, (k / 2) as f32, self.chip_w());
        ((PANEL_X + col * (w + CHIP_GAP)) * self.scale, self.first_slot_y() + row * (CHIP_H + CHIP_GAP) * self.scale, w * self.scale, CHIP_H * self.scale)
    }
    /// The hot id under a point in window coordinates: a main slot index, `CHIP_BASE + k`, or -1.
    pub fn hit(&self, lx: f32, ly: f32) -> i32 {
        let inside = |b: (f32, f32, f32, f32)| lx >= b.0 && lx < b.0 + b.2 && ly >= b.1 && ly < b.1 + b.3;
        // a format this PC cannot make (its engine is missing) is drawn dimmed and never answers
        for i in 0..self.offer.slots.len() {
            if self.offer.slots[i].available && inside(self.slot_box(i)) {
                return i as i32;
            }
        }
        if self.expanded {
            for k in 0..self.offer.more.len() {
                if self.offer.more[k].available && inside(self.chip_box(k)) {
                    return CHIP_BASE + k as i32;
                }
            }
        }
        if self.has_hide() && inside(self.hide_box()) {
            return HIDE_HOT;
        }
        -1
    }

    /// How much the bar thins out under the pointer: 0 on a button or just beside one, 1 well away from them.
    pub fn smoke_strength(&self, lx: f32, ly: f32) -> f32 {
        let s = self.scale;
        let d = self
            .buttons()
            .iter()
            .map(|&(x, y, w, h)| {
                let (dx, dy) = ((x - lx).max(lx - (x + w)).max(0.0), (y - ly).max(ly - (y + h)).max(0.0));
                (dx * dx + dy * dy).sqrt()
            })
            .fold(f32::MAX, f32::min);
        let t = ((d - SMOKE_MARGIN * s) / (SMOKE_RAMP * s)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

/// Thins the bar around the pointer (premultiplied pixels: every channel is scaled). Inside
/// `SMOKE_CLEAR` the bar is gone altogether, which is what lets a drop through to the window below.
fn thin_out(pm: &mut Pixmap, v: &View, at: (f32, f32)) {
    let k = v.smoke_strength(at.0, at.1);
    if k <= 0.0 {
        return;
    }
    let s = v.scale;
    // the edge of the hole is not a circle: it drifts with the pointer, so it looks like smoke and not like a stamp
    let phase = (at.0 + at.1) * 0.012;
    let wobble = |a: f32| 1.0 + 0.10 * (3.0 * a + phase).sin() + 0.06 * (5.0 * a - 1.7 * phase).sin();
    let (clear, far) = (SMOKE_CLEAR * s, SMOKE_FAR * s);
    let reach = (far * 1.2).ceil() as i32;
    let (w, h) = (pm.width() as i32, pm.height() as i32);
    let (x0, x1) = ((at.0 as i32 - reach).max(0), (at.0 as i32 + reach).min(w - 1));
    let (y0, y1) = ((at.1 as i32 - reach).max(0), (at.1 as i32 + reach).min(h - 1));
    let data = pm.data_mut();
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let (dx, dy) = (fx - at.0, fy - at.1);
            let r = (dx * dx + dy * dy).sqrt() / wobble(dy.atan2(dx));
            if r >= far {
                continue;
            }
            let t = ((r - clear) / (far - clear)).clamp(0.0, 1.0);
            let keep = t * t * (3.0 - 2.0 * t);
            let f = 1.0 - k * (1.0 - keep);
            let i = ((y * w + x) * 4) as usize;
            for c in &mut data[i..i + 4] {
                *c = (*c as f32 * f).round() as u8;
            }
        }
    }
}

pub fn render(v: &View) -> Pixmap {
    let f = gfx::fonts();
    let (w, h, s) = (v.width_px() as u32, v.h, v.scale);
    let mut pm = Pixmap::new(w, h as u32).expect("bar bitmap");
    // the page fades in from the left, like the mockup: transparent -> #121212
    let bg = |a: u8| Color::from_rgba8(18, 18, 18, a);
    let grad = LinearGradient::new(
        Point::from_xy(0.0, 0.0),
        Point::from_xy(w as f32, 0.0),
        vec![GradientStop::new(0.0, bg(0)), GradientStop::new((0.28 * v.bar_w() * s / w as f32).min(1.0), bg(245)), GradientStop::new(1.0, bg(245))],
        SpreadMode::Pad,
        Transform::identity(),
    );
    if let Some(shader) = grad {
        let mut p = Paint::default();
        p.shader = shader;
        if let Some(r) = tiny_skia::Rect::from_xywh(0.0, 0.0, w as f32, h as f32) {
            pm.fill_rect(r, &p, Transform::identity(), None);
        }
    }
    let tt = v.title_top();
    let tx = (v.extra() + SLOT_X) * s + 2.0 * s;
    let (l1, l2) = if let Some(n) = v.accepted {
        (t("tray.started"), if n == 1 { t("tray.files_one") } else { tf("tray.files_many", &[("n", &n.to_string())]) })
    } else if v.offer.is_empty() {
        (t("tray.none_1"), t("tray.none_2"))
    } else if !v.offer.slots.iter().any(|s| s.available) {
        // every format needs an engine this PC does not have
        (t("tray.engine_1"), t("tray.engine_2"))
    } else if v.pick {
        (t("tray.pick_1"), t("tray.pick_2"))
    } else {
        (t("tray.drop_1"), t("tray.drop_2"))
    };
    gfx::draw_text(&mut pm, &f.plex, 10.0 * s, 0.9 * s, tx, tt + 5.0 * s, VIOLET, &l1);
    gfx::draw_text(&mut pm, &f.plex, 10.0 * s, 0.9 * s, tx, tt + 18.0 * s, VIOLET, &l2);

    // the bar thins out under the pointer before the buttons are drawn, so they stay whole
    if let Some(at) = v.smoke {
        thin_out(&mut pm, v, at);
    }
    let draw_pill = |pm: &mut Pixmap, b: (f32, f32, f32, f32), hot: bool, dashed: bool, enabled: bool, label: &str, ext: &str| {
        let (x, y, sw, sh) = b;
        let path = gfx::pill(x, y, sw, sh);
        let fill = if hot {
            [203, 176, 247, 40]
        } else if enabled {
            [30, 30, 29, 215]
        } else {
            [22, 22, 21, 150]
        };
        pm.fill_path(&path, &gfx::paint(fill), FillRule::Winding, Transform::identity(), None);
        let mut stroke = Stroke { width: if hot { 1.4 * s } else { s }, ..Default::default() };
        if !hot && (dashed || !enabled) {
            stroke.dash = StrokeDash::new(vec![3.5 * s, 3.0 * s], 0.0);
        }
        let line = if enabled { LINE } else { gfx::with_alpha(LINE, 110) };
        pm.stroke_path(&path, &gfx::paint(if hot { VIOLET } else { line }), &stroke, Transform::identity(), None);
        let cy = y + sh / 2.0;
        let (font, color) = if hot {
            (&f.semi, STRONG)
        } else if enabled {
            (&f.inter, INK)
        } else {
            (&f.inter, gfx::with_alpha(FAINT, 150))
        };
        gfx::draw_text(pm, font, LABEL_PX * s, 0.0, x + LABEL_PAD * s, cy, color, label);
        // the name comes first: "started" (the bar says it on top as well) only shows where there is room for it
        let left = sw - (2.0 * LABEL_PAD + WORD_GAP) * s - gfx::text_width(font, LABEL_PX * s, 0.0, label);
        if gfx::text_width(&f.plex, 10.0 * s, 0.0, ext) <= left {
            gfx::draw_text_right(pm, &f.plex, 10.0 * s, x + sw - LABEL_PAD * s, cy, FAINT, ext);
        }
    };

    for (i, slot) in v.offer.slots.iter().enumerate() {
        let chosen = v.accepted.is_some() && v.hot == i as i32;
        let ext = if chosen && slot.available { t("tray.chip_started") } else { v.slot_word(i, slot) };
        draw_pill(&mut pm, v.slot_box(i), v.hot == i as i32, true, slot.available, &slot.label, &ext);
    }
    if v.has_hide() {
        let (x, y, bw, bh) = v.hide_box();
        let hot = v.hot == HIDE_HOT;
        let path = gfx::pill(x, y, bw, bh);
        pm.fill_path(&path, &gfx::paint(if hot { [203, 176, 247, 40] } else { [30, 30, 29, 215] }), FillRule::Winding, Transform::identity(), None);
        if v.hide_progress > 0.0 {
            // the progress: a pill that grows from the left while the pointer rests on the button
            let grown = (bw * v.hide_progress.clamp(0.0, 1.0)).max(bh);
            pm.fill_path(&gfx::pill(x, y, grown.min(bw), bh), &gfx::paint([203, 176, 247, 90]), FillRule::Winding, Transform::identity(), None);
        }
        let stroke = Stroke { width: if hot { 1.4 * s } else { s }, ..Default::default() };
        pm.stroke_path(&path, &gfx::paint(if hot { VIOLET } else { LINE }), &stroke, Transform::identity(), None);
        let label = t("tray.hide_bar");
        let tw = gfx::text_width(if hot { &f.semi } else { &f.inter }, 12.0 * s, 0.0, &label);
        gfx::draw_text(&mut pm, if hot { &f.semi } else { &f.inter }, 12.0 * s, 0.0, x + (bw - tw) / 2.0, y + bh / 2.0, if hot { STRONG } else { INK }, &label);
    }
    if v.expanded {
        gfx::draw_text(&mut pm, &f.plex, 10.0 * s, 0.9 * s, PANEL_X * s + 2.0 * s, tt + 5.0 * s, VIOLET, &t(if v.choice { "tray.how_merge" } else { "tray.all_formats" }));
        for (k, slot) in v.offer.more.iter().enumerate() {
            let chosen = v.accepted.is_some() && v.hot == CHIP_BASE + k as i32;
            let ext = if chosen && slot.available { t("tray.chip_started") } else { word(slot) };
            draw_pill(&mut pm, v.chip_box(k), v.hot == CHIP_BASE + k as i32, false, slot.available, &slot.label, &ext);
        }
    }
    pm
}

/// The bar with the "one PDF or several" choice open, to look at it (`--render-choice`): two spreadsheets, the pointer
/// on the first chip.
pub fn choice_demo() -> View {
    let mut o = crate::offer::offer(&["xlsx".to_owned()]);
    let choice = o.pdf_choice(0, 2).unwrap_or_default();
    o.more = choice;
    View { scale: 1.0, h: 720, hot: CHIP_BASE, offer: o, expanded: true, pick: false, accepted: None, choice: true, hide_progress: 0.0, smoke: None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::offer::offer;

    fn view(scale: f32) -> View {
        View { scale, h: 720, hot: -1, offer: offer(&["png".to_owned()]), expanded: false, pick: false, accepted: None, choice: false, hide_progress: 0.0, smoke: None }
    }

    fn alpha_at(pm: &Pixmap, x: u32, y: u32) -> u8 {
        pm.data()[((y * pm.width() + x) * 4 + 3) as usize]
    }

    /// Every name a button can carry, in the five languages, with and without its engine: it fits its button whole, and
    /// no name is so long that the bar takes over the screen.
    #[test]
    fn no_name_is_cut_in_any_language() {
        use vf_core::{i18n, routes};
        crate::texts::italian_for_tests();
        let f = gfx::fonts();
        let room = |b: f32, label: &str, word: &str| {
            let word = if word.is_empty() { 0.0 } else { WORD_GAP + gfx::text_width(&f.plex, 10.0, 0.0, word) };
            b - 2.0 * LABEL_PAD - word - gfx::text_width(&f.semi, LABEL_PX, 0.0, label).max(gfx::text_width(&f.inter, LABEL_PX, 0.0, label))
        };
        for lang in i18n::Lang::ALL {
            for route in routes::ROUTES {
                let label = i18n::t_in(lang, &routes::label_key(route.label)).unwrap_or_else(|| route.label.to_owned());
                for available in [true, false] {
                    let slot = Slot { id: "x".into(), label: label.clone(), ext: routes::output_ext(route).unwrap_or("").to_owned(), available };
                    let v = View { offer: Offer { slots: vec![slot.clone()], more: vec![slot.clone()] }, expanded: true, ..view(1.0) };
                    assert!(room(v.chip_box(0).2, &label, &word(&slot)) >= 0.0, "{lang:?}: {label} does not fit the list");
                    let v = View { offer: Offer { slots: vec![slot.clone()], more: Vec::new() }, ..view(1.0) };
                    let (x, _, w, _) = v.slot_box(0);
                    assert!(room(w, &label, &word(&slot)) >= 0.0, "{lang:?}: {label} does not fit the bar");
                    assert!(x + w <= v.width_px() as f32, "the button is inside the bar");
                    assert!(w <= 260.0, "{lang:?}: {label} makes a button {w} wide: shorten it");
                }
            }
            for key in ["tray.more", "tray.one_pdf", "tray.separate_pdfs", "tray.hide_bar"] {
                assert!(i18n::t_in(lang, key).is_some(), "{lang:?} {key}");
            }
        }
    }

    /// The bar shows the names in the person's language, not the English of the route table: it loads the catalog that
    /// has them.
    #[test]
    fn the_names_with_words_in_them_are_translated_here_too() {
        use vf_core::i18n::{Lang, t_in};
        crate::texts::italian_for_tests();
        for label in ["PDF · sheets, merged", "PDF · whole drawing", "PNG pictures", "JPG pictures", "WAV (sound)", "MP3 (sound)", "OGG (sound)", "Calendar (ICS)", "Contacts (VCF)"] {
            let it = t_in(Lang::It, &vf_core::routes::label_key(label));
            assert!(it.as_deref().is_some_and(|s| s != label), "{label}: {it:?}");
        }
    }

    #[test]
    fn hide_bar_sits_under_the_formats_inside_the_bar_and_answers_the_pointer() {
        for scale in [1.0, 1.5] {
            let v = view(scale);
            let (x, y, w, h) = v.hide_box();
            let last = v.slot_box(v.offer.slots.len() - 1);
            assert!(y >= last.1 + last.3, "below the last format");
            assert!(y + h < v.h as f32 && x + w <= v.width_px() as f32);
            assert_eq!(v.hit(x + w / 2.0, y + h / 2.0), HIDE_HOT);
            let v = View { accepted: Some(1), ..v };
            assert_eq!(v.hit(x + w / 2.0, y + h / 2.0), -1, "while \"started\" shows, the bar leaves by itself");
        }
    }

    #[test]
    fn the_bar_is_clear_around_the_pointer_far_from_the_buttons_and_whole_beside_them() {
        let v = View { smoke: Some((100.0, 40.0)), ..view(1.0) };
        let pm = render(&v);
        let plain = render(&view(1.0));
        assert_eq!(alpha_at(&pm, 100, 40), 0, "nothing left under the pointer: a drop goes through");
        assert!(alpha_at(&plain, 100, 40) > 200, "and the bar is there when the pointer is not");
        let (a, b) = (alpha_at(&pm, 100, 40 + 100), alpha_at(&plain, 100, 140));
        assert!(a < b && a > 0, "it thickens again with the distance: {a} {b}");
        assert_eq!(alpha_at(&pm, 100, 300), alpha_at(&plain, 100, 300), "far away nothing changes");
        // the pointer beside a button: the bar stays as it is, buttons and all
        let (x, y, w, h) = v.slot_box(0);
        let near = View { smoke: Some((x + w / 2.0, y + h + 4.0)), ..view(1.0) };
        assert_eq!(render(&near).data(), plain.data(), "right under a button the bar is not thinned");
        // on a button itself too
        let on = View { smoke: Some((x + w / 2.0, y + h / 2.0)), ..view(1.0) };
        assert_eq!(render(&on).data(), plain.data());
    }

    #[test]
    fn the_buttons_stay_whole_while_the_bar_thins_out_next_to_them() {
        let (x, y, w, h) = view(1.0).hide_box();
        let v = View { smoke: Some((x + w / 2.0, y + h + 60.0)), ..view(1.0) };
        let (thin, plain) = (render(&v), render(&view(1.0)));
        let cx = (x + w / 2.0) as u32;
        let (on_thin, on_plain) = (alpha_at(&thin, cx, (y + h / 2.0) as u32), alpha_at(&plain, cx, (y + h / 2.0) as u32));
        assert!(on_thin >= 200 && on_plain >= 200, "the button is drawn over the thin bar, not thinned with it: {on_thin} {on_plain}");
        assert_eq!(alpha_at(&thin, cx, (y + h + 60.0) as u32), 0);
    }

    #[test]
    fn the_progress_shows_on_the_hide_button_as_it_fills() {
        let (empty, half, full) = (render(&view(1.0)), render(&View { hide_progress: 0.5, ..view(1.0) }), render(&View { hide_progress: 1.0, ..view(1.0) }));
        assert_ne!(empty.data(), half.data());
        assert_ne!(half.data(), full.data());
    }
}
