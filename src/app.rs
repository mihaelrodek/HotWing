//! Main window: menus, tool bars, views, status bar.

use crate::i18n::{tr, trd};
use crate::config::Settings;
use crate::cut::{CutOptions, CutResult, Trajectory};
use crate::model::{LeCut, Project, TeCut};
use crate::icons::{self, Icon};
use crate::views::{self, ViewFlags};
use egui::{Color32, RichText};
use std::path::PathBuf;

// the modern shell (tool bars, status bar, central area); a child module so it can use
// the private parts of the main window
#[path = "app_modern.rs"]
mod app_modern;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    Profile,
    Wing,
    /// both windows, wing above profile (the original's tiled layout)
    Tile,
}

pub struct Screenshot {
    pub path: PathBuf,
    pub frames: u32,
    pub requested: bool,
}

#[derive(Default)]
pub struct Dialogs {
    pub panel: Option<crate::model::Panel>,
    pub spars: Option<(Vec<crate::model::Spar>, usize)>,
    pub xle: Option<(crate::model::XLe, crate::model::XLe)>,
    pub comments: Option<String>,
    pub split: Option<f64>,
    pub ellipse: Option<crate::dialogs::EllipseState>,
    pub table_mgt: Option<crate::dialogs::TableMgt>,
    pub table_cfg: Option<crate::config::Table>,
    pub foam_mgt: Option<crate::dialogs::FoamMgt>,
    pub timer: bool,
    pub zero: Option<crate::dialogs::ZeroAxis>,
    pub files: Option<Settings>,
    pub cut: Option<crate::dialogs::PanelCutState>,
    pub foam_cut: Option<crate::dialogs::FoamCutState>,
    pub shaping: Option<crate::dialogs::ShapingState>,
    pub spar_cut: Option<crate::dialogs::SparCutState>,
    pub cleaning: Option<crate::dialogs::CleaningState>,
    pub test_cut: Option<crate::dialogs::TestCutState>,
    pub preview: Option<crate::dialogs::PreviewState>,
    pub about: bool,
    pub help: bool,
    pub align: Option<crate::dialogs::AlignState>,
    pub message: Option<(String, String)>,
    pub export_gcode: Option<(Trajectory, crate::cut::GcodeOptions)>,
    pub airfoils: Option<crate::airfoils::State>,
    pub delta: Option<crate::delta::State>,
    pub lightening: Option<crate::lightening::State>,
    pub mass: Option<crate::mass::State>,
}

pub struct HotWingApp {
    pub project: Project,
    pub path: Option<PathBuf>,
    pub dirty: bool,
    pub settings: Settings,
    pub view: View,
    /// the window that has the focus when both are shown
    pub active: View,
    pub show_toolbar: bool,
    pub show_profile_bar: bool,
    pub show_panel_bar: bool,
    pub show_status: bool,
    pub show_inch: bool,
    pub inch: f64,
    pub flags: ViewFlags,
    pub zoom_profile: f32,
    pub zoom_wing: f32,
    pub dlg: Dialogs,
    pub hint: String,
    pub last_cut: Option<CutResult>,
    pub cut_opts: CutOptions,
    /// values of the last opened .cnc file that the project model does not hold
    pub cnc_extra: Option<(Vec<crate::cnc::PanelCut>, crate::cnc::DocCut)>,
    pub screenshot: Option<Screenshot>,
    pub untitled: usize,
    /// the search for a newer version, and what became of it
    pub updater: crate::update::Updater,
    /// the user asked for an update check and has not seen its answer yet
    pub update_asked: bool,
    /// the welcome card and the tour of the window
    pub onboarding: crate::onboarding::Onboarding,
}

impl HotWingApp {
    pub fn new(cc: &eframe::CreationContext<'_>, screenshot: Option<PathBuf>, open: Option<PathBuf>) -> Self {
        cc.egui_ctx.set_theme(egui::Theme::Light);
        let mut settings = if screenshot.is_some() { Settings::default() } else { Settings::load() };
        if let Some(l) = crate::i18n::Lang::from_code(&std::env::var("HOTWING_LANG").unwrap_or_default()) {
            settings.language = l;
        }
        crate::i18n::set_lang(settings.language);
        match std::env::var("HOTWING_UI").unwrap_or_default().as_str() {
            "classic" => settings.ui_mode = crate::theme::UiMode::Classic,
            "modern" => settings.ui_mode = crate::theme::UiMode::Modern,
            "modern-dark" => {
                settings.ui_mode = crate::theme::UiMode::Modern;
                settings.modern_dark = true;
            }
            "modern-light" => {
                settings.ui_mode = crate::theme::UiMode::Modern;
                settings.modern_dark = false;
            }
            _ => {}
        }
        // fonts (the "serif" families of the drawings too) and the style are set by `apply`
        crate::theme::set_dark_variant(settings.modern_dark);
        crate::theme::apply(&cc.egui_ctx, settings.ui_mode);
        let mut app = HotWingApp {
            project: Project::default(),
            path: None,
            dirty: false,
            settings,
            view: View::Tile,
            active: View::Profile,
            show_toolbar: true,
            show_profile_bar: true,
            show_panel_bar: true,
            show_status: true,
            show_inch: false,
            inch: 0.0,
            flags: ViewFlags {
                numbers_orig: false,
                numbers_cut: false,
                superposed: false,
                no_sweep: false,
                legends: true,
                le_on_top: true,
                full_wing: false,
                interval: 5,
            },
            zoom_profile: 0.0,
            zoom_wing: 0.0,
            dlg: Dialogs::default(),
            hint: tr("Ready").into(),
            last_cut: None,
            cut_opts: CutOptions::default(),
            cnc_extra: None,
            screenshot: screenshot.map(|p| Screenshot { path: p, frames: 0, requested: false }),
            untitled: 1,
            updater: crate::update::Updater::default(),
            update_asked: false,
            onboarding: crate::onboarding::Onboarding::default(),
        };
        // first start: the welcome card (never while a picture of the window is taken)
        if app.screenshot.is_none() && !app.settings.onboarding_done {
            app.onboarding.start(true);
        }
        // a newer version: never while a picture of the window is taken, never for a build folder
        // (unless `HOTWING_UPDATE_FROM` asks for a try)
        if app.screenshot.is_none() && app.settings.auto_update && (!crate::update::is_dev_build() || std::env::var("HOTWING_UPDATE_FROM").is_ok()) {
            app.updater.start(cc.egui_ctx.clone());
        }
        if let Some(p) = open {
            app.open_path(p);
        }
        // `--dialog <name>` opens one window at start (used for screenshots of the dialogs)
        match std::env::var("HOTWING_DIALOG").unwrap_or_default().as_str() {
            "cut" => {
                if let Some(f) = app.settings.table().foams.first() {
                    app.project.foam = f.name.clone();
                }
                app.open_cut();
            }
            "panel" => app.dlg.panel = Some(app.project.panel().clone()),
            "table" => app.dlg.table_cfg = Some(app.settings.table().clone()),
            "foam" => app.dlg.foam_mgt = Some(crate::dialogs::FoamMgt::new(&app.settings)),
            "spars" => app.dlg.spars = Some((app.project.panel().spars.clone(), 0)),
            "ellipse" => app.dlg.ellipse = Some(crate::dialogs::EllipseState::new(app.project.panel())),
            "about" => app.dlg.about = true,
            "updates" => {
                app.updater.check_now(cc.egui_ctx.clone());
                app.update_asked = true;
            }
            "airfoils" => app.dlg.airfoils = Some(crate::airfoils::State::new(&app)),
            "delta" => app.dlg.delta = Some(crate::delta::State::new(&app)),
            "lightening" => app.dlg.lightening = Some(crate::lightening::State::new(&app)),
            "mass" => app.dlg.mass = Some(crate::mass::State::new(&app)),
            "welcome" => app.onboarding.start(true),
            // "tour1" .. "tour9": a step of the tour
            d if d.starts_with("tour") => {
                let n = d[4..].parse::<usize>().unwrap_or(1).clamp(1, crate::onboarding::STEPS.len());
                app.onboarding.stage = crate::onboarding::Stage::Tour(n - 1);
            }
            "wing" => app.view = View::Wing,
            "profile" => app.view = View::Profile,
            "preview" => {
                if let Some(f) = app.settings.table().foams.first() {
                    app.project.foam = f.name.clone();
                }
                app.open_cut();
                if let Some(r) = app.dlg.cut.take().and_then(|c| c.result) {
                    let mut p = crate::dialogs::PreviewState::new(r.traj, tr("Panel 1 cut").into());
                    p.t = p.traj.total_time() * 0.4;
                    app.dlg.preview = Some(p);
                }
            }
            _ => {}
        }
        app
    }

