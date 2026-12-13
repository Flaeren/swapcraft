//! The hub's settings window (the gear, top right) and the welcome dialog shown the first time it runs.
//!
//! Language: English is the base; the choice is saved in `%APPDATA%\voidflare\language.txt`, which every voidflare
//! app reads when it starts. (The hub's own window is English for now.)
//! Shortcuts: a Start menu entry can be made here. Windows does not let a program pin itself to the taskbar, so the
//! window says how to do it by hand from the Start menu entry.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Color32, FontId, Id, Modal, Pos2, Rect, RichText, Sense, Stroke, vec2};
use vf_core::i18n::{self, Lang};
use vf_core::shortcuts::{self, Place, State};
use vf_core::update;
use vf_ui::theme::{Appearance, Tokens};

/// `%APPDATA%\voidflare` (Linux: `~/.config/voidflare`), where the hub keeps its few settings.
pub fn data_dir() -> Option<PathBuf> {
    vf_core::platform::data_dir()
}

const WELCOME_MARK: &str = "welcome.txt";
/// The drag-and-drop step (right-click menu, drop bar) has been answered: people who saw the older welcome dialog get
/// that step once, on their first start after the update.
const DRAG_MARK: &str = "welcome-drag.txt";

/// Has the welcome dialog already been answered (either way) in `dir`?
pub fn welcome_done_in(dir: &Path) -> bool {
    dir.join(WELCOME_MARK).is_file()
}

pub fn mark_welcome_done_in(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join(WELCOME_MARK), "done\n");
}

pub fn drag_step_done_in(dir: &Path) -> bool {
    dir.join(DRAG_MARK).is_file()
}

pub fn mark_drag_step_done_in(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join(DRAG_MARK), "done\n");
}

/// The questions of the welcome dialog, asked one after the other.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    /// An entry in the Start menu (the applications menu on Linux).
    Start,
    Desktop,
    /// The right-click menu and the drop bar (which runs from the start of Windows).
    Drag,
}

/// Which questions to ask. A first start asks them all; a start after an update asks only the drag step, once, of
/// whoever answered the older dialog. `drag_possible`: this PC can have them (Windows, the helper next to the hub).
fn plan(shortcuts_supported: bool, welcome_done: bool, drag_done: bool, drag_possible: bool) -> Vec<Step> {
    let mut steps = Vec::new();
    if shortcuts_supported && !welcome_done {
        steps.extend([Step::Start, Step::Desktop]);
    }
    if drag_possible && !drag_done {
        steps.push(Step::Drag);
    }
    steps
}

/// The drop bar's program, if it sits next to this hub.
fn tray_exe() -> Option<PathBuf> {
    std::env::current_exe().ok().and_then(|e| vf_core::tray::exe_beside(&e))
}

/// The drop bar can be offered: Windows, with its program next to the hub.
fn drag_possible() -> bool {
    // (the right-click menu is added too where there is one: `enable_drag`; the Mac has the bar only)
    vf_core::tray::SUPPORTED && tray_exe().is_some()
}

/// A hub that moved (the folder is portable) leaves the start with Windows pointing at the old place: point it here.
/// Does nothing when the person never turned the bar on.
pub fn keep_tray_pointing_here() {
    if let Some(exe) = tray_exe()
        && vf_core::tray::autostart_on()
        && !vf_core::tray::autostart_points_to(&exe)
    {
        let _ = vf_core::tray::set_autostart(&exe, true);
    }
}

pub struct Settings {
    /// The settings window is open.
    pub open: bool,
    /// The welcome dialog is showing.
    welcome: bool,
    /// The questions the dialog asks, and which one it is at.
    steps: Vec<Step>,
    step: usize,
    /// The drop bar starts with Windows, read when the settings window opens.
    tray_on: bool,
    /// Why the drop bar could not be turned on or off, or downloaded. Success needs no words: the switch shows it.
    tray_err: Option<String>,
    /// The drop bar's program is being downloaded (a hub brought up from 0.7 has none beside it).
    tray_fetch: Option<std::sync::mpsc::Receiver<Result<PathBuf, String>>>,
    lang: Lang,
    appearance: Appearance,
    shortcut: State,
    /// The desktop shortcut, read when the window opens.
    desktop: State,
    /// Why the Start menu entry, or the desktop shortcut, could not be changed.
    start_err: Option<String>,
    desktop_err: Option<String>,
    /// When to look again at a shortcut that was just added.
    recheck_at: Option<std::time::Instant>,
    /// Why the right-click menu could not be added or removed.
    menu_err: Option<String>,
    /// The right-click menu was written for a SwapCraft somewhere else (the folder was moved), read when the window
    /// opens and after each change.
    menu_elsewhere: bool,
}

