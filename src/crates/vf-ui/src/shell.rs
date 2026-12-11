//! The window shared by the single-purpose converter apps: file list, options, destination, progress
//! and log. An app is a [`Config`]; `run` opens the window.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use eframe::egui::{self, Align, Align2, Layout, RichText, TextureHandle, vec2};
use vf_core::engine::Engine;
use vf_core::i18n;
use vf_core::job::{self, Destination, Event, Outcome, Spec};
use vf_core::{t, tf};

use crate::theme::{self, Tokens};
use crate::widgets::{self, Kind, PAD, button, section};

pub const SHELL_CATALOG: &str = include_str!("../assets/shell.tsv");

/// A yes/no option that adds `arg` to the engine's command line when ticked.
pub struct OptionDef {
    /// Catalog key of the label.
    pub label_key: &'static str,
    pub arg: &'static str,
    pub default: bool,
}

/// Converts one file with the settings in the `Spec`, into a folder.
pub type Runner = fn(&Spec, &std::path::Path, &std::path::Path) -> Result<PathBuf, String>;

/// One output format an app offers when it converts to several. `args` go to the engine for this format only
/// (a bit depth, a compression...).
pub struct FormatDef {
    pub ext: &'static str,
    /// Shown in the list, translated when it has words in it (`routes::shown_label`).
    pub label: &'static str,
    pub args: &'static [&'static str],
}

/// A 1-100 quality slider, shown only while one of `exts` is the chosen format.
pub struct QualityDef {
    pub arg: &'static str,
    pub default: u32,
    pub exts: &'static [&'static str],
    /// If set, a "longest side" limit is offered too, passed as this argument (`job::MAX_SIDE`).
    pub max_side_arg: Option<&'static str>,
}

pub struct Config {
    /// Window title and header text. A product name, so it is not translated.
    pub title: &'static str,
    pub engine: Engine,
    /// Shown in the "engine missing" message, e.g. `WordCraft`.
    pub engine_name: &'static str,
    /// Lower-case extensions of the files the app takes.
    pub exts: &'static [&'static str],
    /// The one output type, when `formats` is empty.
    pub out_ext: &'static str,
    /// Output formats to choose from. Empty: the app always writes `out_ext`.
    pub formats: &'static [FormatDef],
    /// The format to preselect when every file already has the default's type and converting to that type again is
    /// useful (an MP4 made smaller). `None`: the first format of another type is taken.
    pub same_type: Option<usize>,
    pub quality: Option<QualityDef>,
    /// How one file is converted, when the engine has no plain `convert <in> <out>` (FilmCraft: see `vf_core::film`).
    pub runner: Option<Runner>,
    pub options: &'static [OptionDef],
    /// If set, a password field is shown and its value is passed in this environment variable.
    pub password_env: Option<&'static str>,
    /// Instead of the field: tells a password error apart (`Some(wrong)`) so the app asks for the password in a
    /// window when a file needs one, and converts those files again with it. Needs `password_env`.
    pub ask_password: Option<fn(&str) -> Option<bool>>,
    /// 256x256 RGBA: the window icon.
    pub icon_256: &'static [u8],
    /// 128x128 RGBA: the icon in the header.
    pub icon_128: &'static [u8],
    /// The app's own TSV catalog (keys `app.*` plus its option labels).
    pub catalog: &'static str,
}

struct ConverterApp {
    cfg: &'static Config,
    cli: Option<PathBuf>,
    files: Vec<PathBuf>,
    selected: BTreeSet<usize>,
    options: Vec<bool>,
    /// Index into `cfg.formats`.
    format: usize,
    /// The user picked the format: adding files no longer changes it.
    format_chosen: bool,
    /// Files that go to another format than `format`: index into `cfg.formats`, by path so removing files keeps it.
    per_file: BTreeMap<PathBuf, usize>,
    quality: u32,
    /// Resize images larger than `max_side` pixels on their longer side.
    limit_side: bool,
    max_side: u32,
    password: String,
    recursive: bool,
    beside: bool,
    out_dir: String,
    open_when_done: bool,
    rx: Option<mpsc::Receiver<Event>>,
    cancel: Arc<AtomicBool>,
    running: bool,
    progress: (usize, usize),
    log: Vec<(String, Kind)>,
    notice: Option<(String, String)>,
    /// Files that stopped on a missing or wrong password, while the window asking for it is open.
    asking: Option<Asking>,
    icon: TextureHandle,
}

