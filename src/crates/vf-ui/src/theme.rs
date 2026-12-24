//! SwapCraft colours, fonts and widget look. The default is "Black" (the night look): a black page, dark cards with
//! rounded corners, pill buttons, Inter for text and IBM Plex Mono for the small technical print, the engine names
//! in violet. "Same as Windows", the older dark grey and the light look stay in the settings.

use std::sync::atomic::{AtomicBool, Ordering};

use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, Visuals};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    pub dark: bool,
    /// The night and paper looks, with their own card, drop panel and icon drawing. False for the older dark grey.
    pub fresh: bool,
    /// Text fields.
    pub field: Color32,
    /// Page surface.
    pub bg: Color32,
    /// Wells.
    pub sunken: Color32,
    pub ink: Color32,
    pub ink_strong: Color32,
    pub muted: Color32,
    pub faint: Color32,
    /// Hairlines.
    pub line: Color32,
    pub line_strong: Color32,
    /// Brand accent, for surfaces.
    pub accent: Color32,
    /// Brand accent, for text.
    pub accent_ink: Color32,
    /// Primary buttons.
    pub invert_bg: Color32,
    pub invert_fg: Color32,
    pub good: Color32,
    pub bad: Color32,
    /// Cards and panels on the page.
    pub card: Color32,
    /// Pills: chips, the selected tab, secondary buttons.
    pub chip: Color32,
    /// Engine names and links.
    pub engine_ink: Color32,
}

const fn hex(rgb: u32) -> Color32 {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

const fn ink_alpha(rgb: u32, alpha: u8) -> Color32 {
    let [_, r, g, b] = rgb.to_be_bytes();
    Color32::from_rgba_unmultiplied_const(r, g, b, alpha)
}

impl Tokens {
    /// The dark grey look of 0.1 to 0.4.
    pub const DARK: Self = Self {
        dark: true,
        fresh: false,
        bg: hex(0x121316),
        sunken: hex(0x060607),
        field: hex(0x121316),
        ink: hex(0xf2f1ee),
        ink_strong: hex(0xffffff),
        muted: ink_alpha(0xf2f1ee, 153),
        faint: ink_alpha(0xf2f1ee, 97),
        line: ink_alpha(0xf2f1ee, 38),
        line_strong: ink_alpha(0xf2f1ee, 102),
        accent: hex(0x6366f1),
        accent_ink: hex(0xa5b4fc),
        invert_bg: hex(0xffffff),
        invert_fg: hex(0x0b0b0c),
        good: hex(0x3fd6b8),
        bad: hex(0xff6259),
        card: hex(0x1a1b20),
        chip: hex(0x26272d),
        engine_ink: hex(0xa5b4fc),
    };

    /// The default: "night". Black page as since 0.5, cards one step up with a visible edge, and every text at
    /// 4.5:1 or better on the surface it sits on.
    pub const BLACK: Self = Self {
        dark: true,
        fresh: true,
        bg: hex(0x08080b),
        sunken: hex(0x0f0f14),
        field: hex(0x0f0f14),
        ink: hex(0xe9e7e2),
        ink_strong: hex(0xfbfaf6),
        muted: hex(0xa9a7b0),
        faint: hex(0x8b8993),
        line: hex(0x282833),
        line_strong: hex(0x4a4a58),
        accent: hex(0xa9a6ff),
        accent_ink: hex(0xc9b5f9),
        invert_bg: hex(0xfbfaf6),
        invert_fg: hex(0x0a0a0e),
        good: hex(0x4fd8bc),
        bad: hex(0xff7f76),
        card: hex(0x131317),
        chip: hex(0x1d1d24),
        engine_ink: hex(0xc9b5f9),
    };

    /// The light look: "paper". Ink on warm paper, the app plates engraved in each app's own ink.
    pub const LIGHT: Self = Self {
        dark: false,
        fresh: true,
        bg: hex(0xefede7),
        sunken: hex(0xe6e3da),
        field: hex(0xfcfbf8),
        ink: hex(0x1a1a2e),
        ink_strong: hex(0x0d0d1f),
        muted: hex(0x4f4e66),
        faint: hex(0x63627a),
        line: hex(0xd9d5ca),
        line_strong: hex(0xa9a596),
        accent: hex(0x4338ca),
        accent_ink: hex(0x4338ca),
        invert_bg: hex(0x1a1a2e),
        invert_fg: hex(0xfcfbf8),
        good: hex(0x0a6655),
        bad: hex(0xa8221b),
        card: hex(0xfcfbf8),
        chip: hex(0xe6e3da),
        engine_ink: hex(0x5b21b6),
    };

    pub fn get(ctx: &egui::Context) -> Self {
        match ctx.theme() {
            egui::Theme::Dark if BLACK_ON.load(Ordering::Relaxed) => Self::BLACK,
            egui::Theme::Dark => Self::DARK,
            egui::Theme::Light => Self::LIGHT,
        }
    }

    pub fn hairline(&self) -> Stroke {
        Stroke::new(1.0, self.line)
    }
}

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// The appearance the user picked in the hub's settings, shared by the hub and every app, like the language.
/// Saved in `%APPDATA%\voidflare\appearance.txt` (one word). 0.5 moved to this file on purpose: a choice saved
/// before in `theme.txt` is not read, so everyone starts on the new Black look and can switch back in the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Appearance {
    Black,
    System,
    Dark,
    Light,
}

/// Whether egui's dark slot holds the Black look (true) or the older dark grey.
static BLACK_ON: AtomicBool = AtomicBool::new(true);

impl Appearance {
    pub const ALL: [Self; 4] = [Self::Black, Self::System, Self::Dark, Self::Light];