impl Settings {
    pub fn new() -> Self {
        // The shortcuts questions are not asked on macOS, which does not get them; the drag step only where it exists.
        let dir = data_dir();
        let mut steps = plan(shortcuts::SUPPORTED, dir.as_deref().is_some_and(welcome_done_in), dir.as_deref().is_some_and(drag_step_done_in), drag_possible());
        // test hook, like VOIDFLARE_HUB_TAB=settings: VOIDFLARE_HUB_TAB=welcome asks every question again
        if vf_core::platform::env_var("HUB_TAB").is_some_and(|v| v == "welcome") {
            steps = plan(shortcuts::SUPPORTED, false, false, drag_possible());
        }
        let welcome = data_dir().is_some() && !steps.is_empty();
        Self { open: false, welcome, steps, step: 0, tray_on: false, tray_err: None, tray_fetch: None, lang: i18n::remembered().unwrap_or(Lang::En), appearance: Appearance::load(), shortcut: State::Missing, desktop: State::Missing, start_err: None, desktop_err: None, recheck_at: None, menu_err: None, menu_elsewhere: false }
    }

    pub fn show_welcome(&self) -> bool {
        self.welcome
    }

    pub fn open(&mut self) {
        self.shortcut = shortcuts::state();
        self.desktop = shortcuts::state_at(Place::Desktop);
        self.tray_on = vf_core::tray::autostart_on();
        self.menu_elsewhere = menu_elsewhere();
        self.start_err = None;
        self.desktop_err = None;
        self.open = true;
    }

    /// The drag step's "Activate": the right-click menu (with the drag-and-drop part) and the drop bar, which from now
    /// on starts with Windows and starts now. The settings window shows a failure.
    fn enable_drag(&mut self) {
        if vf_core::menu::SUPPORTED {
            self.set_menu(true);
        }
        self.enable_tray();
    }

    /// Adds (or rewrites) the right-click menu, or removes it.
    fn set_menu(&mut self, on: bool) {
        let result = if on { crate::menu::install().map(drop) } else { crate::menu::uninstall() };
        self.menu_err = result.err();
        self.menu_elsewhere = menu_elsewhere();
    }

    fn enable_tray(&mut self) {
        self.tray_err = match tray_exe() {
            Some(exe) => vf_core::tray::enable(&exe).err(),
            None => Some(i18n::t("tray.missing")),
        };
        self.tray_on = vf_core::tray::autostart_on();
    }