struct Asking {
    files: Vec<PathBuf>,
    wrong: bool,
    text: String,
}

impl ConverterApp {
    fn new(cc: &eframe::CreationContext<'_>, cfg: &'static Config, initial: Vec<PathBuf>) -> Self {
        theme::install(&cc.egui_ctx);
        let cli = cfg.engine.find();
        let notice = cli.is_none().then(|| {
            (t("ui.engine_missing_title"), tf("ui.engine_missing", &[("cli", cfg.engine.cli), ("engine", cfg.engine_name)]))
        });
        let mut app = Self {
            cfg,
            cli,
            files: Vec::new(),
            selected: BTreeSet::new(),
            options: cfg.options.iter().map(|o| o.default).collect(),
            format: 0,
            format_chosen: false,
            per_file: BTreeMap::new(),
            quality: cfg.quality.as_ref().map_or(0, |q| q.default),
            limit_side: false,
            max_side: 1920,
            password: String::new(),
            recursive: true,
            beside: true,
            out_dir: documents_dir(),
            open_when_done: true,
            rx: None,
            cancel: Arc::new(AtomicBool::new(false)),
            running: false,
            progress: (0, 0),
            log: Vec::new(),
            notice,
            asking: None,
            icon: widgets::load_icon(&cc.egui_ctx, cfg.icon_128),
        };
        app.add(&initial);
        app
    }

    fn add(&mut self, paths: &[PathBuf]) {
        let known: BTreeSet<String> = self.files.iter().map(|f| f.to_string_lossy().to_lowercase()).collect();
        for f in job::collect(paths, self.cfg.exts, self.recursive) {
            if !known.contains(&f.to_string_lossy().to_lowercase()) {
                self.files.push(f);
            }
        }
        self.avoid_same_format();
    }

    /// The first format in the menu is the default, but converting a PNG to PNG or an EPUB to EPUB only ends in "this
    /// is already a .png file": when every file already is the format chosen, the first other one is taken instead.
    /// Not once the user has picked a format.
    fn avoid_same_format(&mut self) {
        let same = |a: &str, b: &str| {
            let canon = |e: &str| match e {
                "jpeg" => "jpg".to_owned(),
                "tiff" => "tif".to_owned(),
                "aif" => "aiff".to_owned(),
                other => other.to_owned(),
            };
            canon(a) == canon(b)
        };
        if self.format_chosen || self.files.is_empty() || self.cfg.formats.is_empty() {
            return;
        }
        let exts: Vec<String> = self.files.iter().map(|f| vf_core::sniff::ext_or_kind(f)).collect();
        let current = self.cfg.formats[self.format].ext;
        if exts.iter().all(|e| same(e, current))
            && let Some(i) = self.cfg.same_type.or_else(|| self.cfg.formats.iter().position(|f| !same(f.ext, current)))
        {
            self.format = i;
        }
    }

    fn start(&mut self) {
        let files = self.files.clone();
        self.run(files, false);
    }

    /// Converts `files`; `again` is the second try of the files that needed a password: the log of the first run
    /// stays, and the password is forgotten once handed to the job.
    fn run(&mut self, files: Vec<PathBuf>, again: bool) {
        let Some(cli) = self.cli.clone() else { return };
        if files.is_empty() {
            self.notice = Some((t("ui.nothing_title"), t("app.nothing_text")));
            return;
        }
        if !self.beside && self.out_dir.trim().is_empty() {
            self.notice = Some((t("ui.dest_title"), t("ui.dest_text")));
            return;
        }
        let specs: Vec<Spec> = (0..self.cfg.formats.len().max(1)).map(|i| self.spec_for(i, &cli)).collect();
        let dest = if self.beside { Destination::Beside } else { Destination::Folder(PathBuf::from(self.out_dir.trim())) };
        let (tx, rx) = mpsc::channel();
        self.cancel.store(false, Ordering::Relaxed);
        self.rx = Some(rx);
        self.running = true;
        self.progress = (0, files.len());
        if !again {
            self.log.clear();
        }
        let runner = self.cfg.runner;
        let items = files
            .iter()
            .map(|src| {
                let label = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let spec = specs[self.format_of(src).min(specs.len() - 1)].clone();
                let (out_dir, source) = (job::out_dir_for(&dest, src), src.clone());
                let run: job::Task = match runner {
                    None => Box::new(move |note| vf_core::sniff::with_extension(&source, |s| job::convert_one_noted(&spec, s, &out_dir, note))),
                    Some(run) => Box::new(move |_| vf_core::sniff::with_extension(&source, |s| run(&spec, s, &out_dir))),
                };
                job::Item { label, source: src.clone(), run }
            })
            .collect();
        job::spawn_tasks(items, tx, self.cancel.clone());
        if again {
            self.password.clear();
        }
    }