    pub fn doc_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| format!("{}{}", tr("Cutting"), self.untitled))
    }

    pub fn title(&self) -> String {
        format!("{}{} - HotWing", self.doc_name(), if self.dirty { "*" } else { "" })
    }

    pub fn info(&mut self, title: &str, text: impl Into<String>) {
        self.dlg.message = Some((tr(title).to_string(), trd(&text.into())));
    }

    /// The answer to "Check for updates", as a message window, once the check has ended.
    fn update_answer(&mut self) {
        if !self.update_asked {
            return;
        }
        use crate::update::State;
        let text = match self.updater.state() {
            State::Idle | State::Checking | State::Downloading(_) => return,
            State::UpToDate(v) => format!("HotWing is up to date (version {v})"),
            State::Failed => "The update check failed: GitHub could not be reached".to_string(),
            State::Installed(v) => format!("Version {v} installed: restart to use it"),
            State::Available(v) => format!("Version {v} is available"),
        };
        self.update_asked = false;
        self.info("Check for updates", text);
    }

    pub fn foam(&self) -> Option<&crate::config::Foam> {
        self.settings.table().foams.iter().find(|f| f.name == self.project.foam)
    }

    // ------------------------------------------------------------ files
    pub fn new_project(&mut self) {
        self.project = Project::default();
        self.path = None;
        self.dirty = false;
        self.untitled += 1;
        self.last_cut = None;
        self.cnc_extra = None;
    }

    pub fn open_dialog(&mut self) {
        let mut d = rfd::FileDialog::new()
            .add_filter(tr("HotWing projects (*.hotwing)"), &["hotwing", "gmfc"])
            .add_filter(tr("Old GMFC projects (*.cnc)"), &["cnc"])
            .add_filter(tr("All Files"), &["*"]);
        if std::path::Path::new(&self.settings.project_dir).is_dir() {
            d = d.set_directory(&self.settings.project_dir);
        }
        if let Some(p) = d.pick_file() {
            self.open_path(p);
        }
    }

    pub fn open_path(&mut self, p: PathBuf) {
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if ext == "cnc" {
            // project of the original program (binary)
            match std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| crate::cnc::read(&b)) {
                Ok(doc) => {
                    if let Some(c) = doc.panel_cut.first() {
                        cnc_to_cut_opts(c, &doc.doc_cut, &mut self.cut_opts);
                    }
                    self.project = doc.project;
                    self.cnc_extra = Some((doc.panel_cut, doc.doc_cut));
                    self.push_recent(&p);
                    self.path = Some(p);
                    self.dirty = false;
                    self.last_cut = None;
                }
                Err(_) => self.info(tr("HotWing"), tr("Invalid project file")),
            }
            return;
        }
        match std::fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str::<Project>(&s).ok()) {
            Some(mut pr) => {
                for panel in pr.panels.iter_mut() {
                    panel.sync();
                }
                if pr.panels.is_empty() {
                    pr.panels.push(Default::default());
                }
                self.project = pr;
                self.cnc_extra = None;
                self.push_recent(&p);
                self.path = Some(p);
                self.dirty = false;
                self.last_cut = None;
            }
            None => {
                if ext == "dat" || ext == "cor" {
                    self.info(tr("HotWing"), tr("Invalid project format. Do not mix up profil files (.dat) with project files (.cnc). To change a profile, use Project / Root profile."));
                } else {
                    self.info(tr("HotWing"), tr("Invalid project file"));
                }
            }
        }
    }

    fn push_recent(&mut self, p: &std::path::Path) {
        let s = p.to_string_lossy().to_string();
        self.settings.recent.retain(|r| r != &s);
        self.settings.recent.insert(0, s);
        self.settings.recent.truncate(8);
        let _ = self.settings.save();
    }

    pub fn save(&mut self, save_as: bool) {
        let path = if save_as || self.path.is_none() {
            let mut d = rfd::FileDialog::new()
                .add_filter(tr("HotWing projects (*.hotwing)"), &["hotwing", "gmfc"])
                .add_filter(tr("Old GMFC projects (*.cnc)"), &["cnc"])
                .set_file_name("project.hotwing");
            if std::path::Path::new(&self.settings.project_dir).is_dir() {
                d = d.set_directory(&self.settings.project_dir);
            }
            d.save_file()
        } else {
            self.path.clone()
        };
        if let Some(p) = path {
            let is_cnc = p.extension().map(|e| e.to_string_lossy().to_lowercase() == "cnc").unwrap_or(false);
            let data = if is_cnc {
                // layout of the original program, PRO version 1016
                let (mut pc, dc) = self.cnc_extra.clone().unwrap_or_default();
                pc.resize(self.project.panels.len(), pc.last().cloned().unwrap_or_default());
                let mut dc = dc;
                for c in pc.iter_mut() {
                    cut_opts_to_cnc(&self.cut_opts, c, &mut dc);
                }
                crate::cnc::write(&self.project, &pc, &dc)
            } else {
                serde_json::to_string_pretty(&self.project).unwrap().into_bytes()
            };
            match std::fs::write(&p, data) {
                Ok(_) => {
                    self.push_recent(&p);
                    self.path = Some(p);
                    self.dirty = false;
                }
                Err(e) => self.info(tr("HotWing"), trd(&format!("Failed to save document. {e}"))),
            }
        }
    }

    pub fn load_profile(&mut self, tip: bool) {
        let mut d = rfd::FileDialog::new()
            .add_filter(tr("All Co-ordinate Files (*.cor,*.dat,*.dxf)"), &["cor", "dat", "dxf"])
            .add_filter(tr("Dxf Files (*.dxf)"), &["dxf"])
            .add_filter(tr("All Files"), &["*"]);
        if std::path::Path::new(&self.settings.profile_dir).is_dir() {
            d = d.set_directory(&self.settings.profile_dir);
        }
        let Some(p) = d.pick_file() else { return };
        let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let text = match std::fs::read(&p) {
            Ok(b) => String::from_utf8_lossy(&b).to_string(),
            Err(_) => {
                self.info(tr("HotWing"), tr("Unable to Open file for Reading"));
                return;
            }
        };
        let is_dxf = name.to_lowercase().ends_with(".dxf");
        let wing = self.project.panel().wing_panel;
        let af = if is_dxf {
            // 0x40d590: the points are scaled to the drawing width; without wing panel the
            // drawing width becomes the chord (chm dxf.htm), in wing mode the chord is kept
            crate::profile::load_dxf(&text).map(|mut pts| {
                let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                let mut a = crate::profile::airfoil_from_curve(&pts, &stem, wing);
                a.file = name.clone();
                if !wing {
                    let (width, _, _, _) = crate::profile::normalise_shape(&mut pts);
                    let panel = self.project.panel_mut();
                    let s = if tip { &mut panel.tip } else { &mut panel.root };
                    s.chord = width;
                }
                a
            })
        } else {
            crate::profile::load_coordinates(&text, &name)
        };
        match af {
            Ok(a) => {
                let panel = self.project.panel_mut();
                if tip {
                    panel.diff_root_tip = true;
                    panel.tip.set_airfoil(a);
                } else {
                    panel.root.set_airfoil(a);
                    panel.sync();
                }
                self.dirty = true;
                self.last_cut = None;
            }
            Err(e) => self.info(tr("HotWing"), e),
        }
    }

    /// File / Dxf/Hpgl Import (command 32914, 0x420300): a new project without wing panel,
    /// without leading edge cut, trailing edge "horizontal", no spline. A 2D DXF or an HPGL
    /// file gives the root (chord = drawing width) and the tip is a copy of it. A DXF with
    /// 3DFACE entities ("Dxf 3D file", 0x443c30) gives root and tip, span, sweep and heights.
    pub fn import_dxf_project(&mut self) {
        // filters of the original (0x514b20). The file dialog here cannot tell which filter was
        // chosen: a DXF file with 3DFACE entities is read as "Dxf 3D file".
        let Some(p) = rfd::FileDialog::new()
            .add_filter(tr("Dxf file (*.dxf)"), &["dxf"])
            .add_filter(tr("Dxf 3D file (*.dxf)"), &["dxf"])
            .add_filter(tr("HPGL file (*.plt)"), &["plt"])
            .pick_file()
        else {
            return;
        };
        let bytes = match std::fs::read(&p) {
            Ok(b) => b,
            Err(_) => {
                self.info(tr("HotWing"), tr("Unable to Open file for Reading"));
                return;
            }
        };
        let is_plt = p.extension().map(|e| e.to_string_lossy().to_lowercase() == "plt").unwrap_or(false);
        let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let file = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        if let Err(e) = self.import_shape_project(&bytes, is_plt, &stem, &file) {
            self.info(tr("HotWing"), e);
        }
    }

    /// The import itself (0x420300 after the file dialog). An error is the message of the
    /// profile loader; the new project stays.
    pub fn import_shape_project(&mut self, bytes: &[u8], is_plt: bool, stem: &str, file: &str) -> Result<(), String> {
        self.new_project();
        self.dirty = true;
        import_shape_panel(self.project.panel_mut(), bytes, is_plt, stem, file)
    }

    /// Project / Export / Root profile, Tip profile (32924 at 0x468260, 32925 at 0x4683a0):
    /// a DXF file with one POLYLINE (0x4445f0).
    pub fn export_profile(&mut self, tip: bool) {
        let panel = self.project.panel();
        let s = if tip { panel.tip_section() } else { &panel.root };
        let af = s.shaped(panel.smooth);
        let text = crate::profile::dxf_polyline(&af.upper, &af.lower, s.chord, panel.wing_panel);
        if let Some(p) = rfd::FileDialog::new().add_filter(tr("Dxf file (*.dxf)"), &["dxf"]).save_file() {
            let p = if p.extension().is_none() { p.with_extension("dxf") } else { p };
            if let Err(e) = std::fs::write(p, text) {
                self.info(tr("HotWing"), e.to_string());
            }
        }
    }

    pub fn export_text(&mut self) {
        let t = crate::dialogs::project_text_export(&self.project, self.settings.table(), self.foam(), &self.cut_opts);
        if let Some(p) = rfd::FileDialog::new().add_filter(tr(" (*.txt)"), &["txt"]).set_file_name("project.txt").save_file() {
            if let Err(e) = std::fs::write(p, t) {
                self.info(tr("HotWing"), e.to_string());
            }
        }
    }

    pub fn print(&mut self) {
        let svg = crate::dialogs::project_svg(&self.project, self.settings.table(), self.foam(), &self.settings.colors);
        if let Some(p) = rfd::FileDialog::new().add_filter(tr("Printable page (*.svg)"), &["svg"]).set_file_name("project.svg").save_file() {
            match std::fs::write(&p, svg) {
                Ok(_) => self.info(tr("Print"), tr("The project sheet was saved as a picture page. Open it in your web browser and print it from there.")),
                Err(e) => self.info(tr("HotWing"), e.to_string()),
            }
        }
    }

    pub fn run_script(&mut self) {
        let Some(p) = rfd::FileDialog::new().add_filter(tr("Scripts cut (*.cut)"), &["cut"]).add_filter(tr("All Files"), &["*"]).pick_file() else { return };
        let text = String::from_utf8_lossy(&std::fs::read(&p).unwrap_or_default()).to_string();
        // 0x41f210: the messages name the file as it was picked; the table of `N:` must exist
        let tables: Vec<String> = self.settings.tables.iter().map(|t| t.name.clone()).collect();
        match crate::cut::parse_cut_script(&text, &p.to_string_lossy(), Some(&tables)) {
            Ok(t) => {
                let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                self.dlg.preview = Some(crate::dialogs::PreviewState::new(t, trd(&format!("Script {}", name))));
            }
            Err(e) => self.info(tr("HotWing"), e),
        }
    }

    // ------------------------------------------------------------ UI pieces
    fn menus(&mut self, ctx: &egui::Context) {
        let modern = crate::theme::is_modern();
        let mut panel = egui::TopBottomPanel::top("menu");
        if modern {
            panel = panel.frame(crate::theme::bar_frame(6)).show_separator_line(false);
        }
        panel.show(ctx, |ui| {
            egui::menu::bar(ui, |ui| {
                let bar = ui.max_rect();
                if modern {
                    ui.spacing_mut().button_padding = egui::vec2(9.0, 4.0);
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let p = crate::theme::modern();
                    let w = &mut ui.visuals_mut().widgets;
                    w.hovered.weak_bg_fill = p.hover;
                    w.open.weak_bg_fill = p.hover;
                    w.open.bg_stroke = egui::Stroke::NONE;
                }
                ui.menu_button(tr("File"), |ui| {
                    if ui.add(egui::Button::new(tr("New")).shortcut_text(tr("Ctrl+N"))).clicked() {
                        self.new_project();
                        ui.close_menu();
                    }
                    if ui.add(egui::Button::new(tr("Open...")).shortcut_text(tr("Ctrl+O"))).clicked() {
                        ui.close_menu();
                        self.open_dialog();
                    }
                    if ui.add(egui::Button::new(tr("Save")).shortcut_text(tr("Ctrl+S"))).clicked() {
                        ui.close_menu();
                        self.save(false);
                    }
                    if ui.button(tr("Save as...")).clicked() {
                        ui.close_menu();
                        self.save(true);
                    }
                    if ui.add(egui::Button::new(tr("Export to text")).shortcut_text(tr("Ctrl+E"))).clicked() {
                        ui.close_menu();
                        self.export_text();
                    }
                    if ui.button(tr("Dxf/Hpgl Import")).clicked() {
                        ui.close_menu();
                        self.import_dxf_project();
                    }
                    ui.separator();
                    if ui.add(egui::Button::new(tr("Print...")).shortcut_text(tr("Ctrl+P"))).clicked() {
                        ui.close_menu();
                        self.print();
                    }
                    ui.separator();
                    let recent = self.settings.recent.clone();
                    for (i, r) in recent.iter().enumerate() {
                        if ui.button(format!("{} {}", i + 1, r)).clicked() {
                            ui.close_menu();
                            self.open_path(PathBuf::from(r));
                        }
                    }
                    if !recent.is_empty() {
                        ui.separator();
                    }
                    if ui.button(tr("Quit")).clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
                ui.menu_button(tr("View"), |ui| {
                    if ui.radio(self.view == View::Profile, tr("Profiles")).clicked() {
                        self.view = View::Profile;
                        ui.close_menu();
                    }
                    if ui.radio(self.view == View::Tile, tr("Wing and profile (tile)")).clicked() {
                        self.view = View::Tile;
                        ui.close_menu();
                    }
                    if ui.radio(self.view == View::Wing, tr("Wing")).clicked() {
                        self.view = View::Wing;
                        ui.close_menu();
                    }
                    ui.separator();
                    ui.checkbox(&mut self.show_toolbar, tr("Tool bar"));
                    ui.checkbox(&mut self.show_profile_bar, tr("Profile bar"));
                    ui.checkbox(&mut self.show_panel_bar, tr("Panel bar"));
                    ui.checkbox(&mut self.show_status, tr("Status bar"));
                    ui.checkbox(&mut self.show_inch, tr("Converter Inch->mm"));
                    ui.separator();
                    ui.menu_button("Jezik / Language", |ui| {
                        for (l, name) in crate::i18n::Lang::ALL.map(|l| (l, l.name())) {
                            if ui.radio(self.settings.language == l, name).clicked() {
                                self.settings.language = l;
                                crate::i18n::set_lang(l);
                                let _ = self.settings.save();
                                ui.close_menu();
                            }
                        }
                    });
                    ui.menu_button(tr("Interface"), |ui| {
                        for (m, name) in [(crate::theme::UiMode::Classic, tr("Classic")), (crate::theme::UiMode::Modern, tr("Modern"))] {
                            if ui.radio(self.settings.ui_mode == m, name).clicked() {
                                self.set_ui_mode(ctx, m);
                                ui.close_menu();
                            }
                        }
                        if modern {
                            ui.separator();
                            for (dark, name) in [(true, tr("Dark")), (false, tr("Light"))] {
                                if ui.radio(self.settings.modern_dark == dark, name).clicked() {
                                    self.set_ui_dark(ctx, dark);
                                    ui.close_menu();
                                }
                            }
                        }
                    });
                });
                ui.menu_button(tr("HotWing"), |ui| {
                    if ui.button(tr("Tables management...")).clicked() {
                        self.dlg.table_mgt = Some(crate::dialogs::TableMgt::new(&self.settings));
                        ui.close_menu();
                    }
                    if ui.button(tr("Table configuration...")).clicked() {
                        self.dlg.table_cfg = Some(self.settings.table().clone());
                        ui.close_menu();
                    }
                    if ui.add(egui::Button::new(tr("Foam management...")).shortcut_text(tr("Ctrl+M"))).clicked() {
                        self.dlg.foam_mgt = Some(crate::dialogs::FoamMgt::new(&self.settings));
                        ui.close_menu();
                    }
                    if ui.button(tr("Timer visualization")).clicked() {
                        self.dlg.timer = true;
                        ui.close_menu();
                    }
                    if ui.add(egui::Button::new(tr("Zero Axis...")).shortcut_text(tr("Ctrl+Z"))).clicked() {
                        self.dlg.zero = Some(crate::dialogs::ZeroAxis::new(self.settings.table()));
                        ui.close_menu();
                    }
                    if ui.button(tr("Configuration and Files")).clicked() {
                        self.dlg.files = Some(self.settings.clone());
                        ui.close_menu();
                    }
                });
                ui.menu_button(tr("Project"), |ui| {
                    ui.menu_button(tr("Panel management"), |ui| {
                        if ui.button(tr("New at end")).clicked() {
                            self.panel_new(2);
                            ui.close_menu();
                        }
                        if ui.button(tr("New before current")).clicked() {
                            self.panel_new(0);
                            ui.close_menu();
                        }
                        if ui.button(tr("New after current")).clicked() {
                            self.panel_new(1);
                            ui.close_menu();
                        }
                        if ui.button(tr("Delete current")).clicked() {
                            self.panel_delete();
                            ui.close_menu();
                        }
                        if ui.button(tr("Split current")).clicked() {
                            self.dlg.split = Some(50.0);
                            ui.close_menu();
                        }
                        if ui.button(tr("Elliptical wing")).clicked() {
                            self.dlg.ellipse = Some(crate::dialogs::EllipseState::new(self.project.panel()));
                            ui.close_menu();
                        }
                    });
                    if ui.add(egui::Button::new(tr("Current Panel Configuration...")).shortcut_text(tr("Ctrl+P"))).clicked() {
                        self.dlg.panel = Some(self.project.panel().clone());
                        ui.close_menu();
                    }
                    if ui.button(tr("Root profile...")).clicked() {
                        ui.close_menu();
                        self.load_profile(false);
                    }
                    if ui.button(tr("Tip Profile...")).clicked() {
                        ui.close_menu();
                        self.load_profile(true);
                    }
                    if ui.add(egui::Button::new(tr("Spars...")).shortcut_text(tr("Ctrl+L"))).clicked() {
                        self.dlg.spars = Some((self.project.panel().spars.clone(), 0));
                        ui.close_menu();
                    }
                    if ui.button(tr("X leading edge...")).clicked() {
                        let p = self.project.panel();
                        self.dlg.xle = Some((p.root.xle.clone(), p.tip_section().xle.clone()));
                        ui.close_menu();
                    }
                    if ui.button(tr("Lightening holes...")).clicked() {
                        self.dlg.lightening = Some(crate::lightening::State::new(self));
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button(tr("Profile library...")).clicked() {
                        self.dlg.airfoils = Some(crate::airfoils::State::new(self));
                        ui.close_menu();
                    }
                    if ui.button(tr("Delta wing...")).clicked() {
                        self.dlg.delta = Some(crate::delta::State::new(self));
                        ui.close_menu();
                    }
                    if ui.button(tr("Mass and volume...")).clicked() {
                        self.dlg.mass = Some(crate::mass::State::new(self));
                        ui.close_menu();
                    }
                    ui.separator();
                    ui.menu_button(tr("Export"), |ui| {
                        if ui.button(tr("Root profile")).clicked() {
                            ui.close_menu();
                            self.export_profile(false);
                        }
                        if ui.button(tr("Tip profile")).clicked() {
                            ui.close_menu();
                            self.export_profile(true);
                        }
                    });
                    if ui.button(tr("Comments...")).clicked() {
                        self.dlg.comments = Some(self.project.comments.clone());
                        ui.close_menu();
                    }
                    ui.separator();
                    ui.label(RichText::new(tr("Panels")).weak());
                    let n = self.project.panels.len();
                    for i in 0..n {
                        if ui.radio(self.project.current == i, trd(&format!("Panel {}", i + 1))).clicked() {
                            self.project.current = i;
                            self.last_cut = None;
                            ui.close_menu();
                        }
                    }
                });
                ui.menu_button(tr("Cut"), |ui| {
                    if ui.add(egui::Button::new(tr("Panel cut...")).shortcut_text(tr("Ctrl+D"))).clicked() {
                        self.open_cut();
                        ui.close_menu();
                    }
                    if ui.add(egui::Button::new(tr("Foam Cut...")).shortcut_text(tr("Ctrl+G"))).clicked() {
                        self.dlg.foam_cut = Some(Default::default());
                        ui.close_menu();
                    }
                    if ui.add(egui::Button::new(tr("Block shaping...")).shortcut_text(tr("Ctrl+B"))).clicked() {
                        self.dlg.shaping = Some(crate::dialogs::ShapingState::new(self.project.panel(), &self.cut_opts, self.settings.table(), &self.project.foam));
                        ui.close_menu();
                    }
                    if ui.button(tr("Spar Cut")).clicked() {
                        self.dlg.spar_cut = Some(crate::dialogs::SparCutState::new(self.project.panel(), &self.cut_opts, self.settings.table(), &self.project.foam));
                        ui.close_menu();
                    }
                    if ui.add(egui::Button::new(tr("Wire Cleaning...")).shortcut_text(tr("Ctrl+W"))).clicked() {
                        self.dlg.cleaning = Some(Default::default());
                        ui.close_menu();
                    }
                    if ui.button(tr("Script Execution")).clicked() {
                        ui.close_menu();
                        self.run_script();
                    }
                    if ui.button(tr("Test cut...")).clicked() {
                        self.dlg.test_cut = Some(crate::dialogs::TestCutState::new(self.project.panel(), &self.cut_opts, self.settings.table(), &self.project.foam));
                        ui.close_menu();
                    }
                });
                ui.menu_button(tr("Help"), |ui| {
                    if ui.button(tr("Online Help")).clicked() {
                        self.dlg.help = true;
                        ui.close_menu();
                    }
                    if ui.button(tr("Show me around")).clicked() {
                        self.onboarding.start(false);
                        ui.close_menu();
                    }
                    if ui.button(tr("Check for updates")).clicked() {
                        self.updater.check_now(ctx.clone());
                        // the answer comes as a message, see `update_answer`
                        self.update_asked = true;
                        ui.close_menu();
                    }
                    if ui.button(tr("About...")).clicked() {
                        self.dlg.about = true;
                        ui.close_menu();
                    }
                });
                // the Classic / Modern switch, at the right end of the bar
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (resp, want) = crate::theme::mode_switch(ui, tr("Classic"), tr("Modern"));
                    crate::onboarding::mark(ui.ctx(), crate::onboarding::Anchor::Switch, resp.rect);
                    let tip = tr("Switch between the classic and the modern interface");
                    let mid_y = resp.rect.center().y;
                    if resp.on_hover_text(tip).hovered() {
                        self.hint = tip.to_string();
                    }
                    if let Some(m) = want {
                        self.set_ui_mode(ctx, m);
                    }
                    if modern {
                        ui.add_space(8.0);
                        let (resp, want) = crate::theme::variant_button(ui);
                        let tip = tr("Switch between the dark and the light theme");
                        if resp.on_hover_text(tip).hovered() {
                            self.hint = tip.to_string();
                        }
                        if let Some(dark) = want {
                            self.set_ui_dark(ctx, dark);
                        }
                        ui.add_space(8.0);
                        self.view_selector(ui, bar, mid_y);
                    }
                });
            });
        });
    }

    /// The notice about a newer version (being downloaded, in place, or only available), for
    /// the status bar. Nothing is added when there is no newer version.
    pub(crate) fn update_notice(&mut self, ui: &mut egui::Ui, size: f32) {
        let text = |t: String| egui::RichText::new(t).size(size);
        match self.updater.state() {
            crate::update::State::Idle => {}
            crate::update::State::Checking => {
                ui.label(text(tr("Checking for updates...").to_string()));
                ui.add_space(10.0);
            }
            crate::update::State::UpToDate(v) => {
                ui.label(text(trd(&format!("HotWing is up to date (version {v})"))));
                ui.add_space(10.0);
            }
            crate::update::State::Failed => {
                ui.label(text(tr("The update check failed: GitHub could not be reached").to_string()));
                ui.add_space(10.0);
            }
            crate::update::State::Downloading(v) => {
                ui.label(text(trd(&format!("Downloading version {v}..."))));
                ui.add_space(10.0);
            }
            crate::update::State::Installed(v) => {
                ui.label(text(trd(&format!("Version {v} installed: restart to use it"))).strong());
                ui.add_space(10.0);
            }
            crate::update::State::Available(v) => {
                if ui.link(text(trd(&format!("Version {v} is available")))).on_hover_text(tr("Open the download page")).clicked() {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(crate::update::RELEASES_PAGE));
                }
                ui.add_space(10.0);
            }
        }
    }

    /// Change the interface look, and keep the choice in the settings file.
    pub fn set_ui_mode(&mut self, ctx: &egui::Context, m: crate::theme::UiMode) {
        crate::theme::apply(ctx, m);
        self.settings.ui_mode = m;
        let _ = self.settings.save();
    }

    /// Change the variant of the modern interface (dark or light), and keep the choice.
    pub fn set_ui_dark(&mut self, ctx: &egui::Context, dark: bool) {
        crate::theme::set_dark(ctx, dark);
        self.settings.modern_dark = dark;
        let _ = self.settings.save();
    }

    pub fn open_cut(&mut self) {
        if self.project.foam.is_empty() {
            // the foam the original selects on a fresh installation
            let d = crate::config::DEFAULT_FOAM_NAME;
            if self.settings.table().foams.iter().any(|f| f.name == d) {
                self.project.foam = d.to_string();
            }
        }
        let mut st = crate::dialogs::PanelCutState::new(self.cut_opts.clone(), self.project.foam.clone());
        st.recompute(&self.project, &self.settings);
        self.dlg.cut = Some(st);
    }

    pub fn panel_new(&mut self, mode: u8) {
        let cur = self.project.current;
        let mut p = self.project.panel().clone();
        // a new panel continues the wing: root = tip of the current one
        let tip = p.tip_section().clone();
        p.root = tip.clone();
        p.tip = tip;
        p.diff_root_tip = false;
        p.sweep = 0.0;
        p.dihedral = 0.0;
        match mode {
            0 => {
                self.project.panels.insert(cur, p);
            }
            1 => {
                self.project.panels.insert(cur + 1, p);
                self.project.current = cur + 1;
            }
            _ => {
                self.project.panels.push(p);
                self.project.current = self.project.panels.len() - 1;
            }
        }
        self.dirty = true;
        self.last_cut = None;
    }

    pub fn panel_delete(&mut self) {
        if self.project.panels.len() > 1 {
            self.project.panels.remove(self.project.current);
            self.project.current = self.project.current.min(self.project.panels.len() - 1);
            self.dirty = true;
            self.last_cut = None;
        }
    }

    /// One icon button of a tool bar; its description goes to the status bar on hover,
    /// as the original's contextual help did.
    fn icon_btn(&mut self, ui: &mut egui::Ui, icon: Icon, tip: &str, selected: bool, enabled: bool) -> bool {
        if crate::theme::is_modern() {
            return self.icon_btn_modern(ui, icon, tip, selected, enabled);
        }
        let size = egui::vec2(28.0, 28.0);
        let (rect, resp) = ui.allocate_exact_size(size, if enabled { egui::Sense::click() } else { egui::Sense::hover() });
        let v = ui.visuals();
        let fill = if selected {
            Color32::from_rgb(204, 224, 250)
        } else if resp.hovered() && enabled {
            Color32::from_rgb(226, 232, 242)
        } else {
            Color32::TRANSPARENT
        };
        let stroke = if selected { egui::Stroke::new(1.0_f32, Color32::from_rgb(120, 160, 220)) } else { egui::Stroke::NONE };
        let _ = v;
        ui.painter().rect(rect, 5.0, fill, stroke, egui::StrokeKind::Inside);
        icons::paint(ui.painter(), rect.shrink(4.0), icon, enabled);
        let resp = resp.on_hover_text(tip);
        if resp.hovered() {
            self.hint = tip.to_string();
        }
        enabled && resp.clicked()
    }

    fn bar_sep(ui: &mut egui::Ui) {
        let (r, _) = ui.allocate_exact_size(egui::vec2(9.0, 26.0), egui::Sense::hover());
        ui.painter().line_segment([r.center_top() + egui::vec2(0.0, 3.0), r.center_bottom() - egui::vec2(0.0, 3.0)], egui::Stroke::new(1.0_f32, Color32::from_rgb(200, 203, 210)));
    }

    fn zoom_combo(ui: &mut egui::Ui, id: &str, value: &mut f32, choices: &[f32], tip: &str) {
        let label = |z: f32| if z <= 0.0 { tr("Fit").to_string() } else { format!("{:.0}%", z * 100.0) };
        egui::ComboBox::from_id_salt(id)
            .width(66.0)
            .selected_text(label(*value))
            .show_ui(ui, |ui| {
                for &z in choices {
                    ui.selectable_value(value, z, label(z));
                }
            })
            .response
            .on_hover_text(tip);
    }

    fn toolbars(&mut self, ctx: &egui::Context) {
        if crate::theme::is_modern() {
            return self.toolbars_modern(ctx);
        }
        let bar_frame = egui::Frame::NONE.fill(Color32::from_rgb(249, 249, 251)).inner_margin(egui::Margin::symmetric(6, 3));
        if self.show_toolbar {
            egui::TopBottomPanel::top("toolbar").frame(bar_frame).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if self.icon_btn(ui, Icon::New, tr("Create a new HotWing project"), false, true) {
                        self.new_project();
                    }
                    if self.icon_btn(ui, Icon::Open, tr("Open an existing project"), false, true) {
                        self.open_dialog();
                    }
                    if self.icon_btn(ui, Icon::Save, tr("Save the current project"), false, true) {
                        self.save(false);
                    }
                    Self::bar_sep(ui);
                    if self.icon_btn(ui, Icon::Print, tr("Print the HotWing project"), false, true) {
                        self.print();
                    }
                    Self::bar_sep(ui);
                    if self.icon_btn(ui, Icon::About, tr("Information regarding the current version of HotWing"), false, true) {
                        self.dlg.about = true;
                    }
                    if self.icon_btn(ui, Icon::Help, tr("Open the online documentation"), false, true) {
                        self.dlg.help = true;
                    }
                    Self::bar_sep(ui);
                    if self.icon_btn(ui, Icon::LitCut, tr("Run the LitCut viewer (last cut, or a .cut file)"), self.dlg.preview.is_some(), true) {
                        self.litcut();
                    }
                    Self::bar_sep(ui);
                    if self.icon_btn(ui, Icon::AlignMode, tr("Enter / leave the radial alignment mode"), self.dlg.align.is_some(), true) {
                        self.dlg.align = if self.dlg.align.is_some() { None } else { Some(crate::dialogs::AlignState::new(self.project.panel())) };
                    }
                    Self::bar_sep(ui);
                    if self.icon_btn(ui, Icon::NumOrig, tr("Show point numbering of the original profile"), self.flags.numbers_orig, true) {
                        self.flags.numbers_orig = !self.flags.numbers_orig;
                    }
                    if self.icon_btn(ui, Icon::NumCut, tr("Show point numbering of the computed profile to be cut"), self.flags.numbers_cut, true) {
                        self.flags.numbers_cut = !self.flags.numbers_cut;
                    }
                    Self::bar_sep(ui);
                    if self.icon_btn(ui, Icon::Superpose, tr("Superimpose profiles at root and tip"), self.flags.superposed, true) {
                        self.flags.superposed = !self.flags.superposed;
                    }
                    if self.icon_btn(ui, Icon::NoSweep, tr("Show profiles without sweep-back"), self.flags.no_sweep, true) {
                        self.flags.no_sweep = !self.flags.no_sweep;
                    }
                    if self.icon_btn(ui, Icon::Legend, tr("Show / mask profile legend"), self.flags.legends, true) {
                        self.flags.legends = !self.flags.legends;
                    }
                    Self::bar_sep(ui);
                    if self.icon_btn(ui, Icon::ProfileWin, tr("Show the profile window"), self.view != View::Wing, true) {
                        self.view = if self.view == View::Profile { View::Tile } else { View::Profile };
                        self.active = View::Profile;
                    }
                    if self.icon_btn(ui, Icon::WingWin, tr("Show the wing window"), self.view != View::Profile, true) {
                        self.view = if self.view == View::Wing { View::Tile } else { View::Wing };
                        self.active = View::Wing;
                    }
                    Self::bar_sep(ui);
                    Self::zoom_combo(ui, "zp", &mut self.zoom_profile, &[0.0, 0.25, 0.5, 1.0, 1.2, 1.5, 2.0, 5.0, 10.0, 20.0], tr("Display ratio of the profile window (real size)"));
                    Self::zoom_combo(ui, "zw", &mut self.zoom_wing, &[0.0, 0.05, 0.1, 0.12, 0.25, 0.5, 1.0], tr("Display ratio of the wing window (real size)"));
                    egui::ComboBox::from_id_salt("pi")
                        .width(42.0)
                        .selected_text(format!("{}", self.flags.interval))
                        .show_ui(ui, |ui| {
                            for z in [1usize, 2, 5, 10, 20] {
                                ui.selectable_value(&mut self.flags.interval, z, format!("{z}"));
                            }
                        })
                        .response
                        .on_hover_text(tr("Point numbering interval"));
                    Self::bar_sep(ui);
                    if self.icon_btn(ui, Icon::LeTop, tr("Toggle the display of the leading edge at the top of the window"), self.flags.le_on_top, true) {
                        self.flags.le_on_top = !self.flags.le_on_top;
                    }
                    if self.icon_btn(ui, Icon::FullWing, tr("Toggle the display of the complete / half wing"), self.flags.full_wing, true) {
                        self.flags.full_wing = !self.flags.full_wing;
                    }
                });
            });
        }
        if self.show_panel_bar || self.show_profile_bar {
            egui::TopBottomPanel::top("bars2").frame(bar_frame).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if self.show_panel_bar {
                        if self.icon_btn(ui, Icon::AlignUpper, tr("Align panels on the upper surfaces"), false, true) {
                            self.project.align_surfaces(0);
                            self.changed();
                        }
                        if self.icon_btn(ui, Icon::AlignLower, tr("Align panels on the lower surfaces"), false, true) {
                            self.project.align_surfaces(1);
                            self.changed();
                        }
                        if self.icon_btn(ui, Icon::AlignMiddle, tr("Align panels on the middle"), false, true) {
                            self.project.align_surfaces(2);
                            self.changed();
                        }
                        Self::bar_sep(ui);
                        if self.icon_btn(ui, Icon::AddPanel, tr("Add a new panel after the current one"), false, true) {
                            self.panel_new(1);
                        }
                        let many = self.project.panels.len() > 1;
                        if self.icon_btn(ui, Icon::DelPanel, tr("Delete the current panel"), false, many) {
                            self.panel_delete();
                        }
                        Self::bar_sep(ui);
                        if self.icon_btn(ui, Icon::AlignPanels, tr("Align panels: the root of panel n+1 is copied on the tip of panel n"), false, many) {
                            self.project.align();
                            self.changed();
                        }
                        Self::bar_sep(ui);
                        ui.label(RichText::new(tr("Panel")).color(Color32::from_rgb(80, 85, 95)));
                        let n = self.project.panels.len();
                        let mut cur = self.project.current;
                        egui::ComboBox::from_id_salt("cur_panel").width(44.0).selected_text(format!("{} / {}", cur + 1, n)).show_ui(ui, |ui| {
                            for i in 0..n {
                                ui.selectable_value(&mut cur, i, format!("{}", i + 1));
                            }
                        });
                        if cur != self.project.current {
                            self.project.current = cur;
                            self.last_cut = None;
                        }
                    }
                    if self.show_profile_bar {
                        // greyed while the wing window is the active one, as in the original
                        let on = self.view == View::Profile || (self.view == View::Tile && self.active == View::Profile);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            let smooth = self.project.panel().smooth;
                            if self.icon_btn(ui, Icon::Spline, tr("Smooth the original profile (splines)"), smooth, on) {
                                self.project.panel_mut().smooth = !smooth;
                                self.changed();
                            }
                            Self::bar_sep(ui);
                            let te = self.project.panel().te_cut;
                            let mut set_te = None;
                            for (ic, t, tip) in [
                                (Icon::TeHoriz, TeCut::Horizontal, tr("Cut the trailing edge horizontally")),
                                (Icon::TeBoth, TeCut::Both, tr("Trailing edge as a prolongation of both upper and lower surfaces")),
                                (Icon::TeMean, TeCut::Mean, tr("Trailing edge as a prolongation of the mean line")),
                                (Icon::TeUpper, TeCut::Upper, tr("Trailing edge as a prolongation of the upper surface")),
                            ] {
                                if self.icon_btn(ui, ic, tip, te == t, on) {
                                    set_te = Some(t);
                                }
                            }
                            if let Some(t) = set_te {
                                self.project.panel_mut().te_cut = t;
                                self.changed();
                            }
                            Self::bar_sep(ui);
                            let le = self.project.panel().le_cut;
                            let mut set_le = None;
                            for (ic, l, tip) in [
                                (Icon::LeX, LeCut::X, tr("Cut the leading edge in a X shape")),
                                (Icon::LeHoriz, LeCut::Horizontal, tr("Horizontal cut at leading edge")),
                                (Icon::LeNone, LeCut::None, tr("No cut at leading edge")),
                            ] {
                                if self.icon_btn(ui, ic, tip, le == l, on) {
                                    set_le = Some(l);
                                }
                            }
                            if let Some(l) = set_le {
                                self.project.panel_mut().le_cut = l;
                                if l == LeCut::X {
                                    let p = self.project.panel();
                                    self.dlg.xle = Some((p.root.xle.clone(), p.tip_section().xle.clone()));
                                }
                                self.changed();
                            }
                        });
                    }
                });
            });
        }
        if self.show_inch {
            egui::TopBottomPanel::top("inch").frame(bar_frame).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Inch -> mm"));
                    ui.add(egui::DragValue::new(&mut self.inch).speed(0.01).max_decimals(4).suffix(tr(" in")));
                    let mm = self.inch * 25.4;
                    ui.label(format!("= {:.3} mm", mm));
                    if ui.button(tr("Copy")).clicked() {
                        ui.ctx().copy_text(format!("{:.3}", mm));
                    }
                });
            });
        }
    }

    /// LitCut: show the last computed cut, or pick a .cut file to view.
    pub fn litcut(&mut self) {
        if self.dlg.preview.is_some() {
            self.dlg.preview = None;
        } else if let Some(c) = self.last_cut.as_ref().filter(|c| c.errors.is_empty()) {
            self.dlg.preview = Some(crate::dialogs::PreviewState::new(c.traj.clone(), trd(&format!("Panel {} cut", self.project.current + 1))));
        } else {
            self.run_script();
        }
    }

    pub fn changed(&mut self) {
        self.dirty = true;
        self.last_cut = None;
    }

    fn status(&mut self, ctx: &egui::Context) {
        if !self.show_status {
            return;
        }
        if crate::theme::is_modern() {
            return self.status_modern(ctx);
        }
        let frame = egui::Frame::NONE.fill(Color32::from_rgb(240, 241, 244)).inner_margin(egui::Margin::symmetric(8, 3));
        egui::TopBottomPanel::bottom("status").frame(frame).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let w = ui.available_width();
                ui.add_sized([w * 0.42, 18.0], egui::Label::new(self.hint.clone()).truncate());
                ui.separator();
                ui.add_sized([w * 0.36, 18.0], egui::Label::new(trd(&format!("Table: {}", self.settings.table().name))).truncate());
                ui.separator();
                let heat = self.last_cut.as_ref().filter(|c| c.errors.is_empty()).map(|c| trd(&format!("Heat {:.0} %", c.heat))).unwrap_or_default();
                ui.label(heat);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.update_notice(ui, 13.0));
            });
        });
    }

    /// Header of a document pane, like the original's MDI child windows.
    fn pane_header(&mut self, ui: &mut egui::Ui, which: View) {
        let active = self.view != View::Tile || self.active == which;
        let fill = if active { Color32::from_rgb(222, 232, 248) } else { Color32::from_rgb(236, 238, 242) };
        egui::Frame::NONE.fill(fill).inner_margin(egui::Margin::symmetric(6, 2)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                icons::paint(ui.painter(), r, if which == View::Wing { Icon::WingWin } else { Icon::ProfileWin }, true);
                let name = self.doc_name();
                let what = if which == View::Wing { tr("Wing") } else { tr("Profile") };
                ui.label(RichText::new(format!("{name} - {what}")).strong().color(Color32::from_rgb(30, 40, 70)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.view == View::Tile {
                        if ui.small_button("🗖").on_hover_text(tr("Maximize this window")).clicked() {
                            self.view = which;
                            self.active = which;
                        }
                    } else if ui.small_button("🗗").on_hover_text(tr("Show the wing and profile windows together")).clicked() {
                        self.view = View::Tile;
                    }
                });
            });
        });
    }

    fn pane_body(&mut self, ui: &mut egui::Ui, which: View) {
        let id = if which == View::Wing { "wing_scroll" } else { "profile_scroll" };
        let nav = pane_navigation(ui);
        let part = if which == View::Wing { crate::onboarding::Anchor::Wing } else { crate::onboarding::Anchor::Profile };
        crate::onboarding::mark(ui.ctx(), part, ui.available_rect_before_wrap());
        let out = egui::ScrollArea::both().id_salt(id).auto_shrink([false, false]).show(ui, |ui| {
            let r = if which == View::Profile {
                let paths = self.last_cut.as_ref().map(|c| (c.root_path.as_slice(), c.tip_path.as_slice()));
                views::profile_view(ui, &self.project, &self.settings.colors, &self.flags, self.zoom_profile, paths)
            } else {
                let (r, clicked) = views::wing_view(ui, &self.project, &self.flags, self.zoom_wing);
                if let Some(i) = clicked {
                    if self.project.current != i {
                        self.project.current = i;
                        self.last_cut = None;
                    }
                }
                r
            };
            if r.clicked() || r.secondary_clicked() {
                self.active = which;
            }
            if r.double_clicked() {
                self.dlg.panel = Some(self.project.panel().clone());
            }
            r.context_menu(|ui| self.panel_popup(ui));
        });
        self.navigate_pane(ui.ctx(), which, nav, out.id, out.state, out.inner_rect);
    }

    /// Zoom and move a drawing as the mouse asked (see `pane_navigation`).
    fn navigate_pane(&mut self, ctx: &egui::Context, which: View, nav: PaneNav, id: egui::Id, mut state: egui::scroll_area::State, view: egui::Rect) {
        let zoom = if which == View::Wing { &mut self.zoom_wing } else { &mut self.zoom_profile };
        if nav.fit {
            *zoom = 0.0;
            ctx.request_repaint();
            return;
        }
        if nav.zoom == 1.0 && nav.pan == egui::Vec2::ZERO {
            return;
        }
        if nav.zoom != 1.0 {
            // the scale the drawing was made with, also when it was fitted to the window
            let key = egui::Id::new(if which == View::Wing { "wing_view_scale" } else { "profile_view_scale" });
            let Some(scale) = ctx.data(|d| d.get_temp::<f32>(key)) else { return };
            let now = scale / views::PT_PER_MM;
            let next = (now * nav.zoom).clamp(0.01, 50.0);
            *zoom = next;
            // keep the point under the mouse where it is; the margins of a drawing do not grow
            let margin = if which == View::Wing { egui::vec2(70.0, 30.0) } else { egui::vec2(90.0, 40.0) };
            let at = nav.at.unwrap_or(view.center()) - view.min;
            state.offset = (state.offset + at - margin) * (next / now) + margin - at;
        }
        state.offset -= nav.pan;
        state.offset = state.offset.max(egui::Vec2::ZERO);
        state.store(ctx, id);
        ctx.request_repaint();
    }

    fn central(&mut self, ctx: &egui::Context) {
        if crate::theme::is_modern() {
            return self.central_modern(ctx);
        }
        let bg = Color32::from_rgb(214, 218, 226);
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(bg).inner_margin(6.0)).show(ctx, |ui| {
            let card = egui::Frame::NONE
                .fill(Color32::WHITE)
                .corner_radius(6.0)
                .stroke(egui::Stroke::new(1.0_f32, Color32::from_rgb(190, 196, 208)))
                .shadow(egui::epaint::Shadow { offset: [0, 1], blur: 4, spread: 0, color: Color32::from_black_alpha(25) });
            match self.view {
                View::Tile => {
                    let total = ui.available_height();
                    let wing_h = (total * 0.42).max(120.0);
                    let w = ui.available_width();
                    card.show(ui, |ui| {
                        ui.set_width(w - 2.0);
                        ui.set_height(wing_h - 14.0);
                        ui.vertical(|ui| {
                            self.pane_header(ui, View::Wing);
                            self.pane_body(ui, View::Wing);
                        });
                    });
                    ui.add_space(6.0);
                    card.show(ui, |ui| {
                        ui.set_width(w - 2.0);
                        ui.set_height(ui.available_height() - 4.0);
                        ui.vertical(|ui| {
                            self.pane_header(ui, View::Profile);
                            self.pane_body(ui, View::Profile);
                        });
                    });
                }
                v => {
                    let w = ui.available_width();
                    card.show(ui, |ui| {
                        ui.set_width(w - 2.0);
                        ui.set_height(ui.available_height() - 4.0);
                        ui.vertical(|ui| {
                            self.pane_header(ui, v);
                            self.pane_body(ui, v);
                        });
                    });
                }
            }
        });
    }

    fn panel_popup(&mut self, ui: &mut egui::Ui) {
        if ui.button(tr("Insert new before current")).clicked() {
            self.panel_new(0);
            ui.close_menu();
        }
        if ui.button(tr("Insert new after current")).clicked() {
            self.panel_new(1);
            ui.close_menu();
        }
        if ui.button(tr("Delete")).clicked() {
            self.panel_delete();
            ui.close_menu();
        }
        ui.separator();
        if ui.button(tr("Panel Configuration...")).clicked() {
            self.dlg.panel = Some(self.project.panel().clone());
            ui.close_menu();
        }
        if ui.button(tr("Spars...")).clicked() {
            self.dlg.spars = Some((self.project.panel().spars.clone(), 0));
            ui.close_menu();
        }
        if ui.button(tr("Comments...")).clicked() {
            self.dlg.comments = Some(self.project.comments.clone());
            ui.close_menu();
        }
        if ui.button(tr("Panel Cut...")).clicked() {
            self.open_cut();
            ui.close_menu();
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers};
        let cmd = Modifiers::COMMAND;
        let act = |k: Key| ctx.input_mut(|i| i.consume_key(cmd, k));
        if act(Key::N) {
            self.new_project();
        }
        if act(Key::O) {
            self.open_dialog();
        }
        if act(Key::S) {
            self.save(false);
        }
        if act(Key::E) {
            self.export_text();
        }
        if act(Key::D) {
            self.open_cut();
        }
        if act(Key::L) {
            self.dlg.spars = Some((self.project.panel().spars.clone(), 0));
        }
        if act(Key::M) {
            self.dlg.foam_mgt = Some(crate::dialogs::FoamMgt::new(&self.settings));
        }
        if act(Key::Z) {
            self.dlg.zero = Some(crate::dialogs::ZeroAxis::new(self.settings.table()));
        }
        if act(Key::G) {
            self.dlg.foam_cut = Some(Default::default());
        }
        if act(Key::B) {
            self.dlg.shaping = Some(crate::dialogs::ShapingState::new(self.project.panel(), &self.cut_opts, self.settings.table(), &self.project.foam));
        }
        if act(Key::W) {
            self.dlg.cleaning = Some(Default::default());
        }
        if act(Key::P) {
            self.dlg.panel = Some(self.project.panel().clone());
        }
    }

    fn handle_screenshot(&mut self, ctx: &egui::Context) {
        let Some(s) = self.screenshot.as_mut() else { return };
        ctx.request_repaint();
        s.frames += 1;
        if s.frames >= 120 && !s.requested {
            s.requested = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
        }
        let mut done = false;
        ctx.input(|i| {
            for e in &i.raw.events {
                if let egui::Event::Screenshot { image, .. } = e {
                    let path = s.path.clone();
                    if let Some(parent) = path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let [w, h] = image.size;
                    let _ = image::save_buffer(&path, image.as_raw(), w as u32, h as u32, image::ColorType::Rgba8);
                    done = true;
                }
            }
        });
        if done {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

impl eframe::App for HotWingApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.title()));
        self.hint = tr("Ready").into();
        self.shortcuts(ctx);
        self.menus(ctx);
        self.toolbars(ctx);
        self.status(ctx);
        self.central(ctx);
        self.update_answer();
        crate::dialogs::show_all(self, ctx);
        crate::onboarding::show(self, ctx);
        if self.screenshot.is_some() && std::env::var("HOTWING_DIALOG").as_deref() == Ok("widgets") {
            app_modern::widget_gallery(ctx);
        }
        self.handle_screenshot(ctx);
    }
}