    /// Downloads the drop bar's program from the latest release (checksum verified), on the user's click.
    fn fetch_tray(&mut self, ctx: &egui::Context) {
        let (tx, rx) = std::sync::mpsc::channel();
        self.tray_fetch = Some(rx);
        self.tray_err = None;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = update::fetch_tray(&|_, _| {}, &std::sync::atomic::AtomicBool::new(false));
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    /// Picks up the end of the download: on success the row shows the usual switch.
    fn poll_tray_fetch(&mut self) {
        let Some(rx) = &self.tray_fetch else { return };
        match rx.try_recv() {
            Ok(Ok(_)) => {
                self.tray_fetch = None;
                self.tray_err = None;
            }
            Ok(Err(e)) => {
                self.tray_fetch = None;
                self.tray_err = Some(e);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.tray_fetch = None;
                self.tray_err = Some(i18n::t("tray.missing"));
            }
        }
    }

    fn disable_tray(&mut self) {
        self.tray_err = vf_core::tray::disable().err();
        self.tray_on = vf_core::tray::autostart_on();
    }

    fn add_shortcut(&mut self) {
        self.start_err = match shortcuts::create() {
            Ok(()) => {
                // security software or a policy can remove a new shortcut a moment later: look again in two seconds
                self.recheck_at = Some(std::time::Instant::now() + std::time::Duration::from_secs(2));
                None
            }
            Err(e) => Some(i18n::tf("hub.sc_add_failed", &[("err", &e.to_string())])),
        };
        self.shortcut = shortcuts::state();
    }

    /// The second look after adding: if the shortcut is gone, say so instead of leaving the switch off in silence.
    fn recheck(&mut self) {
        self.recheck_at = None;
        self.shortcut = shortcuts::state();
        if self.shortcut == State::Missing {
            self.start_err = Some(i18n::t("hub.sc_vanished"));
        }
    }

    fn add_desktop(&mut self) {
        self.desktop_err = shortcuts::create_at(Place::Desktop).err().map(|e| i18n::tf("hub.sc_add_failed", &[("err", &e.to_string())]));
        self.desktop = shortcuts::state_at(Place::Desktop);
    }

    fn remove_desktop(&mut self) {
        self.desktop_err = shortcuts::remove_at(Place::Desktop).err();
        self.desktop = shortcuts::state_at(Place::Desktop);
    }

    fn remove_shortcut(&mut self) {
        self.start_err = shortcuts::remove().err();
        self.shortcut = shortcuts::state();
    }

    /// Draws whichever of the two windows is open. `auto_on` is the hub's update-check switch, `at_once` how many
    /// downloads it runs together.
    pub fn ui(&mut self, ctx: &egui::Context, t: &Tokens, auto_on: &mut bool, at_once: &mut u8) {
        self.poll_tray_fetch();
        if let Some(at) = self.recheck_at {
            if std::time::Instant::now() >= at {
                self.recheck();
                // the dialog is gone by now: a shortcut that vanished is shown in the settings window
                if self.start_err.is_some() {
                    self.open = true;
                }
            } else {
                ctx.request_repaint_after(std::time::Duration::from_millis(500));
            }
        }
        if self.welcome {
            self.welcome_ui(ctx, t);
        } else if self.open {
            self.settings_ui(ctx, t, auto_on, at_once);
        }
    }

    /// One question at a time: Start menu, desktop, then the drag-and-drop functions. "Not now" moves on to the next.
    fn welcome_ui(&mut self, ctx: &egui::Context, t: &Tokens) {
        let Some(kind) = self.steps.get(self.step).copied() else {
            self.welcome = false;
            return;
        };
        let mut answer: Option<bool> = None;
        Modal::new(Id::unique("welcome")).show(ctx, |ui| {
            ui.set_width(380.0);
            ui.add_space(4.0);
            if self.steps.len() > 1 {
                let (n, m) = ((self.step + 1).to_string(), self.steps.len().to_string());
                ui.label(RichText::new(i18n::tf("hub.welcome_step", &[("n", &n), ("m", &m)])).size(12.0).color(t.faint));
                ui.add_space(2.0);
            }
            // (title, text, note, the yes button)
            let (title, text, note, yes) = match kind {
                Step::Start => ("hub.welcome_title", "hub.welcome_text", Some("hub.welcome_note"), "hub.btn_add_start"),
                Step::Desktop => ("hub.welcome2_title", "hub.welcome2_text", None, "hub.btn_add_desktop_short"),
                Step::Drag => ("hub.welcome3_title", "hub.welcome3_text", Some("hub.welcome3_note"), "hub.btn_enable"),
            };
            ui.label(RichText::new(i18n::t(title)).font(vf_ui::theme::strong(18.0)).color(t.ink_strong));
            ui.add_space(8.0);
            ui.label(RichText::new(i18n::t(text)).color(t.muted));
            if let Some(note) = note {
                ui.add_space(6.0);
                ui.label(RichText::new(i18n::t(note)).size(12.0).color(t.faint));
            }
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if primary(ui, t, &i18n::t(yes)).clicked() {
                    answer = Some(true);
                }
                if ui.add(egui::Button::new(RichText::new(i18n::t("hub.btn_not_now")).font(FontId::proportional(12.5)))).clicked() {
                    answer = Some(false);
                }
            });
        });
        let Some(add) = answer else { return };
        if add {
            match kind {
                Step::Start => self.add_shortcut(),
                Step::Desktop => self.add_desktop(),
                Step::Drag => self.enable_drag(),
            }
        }
        self.step += 1;
        if self.step < self.steps.len() {
            return;
        }
        // the last question was answered: remember it, and close
        if let Some(dir) = data_dir() {
            if self.steps.contains(&Step::Start) {
                mark_welcome_done_in(&dir);
            }
            if self.steps.contains(&Step::Drag) {
                mark_drag_step_done_in(&dir);
                mark_welcome_done_in(&dir);
            }
        }
        self.welcome = false;
        // after "add", show the result in the settings window so a failure is not silent
        if [&self.start_err, &self.desktop_err, &self.menu_err, &self.tray_err].into_iter().any(Option::is_some) {
            self.open = true; // (not `open()`: it would clear the messages)
        }
    }

    fn settings_ui(&mut self, ctx: &egui::Context, t: &Tokens, auto_on: &mut bool, at_once: &mut u8) {
        let frame = egui::Frame::popup(&ctx.global_style()).inner_margin(egui::Margin::symmetric(20, 14));
        let resp = Modal::new(Id::unique("settings")).frame(frame).show(ctx, |ui| {
            ui.set_width(500.0);
            ui.add_space(4.0);
            ui.label(RichText::new(i18n::t("hub.set_title")).font(vf_ui::theme::strong(18.0)).color(t.ink_strong));
            // Taller than a small window: the groups scroll, the title and the Close row stay in view.
            let max_h = (ctx.content_rect().height() - 130.0).max(200.0);
            egui::ScrollArea::vertical().max_height(max_h).auto_shrink([false, true]).show(ui, |ui| {
                self.pc_group(ui, t);
                self.look_group(ctx, ui, t);
                self.program_group(ui, t, auto_on, at_once);
            });
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(i18n::tf("hub.version_label", &[("v", env!("CARGO_PKG_VERSION"))])).font(FontId::proportional(12.5)).color(t.faint));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(RichText::new(i18n::t("hub.close")).font(FontId::proportional(12.5))).clicked() {
                        ui.close();
                    }
                });
            });
        });
        if resp.should_close() {
            self.open = false;
        }
    }

    /// Where SwapCraft shows up on this PC: the drop bar, the right-click menu, the two shortcuts. What a system
    /// does not have is left out.
    fn pc_group(&mut self, ui: &mut egui::Ui, t: &Tokens) {
        if !(vf_core::tray::SUPPORTED || vf_core::menu::SUPPORTED || shortcuts::SUPPORTED) {
            return;
        }
        group(ui, t, "hub.grp_pc", |ui| {
            let mut first = true;
            if vf_core::tray::SUPPORTED {
                self.bar_row(ui, t, &mut first);
            }
            if vf_core::menu::SUPPORTED {
                self.menu_row(ui, t, &mut first);
            }
            if shortcuts::SUPPORTED {
                self.start_row(ui, t, &mut first);
                self.desktop_row(ui, t, &mut first);
            }
        });
        note(ui, t, "hub.pc_note");
    }

    fn bar_row(&mut self, ui: &mut egui::Ui, t: &Tokens, first: &mut bool) {
        let title = i18n::t("tray.sec");
        // Without its program beside the hub (a hub brought up from 0.7 by its own updater has none) the row offers
        // to download it.
        if tray_exe().is_none() {
            let get = i18n::t("tray.btn_get");
            let fetching = self.tray_fetch.is_some();
            let (text, color) = match &self.tray_err {
                _ if fetching => (i18n::t("tray.getting"), t.muted),
                Some(e) => (e.clone(), t.bad),
                None => (i18n::t("tray.missing"), t.bad),
            };
            let width = if fetching { 0.0 } else { button_width(ui, &get) };
            let mut fetch = false;
            row(ui, t, first, &title, &text, color, width, |ui| {
                if !fetching {
                    fetch = primary(ui, t, &get).clicked();
                }
            });
            if fetch {
                self.fetch_tray(ui.ctx());
            }
            if fetching {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
            }
            return;
        }
        let (text, color) = match &self.tray_err {
            Some(e) => (e.clone(), t.bad),
            None => (i18n::t("hub.row_bar_text"), t.muted),
        };
        let mut on = self.tray_on;
        let mut changed = false;
        row(ui, t, first, &title, &text, color, SWITCH.x, |ui| changed = switch(ui, t, &mut on, &title).changed());
        if changed {
            if on {
                self.enable_tray();
            } else {
                self.disable_tray();
            }
        }
    }

    fn menu_row(&mut self, ui: &mut egui::Ui, t: &Tokens, first: &mut bool) {
        let title = i18n::t("menu.sec");
        let mut on = crate::menu::installed();
        let stale = on && self.menu_elsewhere;
        let (text, color) = match &self.menu_err {
            Some(e) => (e.clone(), t.bad),
            None if stale => (i18n::t("hub.stale_elsewhere"), t.bad),
            None => (i18n::t("hub.row_menu_text"), t.muted),
        };
        let point = i18n::t("hub.btn_point");
        let width = SWITCH.x + if stale { button_width(ui, &point) + 10.0 } else { 0.0 };
        let (mut changed, mut rewrite) = (false, false);
        row(ui, t, first, &title, &text, color, width, |ui| {
            changed = switch(ui, t, &mut on, &title).changed();
            if stale {
                ui.add_space(10.0);
                rewrite = primary(ui, t, &point).on_hover_text(i18n::t("menu.btn_rewrite_hint")).clicked();
            }
        });
        if changed {
            self.set_menu(on);
        } else if rewrite {
            self.set_menu(true);
        }
    }

    fn start_row(&mut self, ui: &mut egui::Ui, t: &Tokens, first: &mut bool) {
        let (stale, hint) = match &self.shortcut {
            State::Stale(p) if p.as_os_str().is_empty() => (Some(i18n::t("hub.sc_unreadable")), None),
            State::Stale(p) => (Some(i18n::t("hub.stale_elsewhere")), Some(p.display().to_string())),
            _ => (None, None),
        };
        let on = self.shortcut != State::Missing;
        let (add, point) = shortcut_row(ui, t, first, &i18n::t("hub.row_start"), &i18n::t("hub.row_start_text"), on, self.start_err.as_deref(), stale, hint);
        if point {
            self.add_shortcut();
        } else if let Some(add) = add {
            if add {
                self.add_shortcut();
            } else {
                self.remove_shortcut();
            }
        }
    }

    fn desktop_row(&mut self, ui: &mut egui::Ui, t: &Tokens, first: &mut bool) {
        let (stale, hint) = match &self.desktop {
            State::Stale(p) if p.as_os_str().is_empty() => (Some(i18n::t("hub.dt_unreadable")), None),
            State::Stale(p) => (Some(i18n::t("hub.stale_elsewhere")), Some(p.display().to_string())),
            _ => (None, None),
        };
        let on = self.desktop != State::Missing;
        let (add, point) = shortcut_row(ui, t, first, &i18n::t("hub.row_desktop"), &i18n::t("hub.row_desktop_text"), on, self.desktop_err.as_deref(), stale, hint);
        if point {
            self.add_desktop();
        } else if let Some(add) = add {
            if add {
                self.add_desktop();
            } else {
                self.remove_desktop();
            }
        }
    }

    fn look_group(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, t: &Tokens) {
        group(ui, t, "hub.sec_appearance", |ui| {
            let mut first = true;
            // Choices shown side by side, not in a drop-down: a drop-down inside this window stopped opening after a
            // click whose press and release came in the same instant (a touchpad tap), until the next restart.
            choices(ui, t, &mut first, &i18n::t("hub.sec_language"), |ui| {
                for l in Lang::ALL {
                    if ui.selectable_value(&mut self.lang, l, RichText::new(l.name()).font(FontId::proportional(13.0))).clicked() {
                        i18n::set_language(l, true);
                        ui.ctx().request_repaint();
                        // the File Explorer menu is written in the language of its time: write it again in the new one
                        crate::menu::refresh(&vf_core::recipe::load().unwrap_or_default());
                    }
                }
            });
            choices(ui, t, &mut first, &i18n::t("hub.row_theme"), |ui| {
                for a in Appearance::ALL {
                    let name = i18n::t(match a {
                        Appearance::Black => "hub.appearance_black",
                        Appearance::System => "hub.appearance_system",
                        Appearance::Dark => "hub.appearance_dark",
                        Appearance::Light => "hub.appearance_light",
                    });
                    if ui.selectable_value(&mut self.appearance, a, RichText::new(name).font(FontId::proportional(13.0))).clicked() {
                        a.save();
                        a.apply(ctx);
                    }
                }
            });
        });
        note(ui, t, "hub.look_note");
    }

    fn program_group(&mut self, ui: &mut egui::Ui, t: &Tokens, auto_on: &mut bool, at_once: &mut u8) {
        group(ui, t, "hub.grp_program", |ui| {
            let mut first = true;
            let title = i18n::t("hub.check_at_start");
            let mut changed = false;
            row(ui, t, &mut first, &title, &i18n::t("hub.updates_note"), t.muted, SWITCH.x, |ui| changed = switch(ui, t, auto_on, &title).changed());
            if changed {
                update::set_auto(*auto_on);
            }
            at_once_row(ui, t, &mut first, at_once);
            if let Some(dir) = data_dir() {
                let open = i18n::t("hub.open_folder");
                let width = button_width(ui, &open);
                row(ui, t, &mut first, &i18n::t("hub.row_data"), &dir.display().to_string(), t.muted, width, |ui| {
                    if ui.add(egui::Button::new(RichText::new(&open).font(FontId::proportional(12.5))).min_size(vec2(0.0, 30.0))).clicked() {
                        let _ = std::fs::create_dir_all(&dir);
                        vf_core::platform::open_folder(&dir);
                    }
                });
            }
        });
    }
}