    /// The format `src` goes to: its own if one was picked for it, else the one for all.
    fn format_of(&self, src: &std::path::Path) -> usize {
        self.per_file.get(src).copied().filter(|i| *i < self.cfg.formats.len()).unwrap_or(self.format)
    }

    /// What the engine gets for the format at `index` (any index when the app has one output type).
    fn spec_for(&self, index: usize, cli: &std::path::Path) -> Spec {
        let mut extra_args: Vec<String> = self.cfg.options.iter().zip(&self.options).filter(|(_, on)| **on).map(|(d, _)| d.arg.to_owned()).collect();
        let out_ext = self.cfg.formats.get(index).map_or(self.cfg.out_ext, |f| f.ext);
        if let Some(f) = self.cfg.formats.get(index) {
            extra_args.extend(f.args.iter().map(|a| (*a).to_owned()));
        }
        if let Some(q) = &self.cfg.quality
            && q.exts.contains(&out_ext)
        {
            extra_args.extend([q.arg.to_owned(), self.quality.to_string()]);
        }
        if let Some(arg) = self.cfg.quality.as_ref().and_then(|q| q.max_side_arg)
            && self.limit_side
        {
            extra_args.extend([arg.to_owned(), self.max_side.to_string()]);
        }
        let mut env = Vec::new();
        if let Some(var) = self.cfg.password_env
            && !self.password.is_empty()
        {
            // Through the environment: a password on the command line is readable by other processes.
            env.push((var.to_owned(), self.password.clone()));
        }
        Spec { cli: cli.to_path_buf(), out_ext: out_ext.to_owned(), extra_args, env }
    }

    fn poll(&mut self) {
        let Some(rx) = &self.rx else { return };
        let finished = drain(rx, &mut self.log, &mut self.progress);
        if let Some(all) = finished {
            self.running = false;
            self.rx = None;
            finish(&all, &mut self.log, self.open_when_done);
            if let Some(is_password) = self.cfg.ask_password {
                let mut files = Vec::new();
                let mut wrong = false;
                for o in &all {
                    if let Err(msg) = &o.result
                        && let Some(w) = is_password(msg)
                    {
                        files.push(o.source.clone());
                        wrong |= w;
                    }
                }
                if !files.is_empty() {
                    self.asking = Some(Asking { files, wrong, text: String::new() });
                }
            }
        }
    }
}

/// Moves the worker's events into the log; returns the outcomes once it has finished.
pub fn drain(rx: &mpsc::Receiver<Event>, log: &mut Vec<(String, Kind)>, progress: &mut (usize, usize)) -> Option<Vec<Outcome>> {
    let mut finished = None;
    while let Ok(ev) = rx.try_recv() {
        match ev {
            Event::Start { index, total, name } => log.push((format!("[{}/{}] {name} …", index + 1, total), Kind::Plain)),
            Event::Done { index, outcome } => {
                progress.0 = index + 1;
                match outcome.result {
                    Ok(out) => log.push((format!("    OK → {}", out.display()), Kind::Good)),
                    Err(msg) => log.push((tf("ui.line_error", &[("msg", &vf_core::trouble::explain(&outcome.source, &msg))]), Kind::Bad)),
                }
            }
            Event::Note(msg) => log.push((tf("ui.line_note", &[("msg", &msg)]), Kind::Plain)),
            Event::Cancelled => log.push((t("ui.cancelled"), Kind::Plain)),
            Event::Finished(all) => finished = Some(all),
        }
    }
    finished
}