/// Cut values of a .cnc panel into the cut options. Only the fields whose meaning is known
/// from the original's dialogs; the list indexes (wing side, cut order) are not mapped.
fn cnc_to_cut_opts(c: &crate::cnc::PanelCut, d: &crate::cnc::DocCut, o: &mut CutOptions) {
    o.intermediate = c.intermediate;
    o.intermediate_z = c.intermediate_z as f64;
    o.offset_x0 = c.offset_x0 as f64;
    o.centered = c.centered;
    o.root_axis_offset = c.root_axis_offset as f64;
    o.repeat = c.repeat.max(1) as usize;
    o.intertwined = c.intertwined;
    o.separation = c.separation;
    o.wedge_y0 = c.wedge_y0 as f64;
    o.speed = if c.speed_mode == 1 { crate::cut::SpeedChoice::User } else { crate::cut::SpeedChoice::Auto };
    if c.speed > 0.0 {
        o.user_speed = c.speed;
    }
    o.margin_outside = c.margin_outside;
    o.kerf_profile = d.kerf_profile;
    o.kerf_lower_ref = d.kerf_lower_ref;
    // dialog 141 (0x411c90): list 1038 0 = right wing, list 1040 1 = top first, list 1039 0 = root part,
    // radio group 1041 = block trimming
    o.cut_accel = c.accel_cut;
    o.raise_at_max = c.accel_positioning;
    o.right_wing = d.wing_side == 0;
    o.top_first = d.cut_order == 1;
    o.intermediate_root_part = d.intermediate_section == 0;
    o.trimming = match d.trimming {
        1 => crate::cut::Trimming::Before,
        2 => crate::cut::Trimming::While,
        3 => crate::cut::Trimming::After,
        4 => crate::cut::Trimming::Only,
        5 => crate::cut::Trimming::SparsOnly,
        _ => crate::cut::Trimming::None,
    };
}