/// The right-click menu is on, and the drag-and-drop part it saved starts a SwapCraft that is not this one. Known only
/// where that part was written (Windows with its DLL, through its file); Linux reads Nemo's action.
fn menu_elsewhere() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    if !cfg!(windows) {
        return vf_core::menu::installed() && !vf_core::menu::points_here(&exe);
    }
    vf_core::menu::dragmenu::path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|text| vf_core::menu::dragmenu::Config::parse(&text))
        .is_some_and(|c| !c.exe.to_string_lossy().eq_ignore_ascii_case(&exe.to_string_lossy()))
}

const SWITCH: egui::Vec2 = vec2(38.0, 22.0);

/// An on/off switch. `name` is what a screen reader says.
fn switch(ui: &mut egui::Ui, t: &Tokens, on: &mut bool, name: &str) -> egui::Response {
    let (rect, mut resp) = ui.allocate_exact_size(SWITCH, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, name));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let how = ui.ctx().animate_bool_with_time(resp.id, *on, 0.12);
    let p = ui.painter();
    p.rect_filled(rect, 11.0, t.line_strong.lerp_to_gamma(t.good, how));
    let x = egui::lerp((rect.left() + 11.0)..=(rect.right() - 11.0), how);
    let knob = if *on { if t.dark { t.invert_fg } else { Color32::WHITE } } else { t.muted };
    p.circle_filled(Pos2::new(x, rect.center().y), 8.0, knob);
    if resp.has_focus() {
        p.rect_stroke(rect.expand(2.0), 13.0, Stroke::new(1.0, t.ink_strong), egui::StrokeKind::Outside);
    }
    resp
}

