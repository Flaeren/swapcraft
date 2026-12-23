//! What the night and paper looks draw beyond flat colours: the surface of a card, the light round an app's plate,
//! the drop panel with its orbits. The older dark grey keeps the flat drawing.

use eframe::egui::{self, Color32, CornerRadius, Painter, Pos2, Rect, Shadow, Stroke, StrokeKind, pos2, vec2};
use vf_ui::theme::Tokens;

/// `color` at `alpha` (0 to 1).
fn fade(color: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), (alpha.clamp(0.0, 1.0) * 255.0) as u8)
}

fn shadow(p: &Painter, rect: Rect, radius: u8, down: i8, blur: u8, color: Color32) {
    let shadow = Shadow { offset: [0, down], blur, spread: 0, color };
    p.add(shadow.as_shape(rect, CornerRadius::same(radius)));
}

/// A soft light: `color` in the middle, nothing at the rim.
fn glow(p: &Painter, centre: Pos2, rx: f32, ry: f32, color: Color32) {
    const STEPS: u32 = 48;
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(centre, color);
    for i in 0..STEPS {
        let a = i as f32 / STEPS as f32 * std::f32::consts::TAU;
        mesh.colored_vertex(centre + vec2(a.cos() * rx, a.sin() * ry), Color32::TRANSPARENT);
    }
    for i in 0..STEPS {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % STEPS);
    }
    p.add(mesh);
}

/// An app card. `accent` is the app's colour, `lift` goes from 0 to 1 while the pointer comes over it.
pub fn card(p: &Painter, t: &Tokens, rect: Rect, accent: Color32, lift: f32) {
    if !t.fresh {
        p.rect(rect, CornerRadius::same(12), t.card.lerp_to_gamma(accent, 0.07 * lift), Stroke::new(1.0, t.line.lerp_to_gamma(accent, 0.55 * lift)), StrokeKind::Inside);
        return;
    }
    let round = CornerRadius::same(16);
    if !t.dark {
        shadow(p, rect, 16, 1, 3, fade(t.ink, 0.06));
        if lift > 0.0 {
            shadow(p, rect, 16, 8, 22, fade(accent, 0.28 * lift));
        }
    }
    p.rect_filled(rect, round, t.card);
    if t.dark {
        // light from the plate, and a thin one along the top edge
        glow(&p.with_clip_rect(rect.shrink(1.0)), rect.min + vec2(42.0, 42.0), 200.0, 140.0, fade(accent, 0.05 + 0.11 * lift));
        p.hline(rect.left() + 14.0..=rect.right() - 14.0, rect.top() + 1.5, Stroke::new(1.0, Color32::from_white_alpha((12.0 + 10.0 * lift) as u8)));
    }
    let edge = if t.dark { accent.gamma_multiply(0.6) } else { accent };
    p.rect_stroke(rect, round, Stroke::new(1.0, t.line.lerp_to_gamma(edge, lift)), StrokeKind::Inside);
}

/// What lies under an app's plate on a card: on the night look, a halo in the app's colour.
pub fn plate(p: &Painter, t: &Tokens, tile: Rect, accent: Color32, lift: f32) {
    if t.dark && lift > 0.0 {
        shadow(p, tile.shrink(2.0), 12, 0, 22, fade(accent, 0.5 * lift));
    }
}

/// The panel where files are dropped. `lit` goes from 0 to 1 while a file (or the pointer, when empty) is over it.
pub fn drop_panel(p: &Painter, t: &Tokens, rect: Rect, lit: f32, has_files: bool) {
    if !t.fresh {
        p.rect(rect, CornerRadius::same(12), t.card.lerp_to_gamma(t.accent, 0.08 * lit), Stroke::new(1.0, t.line.lerp_to_gamma(t.accent, 0.8 * lit)), StrokeKind::Inside);
        return;
    }
    let round = CornerRadius::same(16);
    let fill = if t.dark { Color32::from_rgb(0x11, 0x11, 0x16) } else { t.card.lerp_to_gamma(t.accent, 0.05 * lit) };
    if !t.dark {
        shadow(p, rect, 16, 1, 3, fade(t.ink, 0.06));
    }
    p.rect_filled(rect, round, fill);
    let inside = p.with_clip_rect(rect.shrink(1.0));
    if t.dark {
        glow(&inside, pos2(rect.center().x, rect.bottom() + 16.0), rect.width() * 0.55, rect.height() * 0.95, fade(Color32::from_rgb(0x8b, 0x90, 0xf8), 0.14 + 0.18 * lit));
    }
    let strength = if has_files { 0.18 } else { 0.38 };
    let ink = if t.dark { Color32::from_rgb(0x6a, 0x66, 0xa8) } else { Color32::from_rgb(0x6f, 0x6a, 0xa8) };
    orbits(&inside, rect, fade(ink, strength + (0.9 - strength) * lit));
    p.rect_stroke(rect, round, Stroke::new(1.0, t.line.lerp_to_gamma(t.accent, lit)), StrokeKind::Inside);
}

/// Three orbits and a few bodies on them, drawn on a 992 x 200 sheet that covers `rect` from its middle.
fn orbits(p: &Painter, rect: Rect, color: Color32) {
    let scale = (rect.width() / 992.0).max(rect.height() / 200.0);
    let at = |x: f32, y: f32| rect.center() + vec2(x - 496.0, y - 100.0) * scale;
    let stroke = Stroke::new(1.0, color);
    let ellipse = |rx: f32, ry: f32, degrees: f32| -> Vec<Pos2> {
        let (sin, cos) = degrees.to_radians().sin_cos();
        (0..=160)
            .map(|i| {
                let a = i as f32 / 160.0 * std::f32::consts::TAU;
                let (x, y) = (rx * a.cos(), ry * a.sin());
                at(496.0 + x * cos - y * sin, 100.0 + x * sin + y * cos)
            })
            .collect()
    };
    p.add(egui::Shape::line(ellipse(300.0, 78.0, -6.0), stroke));
    p.extend(egui::Shape::dashed_line(&ellipse(392.0, 108.0, 5.0), stroke, 2.0, 6.0));
    p.add(egui::Shape::line(ellipse(482.0, 140.0, -3.0), stroke));
    for (x, y, r) in [(198.0, 131.0, 2.5), (790.0, 74.0, 3.5), (866.0, 152.0, 1.5), (120.0, 52.0, 1.5), (640.0, 24.0, 2.0)] {
        p.circle_filled(at(x, y), r * scale, color);
    }
}