fn cut_opts_to_cnc(o: &CutOptions, c: &mut crate::cnc::PanelCut, d: &mut crate::cnc::DocCut) {
    c.intermediate = o.intermediate;
    c.intermediate_z = o.intermediate_z.round() as i32;
    c.offset_x0 = o.offset_x0.round() as i32;
    c.centered = o.centered;
    c.root_axis_offset = o.root_axis_offset.round() as i32;
    c.repeat = o.repeat as i32;
    c.intertwined = o.intertwined;
    c.separation = o.separation;
    c.wedge_y0 = o.wedge_y0.round() as i32;
    c.speed_mode = (o.speed == crate::cut::SpeedChoice::User) as i32;
    c.speed = o.user_speed;
    c.margin_outside = o.margin_outside;
    d.kerf_profile = o.kerf_profile;
    d.kerf_lower_ref = o.kerf_lower_ref;
    c.accel_cut = o.cut_accel;
    c.accel_positioning = o.raise_at_max;
    d.wing_side = !o.right_wing as i32;
    d.cut_order = o.top_first as i32;
    d.intermediate_section = !o.intermediate_root_part as i32;
    d.trimming = match o.trimming {
        crate::cut::Trimming::None => 0,
        crate::cut::Trimming::Before => 1,
        crate::cut::Trimming::While => 2,
        crate::cut::Trimming::After => 3,
        crate::cut::Trimming::Only => 4,
        crate::cut::Trimming::SparsOnly => 5,
    };
}