/// A titled box of rows.
fn group(ui: &mut egui::Ui, t: &Tokens, title: &str, rows: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(14.0);
    ui.label(RichText::new(i18n::t(title).to_uppercase()).font(vf_ui::theme::strong(11.0)).color(t.muted));
    ui.add_space(4.0);
    egui::Frame::new().fill(t.sunken).stroke(Stroke::new(1.0, t.line)).corner_radius(10).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        rows(ui);
    });
}

fn note(ui: &mut egui::Ui, t: &Tokens, key: &str) {
    ui.add_space(4.0);
    ui.label(RichText::new(i18n::t(key)).size(12.0).color(t.faint));
}

/// The hairline between two rows of a box.
fn separate(ui: &egui::Ui, t: &Tokens, first: &mut bool, rect: Rect) {
    if !std::mem::take(first) {
        ui.painter().hline(rect.x_range(), rect.top(), Stroke::new(1.0, t.line));
    }
}

const ROW_PAD: f32 = 12.0;

/// A name over one explanation, and the controls on the right (`width` of them), both centred in the row.
#[allow(clippy::too_many_arguments)]
fn row(ui: &mut egui::Ui, t: &Tokens, first: &mut bool, title: &str, text: &str, text_color: Color32, width: f32, controls: impl FnOnce(&mut egui::Ui)) {
    let full = ui.available_width();
    let text_w = full - 2.0 * ROW_PAD - if width > 0.0 { width + 14.0 } else { 0.0 };
    let title = ui.painter().layout(title.to_owned(), vf_ui::theme::strong(13.0), t.ink_strong, text_w);
    let text = ui.painter().layout(text.to_owned(), FontId::proportional(12.0), text_color, text_w);
    let content = title.size().y + 2.0 + text.size().y;
    let (rect, _) = ui.allocate_exact_size(vec2(full, (content + 18.0).max(52.0)), Sense::hover());
    separate(ui, t, first, rect);
    let top = Pos2::new(rect.left() + ROW_PAD, rect.center().y - content / 2.0);
    let second = top + vec2(0.0, title.size().y + 2.0);
    ui.painter().galley(top, title, t.ink_strong);
    ui.painter().galley(second, text, text_color);
    let room = Rect::from_min_max(Pos2::new(rect.right() - ROW_PAD - width, rect.top()), Pos2::new(rect.right() - ROW_PAD, rect.bottom()));
    let mut side = ui.new_child(egui::UiBuilder::new().max_rect(room).layout(egui::Layout::right_to_left(egui::Align::Center)));
    side.spacing_mut().item_spacing.x = 0.0;
    controls(&mut side);
}