/// The closing line of a run, and the output folder opened if asked.
pub fn finish(all: &[Outcome], log: &mut Vec<(String, Kind)>, open_folder: bool) {
    let ok: Vec<&Outcome> = all.iter().filter(|o| o.result.is_ok()).collect();
    let bad = all.len() - ok.len();
    let line = tf("ui.finished", &[("ok", &ok.len().to_string()), ("bad", &bad.to_string())]);
    let cancelled = log.last().is_some_and(|(l, _)| *l == t("ui.cancelled"));
    log.push((line, if bad > 0 { Kind::Bad } else if cancelled { Kind::Plain } else { Kind::Good }));
    if open_folder
        && let Some(Ok(path)) = ok.last().map(|o| &o.result)
        && let Some(dir) = if path.is_dir() { Some(path.as_path()) } else { path.parent() }
    {
        vf_core::platform::open_folder(dir);
    }
}

pub fn documents_dir() -> String {
    std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Documents").to_string_lossy().into_owned()).unwrap_or_default()
}

/// A modal-looking notice window; returns false once dismissed.
pub fn notice_window(ctx: &egui::Context, notice: &mut Option<(String, String)>) {
    if let Some((title, text)) = notice.clone() {
        let mut open = true;
        let mut ok = false;
        egui::Window::new(title).collapsible(false).resizable(false).open(&mut open).anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0)).show(ctx, |ui| {
            ui.label(text);
            ui.add_space(8.0);
            ok = button(ui, "OK").clicked();
        });
        if !open || ok {
            *notice = None;
        }
    }
}

/// Files dropped on the window.
pub fn dropped_files(ctx: &egui::Context) -> Vec<PathBuf> {
    ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).filter(|p| !p.as_os_str().is_empty()).collect())
}

/// While files are dragged over the window, veils it and says where to let go, so the drop is not a leap of faith.
pub fn drop_overlay(ctx: &egui::Context, tk: &Tokens) {
    if ctx.input(|i| i.raw.hovered_files.is_empty()) {
        return;
    }
    let rect = ctx.content_rect();
    let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("drop-veil")));
    painter.rect_filled(rect, 0.0, tk.bg.gamma_multiply(0.86));
    painter.rect_stroke(rect.shrink(10.0), 0.0, egui::Stroke::new(2.0, tk.accent), egui::StrokeKind::Inside);
    painter.text(rect.center(), Align2::CENTER_CENTER, t("ui.drop_here"), crate::theme::strong(16.0), tk.ink_strong);
}

/// After files were dropped: if the list did not grow, say so instead of leaving the window as it was.
pub fn drop_feedback(dropped: &[PathBuf], before: usize, after: usize, notice: &mut Option<(String, String)>) {
    if !dropped.is_empty() && after == before {
        *notice = Some((t("ui.drop_none_title"), t("ui.drop_none_text")));
    }
}

impl eframe::App for ConverterApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        frame_drawn();
        fit_to_screen(ui.ctx());
        let ctx = ui.ctx().clone();
        let tk = Tokens::get(&ctx);
        self.poll();
        if self.running {
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        let dropped = dropped_files(&ctx);
        if !dropped.is_empty() {
            let before = self.files.len();
            self.add(&dropped);
            drop_feedback(&dropped, before, self.files.len(), &mut self.notice);
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(tk.bg)).show(ui, |ui| {
            widgets::header(ui, &tk, &self.icon, self.cfg.title);
            egui::Panel::bottom("actions")
                .resizable(false)
                .show_separator_line(true)
                .frame(egui::Frame::new().fill(tk.bg).inner_margin(egui::Margin { left: PAD as i8, right: PAD as i8, top: 14, bottom: 16 }))
                .show(ui, |ui| self.actions(ui, &tk));
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                egui::Frame::new().inner_margin(egui::Margin::symmetric(PAD as i8, 0)).show(ui, |ui| self.body(ui, &tk));
            });
        });
        drop_overlay(&ctx, &tk);
        notice_window(&ctx, &mut self.notice);
        self.password_window(&ctx, &tk);
    }
}