/// What "Dxf/Hpgl Import" does to the panel of its new project (0x420300).
pub fn import_shape_panel(panel: &mut crate::model::Panel, bytes: &[u8], is_plt: bool, stem: &str, file: &str) -> Result<(), String> {
    use crate::profile::{complex_airfoil, dxf_has_3dface, import_shape, load_dxf_3d, normalise_shape};
    panel.wing_panel = false;
    panel.le_cut = crate::model::LeCut::None;
    panel.te_cut = crate::model::TeCut::Horizontal;
    panel.smooth = false;
    let text = if is_plt { String::new() } else { String::from_utf8_lossy(bytes).to_string() };
    if !is_plt && dxf_has_3dface(&text) {
        let mut d = load_dxf_3d(&text);
        if d.count > 2 {
            panel.diff_root_tip = true;
            panel.span = d.span;
            let (chord_r, _, minx_r, miny_r) = normalise_shape(&mut d.root);
            let (chord_t, _, minx_t, miny_t) = normalise_shape(&mut d.tip);
            panel.root.chord = chord_r;
            panel.tip.chord = chord_t;
            panel.sweep = minx_t - minx_r;
            panel.root.basic_height = 5.0; // constant at 0x514de0
            panel.tip.basic_height = 5.0 + miny_t - miny_r;
            let mut a = complex_airfoil(d.root, stem, false);
            a.file = file.to_string();
            panel.root.set_airfoil(a);
            let mut a = complex_airfoil(d.tip, stem, false);
            a.file = file.to_string();
            panel.tip.set_airfoil(a);
        }
        panel.sync();
        return Ok(());
    }
    let r = import_shape(bytes, is_plt).map(|s| {
        let mut a = complex_airfoil(s.points, stem, false);
        a.file = file.to_string();
        panel.root.set_airfoil(a);
        panel.root.chord = s.chord;
    });
    // the tip becomes a copy of the root (0x44fbc0)
    panel.tip = panel.root.clone();
    panel.sync();
    r
}