    pub fn name(self) -> &'static str {
        match self {
            Self::Black => "Black",
            Self::System => "Same as Windows",
            Self::Dark => "Dark",
            Self::Light => "Light",
        }
    }

    fn word(self) -> &'static str {
        match self {
            Self::Black => "black",
            Self::System => "system",
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    pub fn preference(self) -> egui::ThemePreference {
        match self {
            Self::System => egui::ThemePreference::System,
            Self::Black | Self::Dark => egui::ThemePreference::Dark,
            Self::Light => egui::ThemePreference::Light,
        }
    }

    fn file() -> Option<std::path::PathBuf> {
        vf_core::platform::data_file("appearance.txt")
    }

    fn parse(text: &str) -> Self {
        match text.trim().to_ascii_lowercase().as_str() {
            "system" => Self::System,
            "dark" => Self::Dark,
            "light" => Self::Light,
            _ => Self::Black,
        }
    }

    /// The saved choice, `Black` when there is none.
    pub fn load() -> Self {
        Self::file().and_then(|p| std::fs::read_to_string(p).ok()).map(|t| Self::parse(&t)).unwrap_or(Self::Black)
    }

    /// Remembers the choice for the next start of the hub and of every app. A failed write is not an error: the
    /// choice still applies to the running window.
    pub fn save(self) {
        if let Some(path) = Self::file() {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(path, self.word());
        }
    }

    /// Shows this appearance in the running window. "Same as Windows" uses Black when Windows is dark.
    pub fn apply(self, ctx: &egui::Context) {
        let black = self != Self::Dark;
        BLACK_ON.store(black, Ordering::Relaxed);
        ctx.set_visuals_of(egui::Theme::Dark, visuals(if black { &Tokens::BLACK } else { &Tokens::DARK }));
        ctx.set_theme(self.preference());
        // the frame that applied it was drawn in the old colours: draw again now, not at the next mouse move
        // (on a test PC the hub stayed dark for 1 to 3 s after choosing Light)
        ctx.request_repaint();
    }
}

/// The semibold Inter, for names and titles.
pub const STRONG: &str = "inter-semibold";

pub fn strong(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(STRONG.into()))
}

/// Inter (two weights) and IBM Plex Mono, both under the SIL Open Font License 1.1, are built into the program:
/// nothing is fetched from anywhere. egui's own fonts stay behind them for symbols and emoji.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert("inter".into(), FontData::from_static(include_bytes!("../assets/fonts/Inter-Regular.ttf")).into());
    fonts.font_data.insert(STRONG.into(), FontData::from_static(include_bytes!("../assets/fonts/Inter-SemiBold.ttf")).into());
    fonts.font_data.insert("plex-mono".into(), FontData::from_static(include_bytes!("../assets/fonts/IBMPlexMono-Regular.ttf")).into());
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "inter".into());
    fonts.families.entry(FontFamily::Monospace).or_default().insert(0, "plex-mono".into());
    let mut bold = vec![STRONG.to_owned()];
    bold.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
    fonts.families.insert(FontFamily::Name(STRONG.into()), bold);
    ctx.set_fonts(fonts);
}

/// Installs the fonts and the looks and applies the saved choice (egui follows Windows when it is `System`).
pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    // roomier pills than egui's defaults
    ctx.all_styles_mut(|s| {
        s.spacing.button_padding = egui::vec2(12.0, 5.0);
        s.spacing.interact_size.y = 26.0;
    });
    ctx.set_visuals_of(egui::Theme::Light, visuals(&Tokens::LIGHT));
    Appearance::load().apply(ctx);
}

#[cfg(test)]
mod tests {
    use super::Appearance;

    #[test]
    fn appearance_words_round_trip_and_unknown_means_black() {
        for a in Appearance::ALL {
            assert_eq!(Appearance::parse(a.word()), a);
        }
        assert_eq!(Appearance::parse(" Dark\r\n"), Appearance::Dark);
        assert_eq!(Appearance::parse(""), Appearance::Black);
        assert_eq!(Appearance::parse("purple"), Appearance::Black);
    }
}

fn visuals(t: &Tokens) -> Visuals {
    let mut v = if t.dark { Visuals::dark() } else { Visuals::light() };
    v.panel_fill = t.bg;
    v.window_fill = t.card;
    v.extreme_bg_color = t.sunken;
    v.text_edit_bg_color = Some(t.field);
    v.faint_bg_color = t.card;
    v.window_stroke = Stroke::new(1.0, t.line_strong);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(10);
    v.override_text_color = Some(t.ink);
    v.hyperlink_color = t.engine_ink;
    // selected toggles (Grid | List) and selected text: a grey pill, not the indigo of the flame
    // the edge colour is too heavy as a fill on the new looks: their selected button gets a quieter one
    v.selection.bg_fill = match (t.fresh, t.dark) {
        (true, false) => hex(0xd5d1c4),
        (true, true) => hex(0x32323e),
        (false, _) => t.line_strong,
    };
    v.selection.stroke = Stroke::new(1.0, t.ink_strong);
    for (w, fill, stroke, fg) in [
        (&mut v.widgets.noninteractive, t.card, t.line, t.muted),
        (&mut v.widgets.inactive, t.chip, t.line, t.ink),
        (&mut v.widgets.hovered, t.chip, t.line_strong, t.ink_strong),
        (&mut v.widgets.active, t.chip, t.line_strong, t.ink_strong),
        (&mut v.widgets.open, t.chip, t.line_strong, t.ink_strong),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0, stroke);
        // pills: buttons, chips, combo boxes and the search field
        w.corner_radius = CornerRadius::same(16);
        w.fg_stroke = Stroke::new(1.0, fg);
        w.expansion = 0.0;
    }
    v
}