impl ConverterApp {
    /// Asks for the password of the files that stopped on it, and converts them again with it.
    fn password_window(&mut self, ctx: &egui::Context, tk: &Tokens) {
        let Some(asking) = &mut self.asking else { return };
        if self.running || self.notice.is_some() {
            return;
        }
        let mut names: Vec<String> = asking.files.iter().take(3).map(|f| f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()).collect();
        if asking.files.len() > 3 {
            names.push("…".to_owned());
        }
        let text = tf(if asking.wrong { "ui.password_wrong" } else { "ui.password_text" }, &[("files", &names.join(", "))]);
        let (mut go, mut skip) = (false, false);
        let mut open = true;
        egui::Window::new(t("ui.password_title"))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_max_width(360.0);
                ui.label(text);
                ui.add_space(8.0);
                let field = ui.add(egui::TextEdit::singleline(&mut asking.text).password(true).desired_width(f32::INFINITY));
                // Read Enter before taking the focus back: lost_focus() is checked live, so refocusing first hides it.
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if !enter && !field.has_focus() && !ui.ctx().memory(|m| m.focused().is_some()) {
                    field.request_focus();
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    go = widgets::primary(ui, tk, &t("ui.password_go"), !asking.text.is_empty()).clicked() || (enter && !asking.text.is_empty());
                    skip = button(ui, &t("ui.password_skip")).clicked();
                });
            });
        if go {
            let Asking { files, text, .. } = self.asking.take().expect("asking");
            self.password = text;
            self.run(files, true);
        } else if skip || !open {
            self.asking = None;
        }
    }

    /// While files are selected in the list, a second menu sends just those to another format; "same as the others"
    /// takes the choice back. A file with its own format shows it in the list.
    fn format_for_selected(&mut self, ui: &mut egui::Ui) {
        let chosen: Vec<PathBuf> = self.selected.iter().filter_map(|i| self.files.get(*i).cloned()).collect();
        if chosen.is_empty() || self.cfg.formats.len() < 2 {
            return;
        }
        // what the menu shows: the selection's own format if they all share one, else "same as the others"
        let own: BTreeSet<Option<usize>> = chosen.iter().map(|f| self.per_file.get(f).copied()).collect();
        let current = if own.len() == 1 { own.into_iter().next().flatten() } else { None };
        let mut pick = current;
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let key = if chosen.len() == 1 { "ui.format_selected_one" } else { "ui.format_selected_many" };
            ui.label(tf(key, &[("n", &chosen.len().to_string())]));
            let shown = current.map_or_else(|| t("ui.format_same"), |i| vf_core::routes::shown_label(self.cfg.formats[i].label));
            egui::ComboBox::from_id_salt("out-format-selected").selected_text(shown).width(220.0).show_ui(ui, |ui| {
                ui.selectable_value(&mut pick, None, t("ui.format_same"));
                for (i, f) in self.cfg.formats.iter().enumerate() {
                    ui.selectable_value(&mut pick, Some(i), vf_core::routes::shown_label(f.label));
                }
            });
        });
        if pick != current {
            for f in chosen {
                match pick {
                    Some(i) => self.per_file.insert(f, i),
                    None => self.per_file.remove(&f),
                };
            }
        }
    }

    fn body(&mut self, ui: &mut egui::Ui, tk: &Tokens) {
        section(ui, tk, &t("ui.files_title"));
        ui.label(RichText::new(t("app.list_label")).size(12.0).color(tk.muted));
        ui.add_space(6.0);
        let tags: Vec<Option<String>> = self
            .files
            .iter()
            .map(|f| self.per_file.get(f).and_then(|i| self.cfg.formats.get(*i)).map(|d| vf_core::routes::shown_label(d.label)))
            .collect();
        widgets::file_list_tagged(ui, tk, &self.files, &mut self.selected, &tags);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if button(ui, &t("ui.add_files")).clicked() {
                let exts: Vec<&str> = self.cfg.exts.to_vec();
                if let Some(picked) = rfd::FileDialog::new().set_title(t("app.pick_files")).add_filter(t("app.filetype"), &exts).pick_files() {
                    let before = self.files.len();
                    self.add(&picked);
                    // picked with the dialog and refused all the same: say so, as for a drop
                    drop_feedback(&picked, before, self.files.len(), &mut self.notice);
                }
            }
            if button(ui, &t("ui.add_folder")).clicked()
                && let Some(dir) = rfd::FileDialog::new().set_title(t("app.pick_folder")).pick_folder()
            {
                let before = self.files.len();
                self.add(std::slice::from_ref(&dir));
                drop_feedback(&[dir], before, self.files.len(), &mut self.notice);
            }
            if button(ui, &t("ui.remove")).clicked() {
                widgets::remove_selected(&mut self.files, &mut self.selected);
            }
            if button(ui, &t("ui.clear")).clicked() {
                self.files.clear();
                self.selected.clear();
                self.per_file.clear();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let key = if self.files.len() == 1 { "ui.count_one" } else { "ui.count_many" };
                ui.label(RichText::new(tf(key, &[("n", &self.files.len().to_string())])).font(egui::FontId::proportional(12.5)).color(tk.muted));
            });
        });

        if !self.cfg.formats.is_empty() {
            section(ui, tk, &t("ui.convert_to"));
            egui::ComboBox::from_id_salt("out-format")
                .selected_text(vf_core::routes::shown_label(self.cfg.formats[self.format].label))
                .width(260.0)
                .show_ui(ui, |ui| {
                    for (i, f) in self.cfg.formats.iter().enumerate() {
                        if ui.selectable_value(&mut self.format, i, vf_core::routes::shown_label(f.label)).clicked() {
                            self.format_chosen = true;
                        }
                    }
                });
            self.format_for_selected(ui);
            let mut used: BTreeSet<usize> = self.files.iter().map(|f| self.format_of(f)).collect();
            used.insert(self.format);
            if let Some(q) = &self.cfg.quality
                && used.iter().any(|i| q.exts.contains(&self.cfg.formats[*i].ext))
            {
                ui.add_space(6.0);
                ui.add(egui::Slider::new(&mut self.quality, 1..=100).text(t("ui.quality")));
            }
            if self.cfg.quality.as_ref().is_some_and(|q| q.max_side_arg.is_some()) {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.limit_side, t("ui.max_side"));
                    ui.add_enabled(self.limit_side, egui::DragValue::new(&mut self.max_side).range(16..=30000).speed(10.0));
                });
            }
        }
        section(ui, tk, &t("ui.options"));
        for (def, on) in self.cfg.options.iter().zip(self.options.iter_mut()) {
            ui.checkbox(on, t(def.label_key));
        }
        ui.checkbox(&mut self.recursive, t("ui.opt_recursive"));
        if self.cfg.password_env.is_some() && self.cfg.ask_password.is_none() {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(t("app.password"));
                ui.add(egui::TextEdit::singleline(&mut self.password).password(true).desired_width(200.0));
            });
        }

        destination(ui, tk, &mut self.beside, &mut self.out_dir);

        ui.add_space(PAD);
    }

    /// The Convert button, the progress and the log: in a bar along the bottom of the window, always in view
    /// whatever the height of the screen (on a 1280x800 laptop they used to sit below the fold).
    fn actions(&mut self, ui: &mut egui::Ui, tk: &Tokens) {
        // the log above, the buttons always at the bottom: they must not move when a run starts and the log
        // appears (a click aimed at Cancel would land on nothing)
        if !self.log.is_empty() || self.running {
            widgets::log_view(ui, tk, &self.log);
            ui.add_space(10.0);
        }
        widgets::progress(ui, self.progress.0, self.progress.1);
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if widgets::primary(ui, tk, &t("app.convert"), !self.running && self.cli.is_some()).clicked() {
                self.start();
            }
            if ui.add_enabled(self.running, egui::Button::new(RichText::new(t("ui.cancel")).font(egui::FontId::proportional(13.0)))).clicked() {
                self.cancel.store(true, Ordering::Relaxed);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.checkbox(&mut self.open_when_done, t("ui.open_when_done"));
            });
        });
    }
}

