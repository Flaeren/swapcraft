//! The "what's new" window: every published version by month on the left, their changes one after the other on a
//! timeline on the right. It opens by itself once after an update, and from the version number in the footer.
//!
//! The text is `CHANGELOG.md`, put in the program when it is built: nothing is read from the internet. The entries stay
//! in English like the file; only the labels around them are translated.

use std::path::Path;

use eframe::egui::{self, Align, Align2, Color32, CornerRadius, FontId, Id, Modal, Rect, RichText, Sense, Stroke, pos2, vec2};
use vf_core::i18n;
use vf_core::update::is_newer;
use vf_ui::theme::{Tokens, strong};

const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");
/// The last version whose changes were shown, in the hub's data folder.
const SEEN: &str = "whatsnew.txt";

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// Added and Changed.
    Update,
    Fix,
    Removed,
    Security,
    /// Known limits.
    Limit,
}

impl Kind {
    fn of(heading: &str) -> Kind {
        match heading {
            "Fixed" => Kind::Fix,
            "Removed" | "Deprecated" => Kind::Removed,
            "Security" => Kind::Security,
            "Known limits" => Kind::Limit,
            _ => Kind::Update,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Kind::Update => "hub.news_update",
            Kind::Fix => "hub.news_fix",
            Kind::Removed => "hub.news_removed",
            Kind::Security => "hub.news_security",
            Kind::Limit => "hub.news_limit",
        }
    }

    fn color(self, t: &Tokens) -> Color32 {
        let (dark, light) = match self {
            Kind::Update => ((0xa7, 0x8b, 0xfa), (0x6d, 0x28, 0xd9)),
            Kind::Fix => ((0xfa, 0xcc, 0x15), (0x8a, 0x5a, 0x00)),
            Kind::Removed => ((0xfb, 0x92, 0x3c), (0xb4, 0x46, 0x0b)),
            Kind::Security => ((0x34, 0xd3, 0x99), (0x04, 0x78, 0x57)),
            Kind::Limit => return t.muted,
        };
        let (r, g, b) = if t.dark { dark } else { light };
        Color32::from_rgb(r, g, b)
    }
}

#[derive(Debug, PartialEq)]
struct Entry {
    kind: Kind,
    /// The bold words an entry starts with; empty when it has none.
    title: String,
    text: String,
}

#[derive(Debug)]
struct Version {
    number: String,
    /// Year, month, day.
    date: (u16, u8, u8),
    intro: String,
    entries: Vec<Entry>,
}

fn parse_date(s: &str) -> Option<(u16, u8, u8)> {
    let mut p = s.trim().split('-');
    let date = (p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?);
    (p.next().is_none() && (1..=12).contains(&date.1) && (1..=31).contains(&date.2)).then_some(date)
}

/// Markdown as plain words: no stars, no backticks, a link is its text.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut code = false;
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match c {
            '`' => code = !code,
            '*' if !code => {}
            '[' if !code => match rest.split_once("](").and_then(|(text, after)| after.split_once(')').map(|(_, after)| (text, after))) {
                Some((text, after)) if !text.contains(']') => {
                    out.push_str(&plain(text));
                    rest = after;
                }
                _ => out.push(c),
            },
            _ => out.push(c),
        }
    }
    out.trim().to_owned()
}

fn entry(kind: Kind, raw: &str) -> Entry {
    let Some((bold, rest)) = raw.strip_prefix("**").and_then(|r| r.split_once("**")) else {
        return Entry { kind, title: String::new(), text: plain(raw) };
    };
    let (mut title, mut text) = (plain(bold), plain(rest));
    if !title.ends_with(['.', ':', '!', '?']) && !text.starts_with(':') && !text.is_empty() {
        // the sentence goes on after the bold words ("**Mail Converter**, a new app. ..."): the title is all of it,
        // or, when that is too long for a title, there is none
        let whole = plain(&format!("{bold}{rest}"));
        (title, text) = match whole.split_once(". ") {
            Some((first, more)) if first.chars().count() <= 90 => (first.to_owned(), more.to_owned()),
            _ => (String::new(), whole),
        };
    }
    Entry { kind, title: title.trim_end_matches(['.', ':']).to_owned(), text: text.trim_start_matches([':', ' ']).to_owned() }
}

