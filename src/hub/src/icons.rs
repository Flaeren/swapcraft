//! The voidflare flame and the app icons, loaded once as textures. Both are made by scripts in `tools/`
//! (`make_flame.py`, `engrave_icons.py`) and stored as raw RGBA, so the hub needs no image decoder.

use egui::{Color32, ColorImage, Context, CornerRadius, Painter, Rect, Stroke, StrokeKind, TextureHandle, TextureOptions, vec2};

/// Size in pixels of the flame textures made by `tools/make_flame.py`.
#[allow(dead_code)]
const FLAME_W: usize = 52;
#[allow(dead_code)]
const FLAME_H: usize = 84;

/// The voidflare mark (anti-aliased textures, one per appearance; the tkinter apps embed the same shape). Out of the
/// header since 0.5, until SwapCraft has a mark of its own.
#[allow(dead_code)]
pub struct Flame {
    dark: TextureHandle,
    light: TextureHandle,
}

#[allow(dead_code)]
impl Flame {
    pub fn new(ctx: &Context) -> Self {
        let load = |name: &str, bytes: &[u8]| {
            ctx.load_texture(name, ColorImage::from_rgba_unmultiplied([FLAME_W, FLAME_H], bytes), TextureOptions::LINEAR)
        };
        Self {
            dark: load("flame-dark", include_bytes!("../assets/flame_dark.rgba")),
            light: load("flame-light", include_bytes!("../assets/flame_light.rgba")),
        }
    }

    /// Draws the mark `height` points tall with its left edge at `left` and centred on `y`.
    pub fn paint(&self, p: &Painter, left: f32, y: f32, height: f32, dark: bool) -> f32 {
        let width = height * FLAME_W as f32 / FLAME_H as f32;
        let rect = Rect::from_min_size(egui::pos2(left, y - height / 2.0), vec2(width, height));
        let texture = if dark { &self.dark } else { &self.light };
        p.image(texture.id(), rect, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        width
    }
}

/// Brightness of one RGBA pixel, 0 to 255.
fn luma(px: &[u8]) -> f32 {
    0.299 * f32::from(px[0]) + 0.587 * f32::from(px[1]) + 0.114 * f32::from(px[2])
}

/// `ink` over `back`, `amount` from 0 to 1, keeping `alpha`.
fn mix(back: [u8; 3], ink: [u8; 3], amount: f32, alpha: u8) -> [u8; 4] {
    let c = |i: usize| (f32::from(back[i]) + (f32::from(ink[i]) - f32::from(back[i])) * amount).round() as u8;
    [c(0), c(1), c(2), alpha]
}

/// The butterfly without its black square: the white of the drawing becomes `ink`, the black becomes clear.
fn cut_out(rgba: &[u8], ink: [u8; 3]) -> Vec<u8> {
    rgba.chunks_exact(4)
        .flat_map(|px| {
            let a = ((luma(px) - 12.0) * 1.15).clamp(0.0, 255.0) * f32::from(px[3]) / 255.0;
            [ink[0], ink[1], ink[2], a as u8]
        })
        .collect()
}

/// A dark plate (light engraving on a dark tile) printed on paper: the engraving in the app's `ink` on a pale tint of
/// its `color`. The tile's own background is the median brightness of the opaque pixels.
fn on_paper(rgba: &[u8], color: [u8; 3], ink: [u8; 3]) -> Vec<u8> {
    let mut levels: Vec<u8> = rgba.chunks_exact(4).filter(|px| px[3] > 250).map(|px| luma(px) as u8).collect();
    levels.sort_unstable();
    let background = f32::from(levels.get(levels.len() / 2).copied().unwrap_or(0));
    let tint = mix([251, 251, 251], color, 0.17, 255);
    rgba.chunks_exact(4)
        .flat_map(|px| {
            let amount = ((luma(px) - background - 4.0) / 120.0).clamp(0.0, 1.0).powf(0.7);
            mix([tint[0], tint[1], tint[2]], ink, amount, px[3])
        })
        .collect()
}

/// The SwapCraft icon (the butterfly), made by `tools/make_swapcraft_icon.py`: the same picture as the exe's icon.
pub struct Mark {
    tile: TextureHandle,
    night: TextureHandle,
    paper: TextureHandle,
}

impl Mark {
    pub fn new(ctx: &Context) -> Self {
        let rgba: &[u8] = include_bytes!("../assets/app_icon.rgba");
        let load = |name: &str, bytes: &[u8]| ctx.load_texture(name, ColorImage::from_rgba_unmultiplied([256, 256], bytes), TextureOptions::LINEAR);
        Self {
            tile: load("swapcraft-mark", rgba),
            night: load("swapcraft-mark-night", &cut_out(rgba, [251, 250, 246])),
            paper: load("swapcraft-mark-paper", &cut_out(rgba, [26, 26, 46])),
        }
    }