/// "Where to save": next to each file, or in a chosen folder.
pub fn destination(ui: &mut egui::Ui, tk: &Tokens, beside: &mut bool, out_dir: &mut String) {
    section(ui, tk, &t("ui.save_where"));
    ui.radio_value(beside, true, t("ui.save_beside"));
    ui.horizontal(|ui| {
        ui.radio_value(beside, false, t("ui.save_in"));
        ui.add_enabled_ui(!*beside, |ui| {
            let browse_w = 96.0;
            ui.add(egui::TextEdit::singleline(out_dir).desired_width((ui.available_width() - browse_w - 16.0).max(80.0)));
            if button(ui, &t("ui.browse")).clicked()
                && let Some(dir) = rfd::FileDialog::new().set_title(t("ui.dlg_dest")).pick_folder()
            {
                *out_dir = dir.to_string_lossy().into_owned();
            }
        });
    });
}

/// Once, as soon as the system tells the screen's size: a window taller than the screen (the hub asks for 820
/// px, the apps for 860, and many laptops are 768 or 800 px high) is made shorter, so its bottom (the Convert bar,
/// the hub's footer) is not under the edge of the screen or the taskbar. 110 px stay for the title bar and a
/// panel. Call it at the start of every frame; it does nothing after the first fit.
pub fn fit_to_screen(ctx: &egui::Context) {
    use std::sync::atomic::{AtomicBool, Ordering};
    static DONE: AtomicBool = AtomicBool::new(false);
    if DONE.load(Ordering::Relaxed) {
        return;
    }
    let (monitor, inner, outer) = ctx.input(|i| (i.viewport().monitor_size, i.viewport().inner_rect, i.viewport().outer_rect));
    let (Some(monitor), Some(inner)) = (monitor, inner) else { return };
    DONE.store(true, Ordering::Relaxed);
    let max_h = (monitor.y - 110.0).max(480.0);
    let max_w = (monitor.x - 40.0).max(640.0);
    // a bottom edge in the last 48 px is under a taskbar or a panel
    let low = outer.is_some_and(|o| o.bottom() > monitor.y - 48.0);
    if inner.height() > max_h || inner.width() > max_w || low || !cfg!(windows) {
        let size = egui::vec2(inner.width().min(max_w), inner.height().min(max_h));
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        // and back inside the screen, below where a top panel would be
        let pos = egui::pos2(((monitor.x - size.x) / 2.0).max(0.0), ((monitor.y - size.y) / 2.0 - 20.0).max(40.0));
        ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
    }
}