/// A shortcut's row: the switch, and "point it here" when it leads somewhere else (`stale`, with that place in the
/// hover text). Returns what the switch was turned to, if it was, and whether the button was clicked.
#[allow(clippy::too_many_arguments)]
fn shortcut_row(ui: &mut egui::Ui, t: &Tokens, first: &mut bool, title: &str, about: &str, on: bool, err: Option<&str>, stale: Option<String>, hint: Option<String>) -> (Option<bool>, bool) {
    let (text, color) = match (err, &stale) {
        (Some(e), _) => (e.to_owned(), t.bad),
        (None, Some(s)) => (s.clone(), t.bad),
        (None, None) => (about.to_owned(), t.muted),
    };
    let point = i18n::t("hub.btn_point");
    let width = SWITCH.x + if stale.is_some() { button_width(ui, &point) + 10.0 } else { 0.0 };
    let mut value = on;
    let (mut turned, mut clicked) = (None, false);
    row(ui, t, first, title, &text, color, width, |ui| {
        if switch(ui, t, &mut value, title).changed() {
            turned = Some(value);
        }
        if stale.is_some() {
            ui.add_space(10.0);
            let button = primary(ui, t, &point);
            clicked = match hint {
                Some(path) => button.on_hover_text(path),
                None => button,
            }
            .clicked();
        }
    });
    (turned, clicked)
}