/// The published versions, newest first as in the file. A section without a date (`[Unreleased]`) is not one.
fn parse(changelog: &str) -> Vec<Version> {
    let mut versions: Vec<Version> = Vec::new();
    let mut raw: Vec<(Kind, String)> = Vec::new();
    let mut kind = None;
    let mut skipping = true;
    let close = |versions: &mut Vec<Version>, raw: &mut Vec<(Kind, String)>| {
        if let Some(v) = versions.last_mut() {
            v.entries.extend(raw.drain(..).map(|(k, r)| entry(k, &r)));
            v.intro = plain(&v.intro);
        }
    };
    for line in changelog.lines() {
        if let Some(head) = line.strip_prefix("## ") {
            close(&mut versions, &mut raw);
            kind = None;
            let found = head.strip_prefix('[').and_then(|h| h.split_once(']')).and_then(|(n, d)| Some((n, parse_date(d.trim().strip_prefix('-')?)?)));
            skipping = found.is_none();
            if let Some((number, date)) = found {
                versions.push(Version { number: number.to_owned(), date, intro: String::new(), entries: Vec::new() });
            }
        } else if skipping {
        } else if let Some(h) = line.strip_prefix("### ") {
            kind = Some(Kind::of(h.trim()));
        } else if let Some(item) = line.strip_prefix("- ") {
            raw.push((kind.unwrap_or(Kind::Update), item.to_owned()));
        } else if !line.trim().is_empty() {
            // the rest of an entry written on several lines, or the words under a version's heading
            let nested = line.trim().strip_prefix("- ").map(|l| format!("\n• {l}"));
            let more = nested.unwrap_or_else(|| format!(" {}", line.trim()));
            match (kind, raw.last_mut()) {
                (Some(_), Some((_, text))) => text.push_str(&more),
                _ => versions.last_mut().expect("a version was read").intro.push_str(&more),
            }
        }
    }
    close(&mut versions, &mut raw);
    versions
}

/// The versions by month: (year, month) and the indices, in the order they come.
fn by_month(versions: &[Version]) -> Vec<((u16, u8), Vec<usize>)> {
    let mut months: Vec<((u16, u8), Vec<usize>)> = Vec::new();
    for (i, v) in versions.iter().enumerate() {
        let month = (v.date.0, v.date.1);
        match months.last_mut() {
            Some((m, list)) if *m == month => list.push(i),
            _ => months.push((month, vec![i])),
        }
    }
    months
}

/// Whether the window opens by itself: the program is newer than the last version shown. Without a note of that
/// version, an earlier hub was here if its welcome was answered (`used_before`); a first install has nothing new to tell.
fn opens_alone(seen: Option<&str>, current: &str, used_before: bool) -> bool {
    match seen.map(str::trim) {
        Some(seen) if !seen.is_empty() => is_newer(current, seen),
        _ => used_before,
    }
}

fn mark_seen(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join(SEEN), concat!(env!("CARGO_PKG_VERSION"), "\n"));
}

pub struct News {
    versions: Vec<Version>,
    months: Vec<((u16, u8), Vec<usize>)>,
    open: bool,
    /// The version at the top of the notes, highlighted in the list.
    chosen: usize,
    /// Frames left in which the notes go to `chosen`: the window's first frame only measures it.
    jump: u8,
    /// The version the list last brought into view. It moves by itself only when another one is chosen: any other time
    /// it stays where it was scrolled.
    listed: Option<usize>,
}