/// What the mouse asks of the drawing under it.
pub(crate) struct PaneNav {
    /// factor for the size of the drawing (1 = unchanged)
    pub(crate) zoom: f32,
    /// how far to move the drawing, in points
    pub(crate) pan: egui::Vec2,
    /// show the whole drawing
    pub(crate) fit: bool,
    /// where the mouse is
    pub(crate) at: Option<egui::Pos2>,
}

/// Read the mouse over a drawing pane: the wheel or a pinch zooms, a trackpad scroll or a drag
/// with the middle button moves, a double click with the middle button fits the drawing.
/// Called before the pane is drawn, so that its scroll area does not use the wheel itself.
pub(crate) fn pane_navigation(ui: &mut egui::Ui) -> PaneNav {
    let mut nav = PaneNav { zoom: 1.0, pan: egui::Vec2::ZERO, fit: false, at: None };
    if !ui.rect_contains_pointer(ui.available_rect_before_wrap()) {
        return nav;
    }
    // a wheel turns in steps (lines), a trackpad scrolls in points: remember which one it is,
    // because the movement goes on for some frames after the last event
    let key = egui::Id::new("pane_wheel_is_mouse");
    let mut mouse: bool = ui.ctx().data(|d| d.get_temp(key)).unwrap_or(true);
    ui.input_mut(|i| {
        nav.at = i.pointer.hover_pos();
        for e in &i.events {
            if let egui::Event::MouseWheel { unit, .. } = e {
                mouse = *unit != egui::MouseWheelUnit::Point;
            }
        }
        nav.zoom = i.zoom_delta(); // pinch, or the wheel with Ctrl / Cmd
        let scroll = std::mem::take(&mut i.smooth_scroll_delta);
        if mouse {
            nav.zoom *= (scroll.y * 0.004).exp();
            nav.pan.x += scroll.x; // the wheel with Shift
        } else {
            nav.pan += scroll;
        }
        if i.pointer.button_down(egui::PointerButton::Middle) {
            nav.pan += i.pointer.delta();
        }
        nav.fit = i.pointer.button_double_clicked(egui::PointerButton::Middle);
    });
    ui.ctx().data_mut(|d| d.insert_temp(key, mouse));
    if ui.input(|i| i.pointer.button_down(egui::PointerButton::Middle)) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    nav
}