/// How many downloads run at once: the name and what it means, with the choices side by side under them.
fn at_once_row(ui: &mut egui::Ui, t: &Tokens, first: &mut bool, at_once: &mut u8) {
    let top = ui.cursor().top();
    let frame = egui::Frame::new().inner_margin(egui::Margin::symmetric(ROW_PAD as i8, 10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(i18n::t("hub.row_at_once")).font(vf_ui::theme::strong(13.0)).color(t.ink_strong));
        ui.add_space(2.0);
        ui.label(RichText::new(i18n::t("hub.row_at_once_text")).size(12.0).color(t.muted));
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let before = *at_once;
            for n in 1..=update::MAX_AT_ONCE {
                ui.selectable_value(at_once, n, RichText::new(n.to_string()).font(FontId::proportional(13.0)));
            }
            ui.selectable_value(at_once, 0, RichText::new(i18n::t("hub.no_limit")).font(FontId::proportional(13.0)));
            if *at_once != before {
                update::set_at_once(*at_once);
            }
        });
    });
    separate(ui, t, first, Rect::from_min_max(Pos2::new(frame.response.rect.left(), top), frame.response.rect.max));
}

/// A row of side-by-side choices after its name.
fn choices(ui: &mut egui::Ui, t: &Tokens, first: &mut bool, name: &str, pills: impl FnOnce(&mut egui::Ui)) {
    let top = ui.cursor().top();
    let line = egui::Frame::new().inner_margin(egui::Margin::symmetric(ROW_PAD as i8, 10)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (label, _) = ui.allocate_exact_size(vec2(74.0, 24.0), Sense::hover());
            ui.painter().text(label.left_center(), egui::Align2::LEFT_CENTER, name, vf_ui::theme::strong(13.0), t.ink_strong);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                pills(ui);
            });
        });
    });
    separate(ui, t, first, Rect::from_min_max(Pos2::new(line.response.rect.left(), top), line.response.rect.max));
}