impl News {
    /// Opens by itself on the first start after an update.
    pub fn new() -> Self {
        let versions = parse(CHANGELOG);
        let months = by_month(&versions);
        let mut news = Self { versions, months, open: false, chosen: 0, jump: 0, listed: None };
        // test hook, like VOIDFLARE_HUB_TAB=settings
        let asked = vf_core::platform::env_var("HUB_TAB").is_some_and(|v| v == "news");
        let due = super::settings::data_dir().is_some_and(|dir| {
            let seen = std::fs::read_to_string(dir.join(SEEN)).ok();
            let due = opens_alone(seen.as_deref(), env!("CARGO_PKG_VERSION"), super::settings::welcome_done_in(&dir));
            if seen.is_none() && !due {
                mark_seen(&dir);
            }
            due
        });
        if asked || (due && news.current().is_some()) {
            news.show();
        }
        news
    }

    fn current(&self) -> Option<usize> {
        self.versions.iter().position(|v| v.number == env!("CARGO_PKG_VERSION"))
    }

    fn go_to(&mut self, version: usize) {
        self.chosen = version;
        self.jump = 3;
    }

    /// Opens on the version that is running.
    pub fn show(&mut self) {
        self.go_to(self.current().unwrap_or(0));
        self.listed = None;
        self.open = true;
    }

    pub fn ui(&mut self, ctx: &egui::Context, t: &Tokens) {
        if !self.open || self.versions.is_empty() {
            return;
        }
        let window = ctx.content_rect().size();
        let size = vec2((window.x - 60.0).clamp(420.0, 800.0), (window.y - 60.0).clamp(260.0, 650.0));
        let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(egui::Margin::ZERO);
        let resp = Modal::new(Id::unique("whatsnew")).frame(frame).show(ctx, |ui| {
            let (area, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().text(area.min + vec2(24.0, 40.0), Align2::LEFT_CENTER, i18n::t("hub.news_title"), strong(22.0), t.ink_strong);
            let top = area.top() + 74.0;
            let split = area.left() + if size.x < 600.0 { 140.0 } else { 210.0 };
            let left = Rect::from_min_max(pos2(area.left() + 24.0, top), pos2(split, area.bottom() - 16.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| self.list(ui, t));
            let right = Rect::from_min_max(pos2(split + 22.0, top), pos2(area.right() - 10.0, area.bottom() - 16.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| self.notes(ui, t));
            close_button(ui, t, pos2(area.right() - 40.0, area.top() + 40.0))
        });
        if resp.inner || resp.should_close() {
            self.open = false;
            if let Some(dir) = super::settings::data_dir() {
                mark_seen(&dir);
            }
        }
    }

    fn list(&mut self, ui: &mut egui::Ui, t: &Tokens) {
        let mut clicked = None;
        // the list follows the notes, once they have arrived
        let follow = self.jump == 0 && self.listed != Some(self.chosen);
        egui::ScrollArea::vertical().id_salt("news-list").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (n, ((year, month), list)) in self.months.iter().enumerate() {
                if n > 0 {
                    ui.add_space(12.0);
                }
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    ui.label(RichText::new(format!("{} {year}", month_name(*month))).size(12.0).color(t.faint));
                });
                ui.add_space(2.0);
                for &i in list {
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
                    let chosen = i == self.chosen;
                    if chosen || resp.hovered() {
                        ui.painter().rect_filled(rect, CornerRadius::same(6), if chosen { t.chip } else { t.chip.gamma_multiply(0.5) });
                    }
                    let color = if chosen { t.ink_strong } else { t.ink };
                    ui.painter().text(pos2(rect.left() + 12.0, rect.center().y), Align2::LEFT_CENTER, &self.versions[i].number, FontId::proportional(14.0), color);
                    if chosen && follow && !ui.clip_rect().contains_rect(rect) {
                        ui.scroll_to_rect(rect, None);
                    }
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        clicked = Some(i);
                    }
                }
            }
        });
        if follow {
            self.listed = Some(self.chosen);
        }
        if let Some(i) = clicked {
            self.go_to(i);
        }
    }

    /// Every version, one after the other. The one at the top is the chosen one, whether clicked or scrolled to.
    fn notes(&mut self, ui: &mut egui::Ui, t: &Tokens) {
        let view = ui.max_rect();
        let mut at_top = 0;
        egui::ScrollArea::vertical().id_salt("news-notes").auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 18.0);
            let mut last_top = 0.0;
            for (i, v) in self.versions.iter().enumerate() {
                let top = ui.cursor().top();
                last_top = top;
                if top <= view.top() + 24.0 {
                    at_top = i;
                }
                if self.jump > 0 && i == self.chosen {
                    let target = Rect::from_min_size(pos2(view.left(), top), vec2(1.0, 1.0));
                    ui.scroll_to_rect_animation(target, Some(Align::TOP), egui::style::ScrollAnimation::none());
                }
                version(ui, t, v);
                if i + 1 < self.versions.len() {
                    ui.add_space(8.0);
                    let y = ui.cursor().top();
                    ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, t.line));
                    ui.add_space(22.0);
                }
            }
            // room under the oldest version, so that it can reach the top too
            let used = ui.cursor().top() - last_top;
            ui.add_space((view.height() - used).max(0.0));
        });
        if self.jump > 0 {
            self.jump -= 1;
            ui.ctx().request_repaint();
        } else {
            self.chosen = at_top;
        }
    }
}