/// The window icon from the 256x256 RGBA picture. Under X11 a 256x256 icon is 65,538 numbers, a request over the
/// 256 KB an X server takes without extensions: the server refuses it, winit ignores the error, and the window has
/// no icon at all (docks then show a blurry guess). So on Linux it is halved to 128x128 (16,386 numbers), each
/// pixel the alpha-weighted mean of four. Windows keeps 256.
pub fn window_icon(rgba_256: &[u8]) -> egui::IconData {
    if cfg!(windows) || rgba_256.len() != 256 * 256 * 4 {
        return egui::IconData { rgba: rgba_256.to_vec(), width: 256, height: 256 };
    }
    egui::IconData { rgba: window_icon_128(rgba_256), width: 128, height: 128 }
}

/// A 256x256 RGBA picture halved to 128x128, each pixel the alpha-weighted mean of four.
pub fn window_icon_128(rgba_256: &[u8]) -> Vec<u8> {
    if rgba_256.len() != 256 * 256 * 4 {
        return vec![0; 128 * 128 * 4];
    }
    let mut out = Vec::with_capacity(128 * 128 * 4);
    for y in 0..128 {
        for x in 0..128 {
            let (mut rgb, mut alpha) = ([0u32; 3], 0u32);
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                let i = ((2 * y + dy) * 256 + 2 * x + dx) * 4;
                let a = u32::from(rgba_256[i + 3]);
                for c in 0..3 {
                    rgb[c] += u32::from(rgba_256[i + c]) * a;
                }
                alpha += a;
            }
            for c in rgb {
                out.push(if alpha == 0 { 0 } else { (c / alpha) as u8 });
            }
            out.push((alpha / 4) as u8);
        }
    }
    out
}

/// How the windows are drawn. On Windows only Direct3D 12, not Vulkan: wgpu's default also loads the Vulkan driver,
/// and Intel's (igvk64.dll 31.0.101.2135, UHD 620, seen on a Dell Latitude 5500 on 11/11/2026) crashes in it before
/// the first frame, so the program "did not start". Direct3D 12 is on every Windows 10 and 11, with Microsoft's
/// software renderer when there is no usable GPU. `WGPU_BACKEND` still overrides it, for tests.
///
/// A driver can still crash in Direct3D 12 the way Intel's did in Vulkan: an access violation inside the driver, which
/// no Rust code can catch. So each start says which way it tries, in a small file, and the first frame drawn says it
/// worked; a start that finds its last try never drew a frame takes the other way (OpenGL), and a program that
/// "does not start" starts the next time on its own. See [`pick_backend`].
pub fn wgpu_config() -> eframe::egui_wgpu::WgpuConfiguration {
    let mut config = eframe::egui_wgpu::WgpuConfiguration::default();
    if cfg!(windows)
        && std::env::var_os("WGPU_BACKEND").is_none()
        && let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut config.wgpu_setup
    {
        let record = graphics_record();
        let last = record.as_deref().and_then(|p| std::fs::read_to_string(p).ok());
        let backend = pick_backend(last.as_deref());
        if let Some(p) = &record {
            let _ = std::fs::create_dir_all(p.parent().unwrap_or(p));
            let _ = std::fs::write(p, format!("trying {}\n", backend.name()));
        }
        let _ = GRAPHICS.set((record, backend));
        setup.instance_descriptor.backends = match backend {
            Backend::Dx12 => eframe::wgpu::Backends::DX12,
            Backend::Gl => eframe::wgpu::Backends::GL,
        };
    }
    config
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Backend {
    Dx12,
    Gl,
}

impl Backend {
    fn name(self) -> &'static str {
        match self {
            Backend::Dx12 => "dx12",
            Backend::Gl => "gl",
        }
    }
    fn other(self) -> Self {
        match self {
            Backend::Dx12 => Backend::Gl,
            Backend::Gl => Backend::Dx12,
        }
    }
}