/// How wide [`primary`] (or a plain button of that label) comes out.
fn button_width(ui: &egui::Ui, label: &str) -> f32 {
    ui.painter().layout_no_wrap(label.to_owned(), vf_ui::theme::strong(12.5), Color32::WHITE).size().x + 2.0 * ui.spacing().button_padding.x + 2.0
}

fn primary(ui: &mut egui::Ui, t: &Tokens, label: &str) -> egui::Response {
    ui.add(egui::Button::new(RichText::new(label).font(vf_ui::theme::strong(12.5)).color(t.invert_fg)).fill(t.invert_bg).min_size(vec2(0.0, 30.0)))
}

/// A gear drawn with lines (the window's fonts have no gear glyph): a ring and eight teeth.
pub fn paint_gear(p: &egui::Painter, c: Pos2, r: f32, color: Color32) {
    p.circle_stroke(c, r * 0.52, Stroke::new(1.6, color));
    p.circle_stroke(c, r * 0.18, Stroke::new(1.2, color));
    for k in 0..8 {
        let a = k as f32 * std::f32::consts::TAU / 8.0;
        let (s, co) = a.sin_cos();
        p.line_segment([c + vec2(co, s) * (r * 0.66), c + vec2(co, s) * r], Stroke::new(2.6, color));
    }
}

/// The gear button at `rect`; true when clicked.
pub fn gear_button(ui: &mut egui::Ui, t: &Tokens, rect: Rect) -> bool {
    let resp = ui.interact(rect, ui.scope_id().with("gear"), Sense::click());
    let color = if resp.hovered() { t.ink_strong } else { t.faint };
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter().rect_filled(rect, 16.0, t.chip);
    }
    paint_gear(ui.painter(), rect.center(), 9.0, color);
    resp.on_hover_text(i18n::t("hub.set_title")).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real press and release on a switch turns it, and a second one turns it back.
    #[test]
    fn a_click_turns_a_switch_and_says_it_changed() {
        let ctx = egui::Context::default();
        let mut on = false;
        let mut centre = Pos2::ZERO;
        let frame = |events: Vec<egui::Event>, on: &mut bool, centre: &mut Pos2| {
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(200.0, 100.0))), events, ..Default::default() };
            let mut changed = false;
            let _ = ctx.run_ui(input, |ui| {
                let r = switch(ui, &Tokens::BLACK, on, "test");
                *centre = r.rect.center();
                changed |= r.changed();
            });
            changed
        };
        frame(vec![], &mut on, &mut centre);
        for expected in [true, false] {
            let at = centre;
            let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            let pressed = frame(vec![egui::Event::PointerMoved(at), button(true)], &mut on, &mut centre);
            let released = frame(vec![button(false)], &mut on, &mut centre);
            assert!(pressed || released, "the switch did not say it changed");
            assert_eq!(on, expected);
        }
    }

    #[test]
    fn the_welcome_asks_in_order_and_an_update_asks_only_the_new_step() {
        // first start on Windows with the drop bar: Start, desktop, drag
        assert_eq!(plan(true, false, false, true), [Step::Start, Step::Desktop, Step::Drag]);
        // first start without the bar's program: the two shortcuts only
        assert_eq!(plan(true, false, false, false), [Step::Start, Step::Desktop]);
        // answered the old dialog, not the drag step yet: just that one
        assert_eq!(plan(true, true, false, true), [Step::Drag]);
        // everything answered, or macOS: nothing
        assert!(plan(true, true, true, true).is_empty());
        assert!(plan(false, true, true, false).is_empty());
    }

    #[test]
    fn the_drag_step_is_asked_once() {
        let dir = std::env::temp_dir().join(format!("vf-welcome-drag-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!drag_step_done_in(&dir));
        mark_drag_step_done_in(&dir);
        assert!(drag_step_done_in(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_welcome_dialog_is_asked_once() {
        let dir = std::env::temp_dir().join(format!("vf-welcome-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!welcome_done_in(&dir));
        mark_welcome_done_in(&dir);
        assert!(welcome_done_in(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