/// One version: its number and date, then the changes with a dot each. The label of a kind is said once, at the first
/// change of that kind in a row.
fn version(ui: &mut egui::Ui, t: &Tokens, v: &Version) {
    let (year, month, day) = v.date;
    ui.horizontal(|ui| {
        ui.label(RichText::new(i18n::tf("hub.news_version", &[("v", &v.number)])).font(strong(16.0)).color(t.ink_strong));
        ui.add_space(8.0);
        ui.label(RichText::new(i18n::tf("hub.news_date", &[("d", &day.to_string()), ("m", &month_name(month)), ("y", &year.to_string())])).size(15.0).color(t.faint));
    });
    ui.add_space(12.0);
    if !v.intro.is_empty() {
        ui.label(RichText::new(&v.intro).size(14.0).color(t.muted));
        ui.add_space(12.0);
    }
    // in a narrow window the label goes over its change, not beside it
    let beside = ui.available_width() > 400.0;
    let rail = ui.cursor().left() + if beside { 140.0 } else { 6.0 };
    let mut dots: Vec<(f32, f32, Color32)> = Vec::new();
    let mut before = None;
    for e in &v.entries {
        let color = e.kind.color(t);
        let named = before != Some(e.kind);
        before = Some(e.kind);
        let top = ui.cursor().top();
        if named && beside {
            pill(ui, i18n::t(e.kind.key()), color, pos2(rail - 14.0, top), Align::Max);
        }
        ui.horizontal_top(|ui| {
            ui.add_space(rail - ui.cursor().left() + 20.0);
            ui.vertical(|ui| {
                let mut line = top + 10.0;
                if named && !beside {
                    let size = pill(ui, i18n::t(e.kind.key()), color, pos2(rail + 20.0, top), Align::Min);
                    ui.add_space(size.y + 4.0);
                    line = top + size.y / 2.0;
                }
                if !e.title.is_empty() {
                    ui.label(RichText::new(&e.title).font(strong(14.5)).color(t.ink_strong));
                }
                if !e.text.is_empty() {
                    ui.label(RichText::new(&e.text).size(13.5).color(t.ink));
                }
                dots.push((line, ui.min_rect().bottom(), color));
            });
        });
        ui.add_space(16.0);
    }
    for (n, (y, bottom, color)) in dots.iter().enumerate() {
        let end = dots.get(n + 1).map_or(*bottom, |next| next.0 - 10.0);
        if end > y + 10.0 {
            ui.painter().vline(rail, y + 10.0..=end, Stroke::new(1.0, t.line_strong));
        }
        ui.painter().circle_filled(pos2(rail, *y), 3.5, *color);
    }
}