/// The way to draw, from what the last start of this program wrote: `ok <way>` keeps it, `trying <way>` (it never
/// drew a frame: the driver crashed) takes the other one. Nothing or anything else: Direct3D 12.
fn pick_backend(last: Option<&str>) -> Backend {
    let parse = |w: &str| match w.trim() {
        "dx12" => Some(Backend::Dx12),
        "gl" => Some(Backend::Gl),
        _ => None,
    };
    let line = last.unwrap_or("").trim();
    if let Some(w) = line.strip_prefix("ok ").and_then(parse) {
        w
    } else if let Some(w) = line.strip_prefix("trying ").and_then(parse) {
        w.other()
    } else {
        Backend::Dx12
    }
}

/// `graphics-<program>.txt` in SwapCraft's settings folder: one per program, as the hub and each app start apart.
fn graphics_record() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let stem = exe.file_stem()?.to_string_lossy().to_lowercase();
    Some(vf_core::platform::data_dir()?.join(format!("graphics-{stem}.txt")))
}

static GRAPHICS: std::sync::OnceLock<(Option<PathBuf>, Backend)> = std::sync::OnceLock::new();
static DRAWN: AtomicBool = AtomicBool::new(false);

/// Call from the window's `ui`: the first time, records that the way chosen by [`wgpu_config`] works.
pub fn frame_drawn() {
    if DRAWN.swap(true, Ordering::Relaxed) {
        return;
    }
    if let Some((Some(record), backend)) = GRAPHICS.get() {
        let _ = std::fs::write(record, format!("ok {}\n", backend.name()));
    }
}

#[cfg(test)]
mod graphics_tests {
    use super::{Backend, pick_backend};

    #[test]
    fn a_start_that_never_drew_a_frame_makes_the_next_one_take_the_other_way() {
        assert_eq!(pick_backend(None), Backend::Dx12, "first start");
        assert_eq!(pick_backend(Some("ok dx12\n")), Backend::Dx12);
        assert_eq!(pick_backend(Some("trying dx12\n")), Backend::Gl, "Direct3D 12 crashed in the driver");
        assert_eq!(pick_backend(Some("ok gl\n")), Backend::Gl, "OpenGL worked: it stays");
        assert_eq!(pick_backend(Some("trying gl\n")), Backend::Dx12, "both crashed: back to the first, the next start tries again");
        assert_eq!(pick_backend(Some("garbage")), Backend::Dx12);
    }
}

/// The native window options shared by the apps.
pub fn native_options(title: &str, icon_256: &[u8], size: [f32; 2]) -> eframe::NativeOptions {
    eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(size)
            .with_min_inner_size([640.0, 600.0])
            .with_title(title)
            .with_drag_and_drop(true)
            .with_icon(window_icon(icon_256)),
        wgpu_options: wgpu_config(),
        // centred, not where Windows cascades new windows (26 px lower each start, until the bottom is under the taskbar)
        centered: true,
        ..Default::default()
    }
}

/// Opens the app's window. Files named on the command line (dragged onto the exe) are loaded first.
pub fn run(cfg: &'static Config) -> eframe::Result {
    i18n::init(&[SHELL_CATALOG, cfg.catalog]);
    let initial: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).filter(|p| p.exists()).collect();
    eframe::run_native(
        cfg.title,
        native_options(cfg.title, cfg.icon_256, [820.0, 860.0]),
        Box::new(move |cc| Ok(Box::new(ConverterApp::new(cc, cfg, initial)))),
    )
}