    /// Draws the mark `size` points square with its left edge at `left`, centred on `y`: the butterfly alone on the
    /// night and paper looks (`fresh`), the icon with its black tile on the older grey. Returns its width.
    pub fn paint(&self, p: &Painter, left: f32, y: f32, size: f32, fresh: bool, dark: bool) -> f32 {
        let rect = Rect::from_min_size(egui::pos2(left, y - size / 2.0), vec2(size, size));
        let texture = match (fresh, dark) {
            (false, _) => &self.tile,
            (true, true) => &self.night,
            (true, false) => &self.paper,
        };
        p.image(texture.id(), rect, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        size
    }
}

/// The engraved app icons made by `tools/engrave_icons.py`, as 128 px textures, in `APPS` order.
pub struct AppIcons {
    textures: Vec<TextureHandle>,
    /// The same plates printed on paper, for the light look.
    paper: Vec<TextureHandle>,
}

macro_rules! icon_bytes {
    ($($id:literal),* $(,)?) => {
        [$(($id, include_bytes!(concat!("../assets/icons/", $id, ".rgba")) as &[u8])),*]
    };
}

const ICON_FILES: [(&str, &[u8]); 12] = icon_bytes!(
    "dwg-to-pdf", "word-to-pdf", "excel-to-pdf", "slides-to-pdf", "pdf-tools", "image-converter", "vector-converter",
    "audio-converter",
    "video-converter", "ebook-converter", "mail-converter", "scan-to-text",
);

impl AppIcons {
    /// `apps`: id, colour and ink of each app.
    pub fn new(ctx: &Context, apps: &[(&str, [u8; 3], [u8; 3])]) -> Self {
        let bytes_of = |id: &str| ICON_FILES.iter().find(|(name, _)| *name == id).map(|(_, b)| *b).unwrap_or(&[]);
        let paper = apps
            .iter()
            .map(|&(id, color, ink)| {
                let bytes = bytes_of(id);
                let image = if bytes.len() == 128 * 128 * 4 {
                    ColorImage::from_rgba_unmultiplied([128, 128], &on_paper(bytes, color, ink))
                } else {
                    ColorImage::filled([128, 128], Color32::TRANSPARENT)
                };
                ctx.load_texture(format!("icon-paper-{id}"), image, TextureOptions::LINEAR)
            })
            .collect();
        let textures = apps
            .iter()
            .map(|&(id, _, _)| {
                let bytes = bytes_of(id);
                let image = if bytes.len() == 128 * 128 * 4 {
                    ColorImage::from_rgba_unmultiplied([128, 128], bytes)
                } else {
                    ColorImage::filled([128, 128], Color32::TRANSPARENT)
                };
                ctx.load_texture(format!("icon-{id}"), image, TextureOptions::LINEAR)
            })
            .collect();
        Self { textures, paper }
    }

    /// Draws app `index` filling `tile`, with a hairline `edge` so the dark tile shows against the page;
    /// `tint` dims it (white leaves it as drawn).
    pub fn paint(&self, p: &Painter, index: usize, tile: Rect, tint: Color32, edge: Color32, light: bool) {
        if let Some(texture) = if light { &self.paper } else { &self.textures }.get(index) {
            p.image(texture.id(), tile, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), tint);
            // the artwork leaves a 4 % margin around its rounded tile, so the edge follows the tile, not the texture
            let radius = (tile.width() * 0.2).round() as u8;
            p.rect_stroke(tile.shrink(tile.width() * 0.04), CornerRadius::same(radius), Stroke::new(1.0, edge), StrokeKind::Inside);
        }
    }
}