/// A label on a tinted pill, its top corner at `at` (the right one with `Align::Max`). Long words wrap inside it.
fn pill(ui: &egui::Ui, text: String, color: Color32, at: egui::Pos2, side: Align) -> egui::Vec2 {
    let galley = ui.painter().layout(text, FontId::proportional(12.0), color, 110.0);
    let size = galley.size() + vec2(16.0, 6.0);
    let min = if side == Align::Max { pos2(at.x - size.x, at.y) } else { at };
    ui.painter().rect_filled(Rect::from_min_size(min, size), CornerRadius::same(10), color.gamma_multiply(0.2));
    ui.painter().galley(min + vec2(8.0, 3.0), galley, color);
    size
}

fn month_name(month: u8) -> String {
    i18n::t(&format!("hub.month_{month}"))
}

/// The X, drawn with lines (the window's fonts may lack the glyph).
fn close_button(ui: &mut egui::Ui, t: &Tokens, centre: egui::Pos2) -> bool {
    let rect = Rect::from_center_size(centre, vec2(28.0, 28.0));
    let resp = ui.interact(rect, ui.scope_id().with("news-close"), Sense::click()).on_hover_text(i18n::t("hub.close"));
    if resp.hovered() {
        ui.painter().rect_filled(rect, CornerRadius::same(6), t.chip);
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let stroke = Stroke::new(1.6, if resp.hovered() { t.ink_strong } else { t.muted });
    ui.painter().line_segment([centre + vec2(-5.0, -5.0), centre + vec2(5.0, 5.0)], stroke);
    ui.painter().line_segment([centre + vec2(-5.0, 5.0), centre + vec2(5.0, -5.0)], stroke);
    resp.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_real_changelog_is_read_whole() {
        let versions = parse(CHANGELOG);
        let headings = CHANGELOG.lines().filter(|l| l.starts_with("## [") && !l.contains("Unreleased")).count();
        assert_eq!(versions.len(), headings, "a version without a date would be missing");
        let after_unreleased = CHANGELOG.split_once("\n## [0").unwrap().1;
        let items = after_unreleased.lines().filter(|l| l.starts_with("- ")).count();
        assert_eq!(versions.iter().map(|v| v.entries.len()).sum::<usize>(), items);
        for v in &versions {
            assert!(!v.entries.is_empty(), "{} says nothing", v.number);
            for e in &v.entries {
                assert!(!(e.title.is_empty() && e.text.is_empty()), "{}", v.number);
                assert!(!e.text.starts_with([',', ';', '.']), "{}: {}", v.number, e.text);
                assert!(!e.title.contains("**") && !e.text.contains("**") && !e.text.contains("]("), "{}: {}", v.number, e.text);
            }
        }
        assert!(versions.windows(2).all(|w| is_newer(&w[0].number, &w[1].number) && w[0].date >= w[1].date), "newest first");
    }

    #[test]
    fn versions_are_grouped_by_month() {
        let versions = parse(CHANGELOG);
        let months = by_month(&versions);
        assert_eq!(months.iter().map(|(_, l)| l.len()).sum::<usize>(), versions.len());
        assert!(months.windows(2).all(|w| w[0].0 > w[1].0), "each month once, newest first");
        for (month, list) in &months {
            assert!(list.iter().all(|&i| (versions[i].date.0, versions[i].date.1) == *month));
        }
    }

    #[test]
    fn an_entry_has_its_kind_title_and_plain_words() {
        let text = "## [Unreleased]\n\n### Added\n\n- Secret.\n\n## [1.2.0] - 2026-12-15\n\nFirst *words*.\n\n### Fixed\n\n- **The bar.** It `*.pdf` reads [this](https://x.y) now,\n  on two lines.\n\n### Added\n- Plain one\n\n## [1.1.0]\n\n- No date.\n";
        let v = parse(text);
        assert_eq!(v.len(), 1);
        assert_eq!((v[0].number.as_str(), v[0].date, v[0].intro.as_str()), ("1.2.0", (2026, 12, 15), "First words."));
        assert_eq!(v[0].entries[0], Entry { kind: Kind::Fix, title: "The bar".into(), text: "It *.pdf reads this now, on two lines.".into() });
        let e = entry(Kind::Update, "**Mail**, a new app. It reads `.eml`.");
        assert_eq!((e.title.as_str(), e.text.as_str()), ("Mail, a new app", "It reads .eml."));
        assert_eq!(v[0].entries[1], Entry { kind: Kind::Update, title: String::new(), text: "Plain one".into() });
    }

    #[test]
    fn it_opens_alone_once_after_an_update_and_never_on_a_first_install() {
        assert!(opens_alone(Some("0.10.2\n"), "0.11.0", true));
        assert!(!opens_alone(Some("0.11.0"), "0.11.0", true));
        assert!(!opens_alone(Some("0.11.0"), "0.10.2", true), "after going back");
        assert!(opens_alone(None, "0.11.0", true), "the last hub did not have this window");
        assert!(!opens_alone(None, "0.11.0", false));
    }

    /// The window drawn with no screen, one frame per call.
    struct Drawn {
        ctx: egui::Context,
        news: News,
        time: f64,
    }

    impl Drawn {
        fn open() -> Self {
            let versions = parse(CHANGELOG);
            let months = by_month(&versions);
            let mut news = News { versions, months, ..News::new() };
            news.show();
            let mut drawn = Self { ctx: egui::Context::default(), news, time: 0.0 };
            vf_ui::theme::install(&drawn.ctx);
            drawn.frames(10, vec![]);
            drawn
        }

        /// The events happen in the first frame, the others follow with nobody touching anything.
        fn frames(&mut self, n: usize, events: Vec<egui::Event>) {
            let t = Tokens::get(&self.ctx);
            for k in 0..n {
                self.time += 0.05;
                let input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1000.0, 700.0))),
                    time: Some(self.time),
                    events: if k == 0 { events.clone() } else { vec![] },
                    focused: true,
                    ..Default::default()
                };
                let _ = self.ctx.run_ui(input, |ui| self.news.ui(&ui.ctx().clone(), &t));
            }
        }

        fn wheel(&mut self, at: egui::Pos2, y: f32) {
            let delta = vec2(0.0, y);
            let event = egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta, phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Unknown, modifiers: Default::default() };
            self.frames(1, vec![egui::Event::PointerMoved(at)]);
            self.frames(40, vec![event]);
        }

        fn click(&mut self, at: egui::Pos2) {
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            self.frames(1, vec![egui::Event::PointerMoved(at)]);
            self.frames(1, vec![button(true)]);
            self.frames(30, vec![button(false)]);
        }
    }

    /// In 0.11.0 the list went back to the chosen version at every frame, so the older ones could not be reached.
    #[test]
    fn the_list_stays_where_it_is_scrolled_and_old_versions_can_be_chosen() {
        let mut w = Drawn::open();
        let (list, notes) = (pos2(200.0, 300.0), pos2(600.0, 300.0));
        let newest = w.news.chosen;
        w.wheel(list, -5000.0);
        assert_eq!(w.news.chosen, newest, "scrolling the list chooses nothing");
        w.click(list);
        let old = w.news.chosen;
        assert!(old + 15 > w.news.versions.len(), "the click took version {old} of {}: the list had gone back up", w.news.versions.len());
        w.frames(40, vec![]);
        assert_eq!(w.news.chosen, old, "and it stays chosen");
        // the notes scroll too, stay there, and the list follows them
        w.wheel(notes, 5000.0);
        let up = w.news.chosen;
        assert!(up < old);
        w.frames(40, vec![]);
        assert_eq!(w.news.chosen, up);
        w.wheel(notes, 100_000.0);
        assert_eq!(w.news.chosen, 0);
        w.click(pos2(200.0, 200.0));
        assert!(w.news.chosen < 10, "the list is back at the newest versions: {}", w.news.chosen);
    }
}
