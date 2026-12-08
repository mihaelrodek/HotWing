//! Profile library: Choose a profile for the root or the tip: a NACA profile from its numbers, or a file from the profile folder.
//!
//! The window is opened from the Project menu (`app.dlg.airfoils`) and drawn by `show`,
//! which `dialogs::show_all` calls in both interfaces.

use crate::app::HotWingApp;
use crate::i18n::{tr, trd};
use crate::profile::{naca_from_digits, Airfoil};
use egui::{Color32, Pos2, Sense, Shape, Stroke, Vec2};
use std::path::{Path, PathBuf};

const PRESETS: [&str; 10] = ["0006", "0009", "0012", "0015", "2412", "4412", "4415", "6409", "23012", "23015"];

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Naca,
    Folder,
}

#[derive(Clone, Copy, PartialEq)]
enum Target {
    Root,
    Tip,
    Both,
}

/// One profile file of the folder: loaded, or the reason it failed.
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub result: Result<Airfoil, String>,
}

/// What the open window holds while the user works in it.
pub struct State {
    source: Source,
    digits: String,
    naca: Result<Airfoil, String>,
    dir: String,
    entries: Vec<Entry>,
    search: String,
    selected: Option<usize>,
    target: Target,
}

/// The `.dat` and `.cor` files of a folder, read once, sorted by name (case-insensitive).
/// Files that fail to load stay in the list with their error.
pub fn list_folder(dir: &Path) -> Vec<Entry> {
    let mut v = Vec::new();
    let Ok(rd) = std::fs::read_dir(dir) else { return v };
    for e in rd.flatten() {
        let path = e.path();
        let ext = path.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        if !path.is_file() || (ext != "dat" && ext != "cor") {
            continue;
        }
        let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let result = match std::fs::read(&path) {
            Ok(b) => crate::profile::load_coordinates(&String::from_utf8_lossy(&b), &name),
            Err(_) => Err("Unable to Open file for Reading".to_string()),
        };
        v.push(Entry { name, path, result });
    }
    v.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.name.cmp(&b.name)));
    v
}

/// Indices of the entries whose name contains `q`, ignoring case.
pub fn filter_entries(entries: &[Entry], q: &str) -> Vec<usize> {
    let q = q.trim().to_lowercase();
    (0..entries.len()).filter(|&i| q.is_empty() || entries[i].name.to_lowercase().contains(&q)).collect()
}

impl State {
    pub fn new(app: &HotWingApp) -> State {
        let dir = app.settings.profile_dir.clone();
        let p = app.project.panel();
        let same = !p.diff_root_tip || p.root.airfoil == p.tip.airfoil;
        let entries = list_folder(Path::new(&dir));
        let selected = entries.iter().position(|e| e.result.is_ok());
        State {
            source: Source::Naca,
            digits: "2412".into(),
            naca: naca_from_digits("2412"),
            entries,
            dir,
            search: String::new(),
            selected,
            target: if same { Target::Both } else { Target::Root },
        }
    }

    fn reload(&mut self) {
        self.entries = list_folder(Path::new(&self.dir));
        self.selected = self.entries.iter().position(|e| e.result.is_ok());
    }

    /// The profile shown in the preview and applied by OK.
    fn current(&self) -> Option<&Airfoil> {
        match self.source {
            Source::Naca => self.naca.as_ref().ok(),
            Source::Folder => self.selected.and_then(|i| self.entries.get(i)).and_then(|e| e.result.as_ref().ok()),
        }
    }
}

/// Put the profile on the root, the tip or both, as the "Root profile..." action does.
fn apply(app: &mut HotWingApp, a: &Airfoil, target: Target) {
    let panel = app.project.panel_mut();
    match target {
        Target::Root => {
            panel.root.set_airfoil(a.clone());
            panel.sync();
        }
        Target::Tip => {
            panel.diff_root_tip = true;
            panel.tip.set_airfoil(a.clone());
        }
        Target::Both => {
            panel.root.set_airfoil(a.clone());
            if panel.diff_root_tip {
                panel.tip.set_airfoil(a.clone());
            }
            panel.sync();
        }
    }
    app.changed();
}

fn draw_preview(ui: &mut egui::Ui, a: &Airfoil) {
    let modern = crate::theme::is_modern();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(560.0, 190.0), Sense::hover());
    let painter = ui.painter_at(rect);
    let (bg, edge, grid, up, lo, mean) = if modern {
        let p = crate::theme::modern();
        (p.canvas, p.border, p.canvas_grid, p.upper, p.lower, p.text_muted)
    } else {
        (Color32::WHITE, Color32::GRAY, Color32::from_gray(225), Color32::RED, Color32::from_rgb(0, 170, 0), Color32::GRAY)
    };
    painter.rect_filled(rect, 4.0, bg);
    painter.rect_stroke(rect, 4.0, Stroke::new(1.0_f32, edge), egui::StrokeKind::Inside);
    let all = || a.upper.iter().chain(a.lower.iter());
    let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for p in all() {
        x0 = x0.min(p[0]);
        x1 = x1.max(p[0]);
        y0 = y0.min(p[1]);
        y1 = y1.max(p[1]);
    }
    if !(x1 > x0) {
        return;
    }
    let m = 14.0_f32;
    let inner = rect.shrink(m);
    let s = (inner.width() as f64 / (x1 - x0)).min(inner.height() as f64 / (y1 - y0).max(0.02));
    let cx = inner.center().x as f64 - s * (x0 + x1) / 2.0;
    let cy = inner.center().y as f64 + s * (y0 + y1) / 2.0;
    let map = |p: &[f64; 2]| Pos2::new((cx + s * p[0]) as f32, (cy - s * p[1]) as f32);
    // chord line and a light grid at every tenth of the chord
    for k in 0..=10 {
        let x = x0 + (x1 - x0) * k as f64 / 10.0;
        painter.vline(map(&[x, 0.0]).x, rect.y_range(), Stroke::new(1.0_f32, grid));
    }
    painter.hline(rect.x_range(), map(&[0.0, 0.0]).y, Stroke::new(1.0_f32, grid));
    let mean_pts: Vec<Pos2> = a.mean_line().iter().map(map).collect();
    if mean_pts.len() > 1 {
        painter.extend(Shape::dashed_line(&mean_pts, Stroke::new(1.0_f32, mean), 5.0, 4.0));
    }
    let w: f32 = if modern { 2.0 } else { 1.5 };
    painter.add(Shape::line(a.upper.iter().map(map).collect(), Stroke::new(w, up)));
    painter.add(Shape::line(a.lower.iter().map(map).collect(), Stroke::new(w, lo)));
}

/// Draw the window when it is open.
pub fn show(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut st) = app.dlg.airfoils.take() else { return };
    let mut open = true;
    let mut ok = false;
    let mut cancel = false;
    let mut save_dir = false;
    crate::dialogs::feature_window(ctx, "Profile library").open(&mut open).show(ctx, |ui| {
        crate::dialogs::feature_sheet(ui);
        ui.set_min_width(560.0);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut st.source, Source::Naca, tr("NACA"));
            ui.selectable_value(&mut st.source, Source::Folder, tr("Folder"));
        });
        ui.add_space(4.0);
        match st.source {
            Source::Naca => {
                ui.horizontal(|ui| {
                    ui.label(tr("Digits"));
                    let r = ui.add(egui::TextEdit::singleline(&mut st.digits).desired_width(80.0).char_limit(5));
                    if r.changed() {
                        st.naca = naca_from_digits(&st.digits);
                    }
                    if let Err(e) = &st.naca {
                        ui.colored_label(ui.visuals().error_fg_color, trd(e));
                    }
                });
                ui.label(tr("Common profiles"));
                ui.horizontal_wrapped(|ui| {
                    for p in PRESETS {
                        if ui.selectable_label(st.digits == p, p).clicked() {
                            st.digits = p.to_string();
                            st.naca = naca_from_digits(p);
                        }
                    }
                });
            }
            Source::Folder => {
                ui.horizontal(|ui| {
                    ui.label(tr("Search"));
                    ui.add(egui::TextEdit::singleline(&mut st.search).desired_width(160.0));
                    if ui.button(tr("Choose folder...")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().pick_folder() {
                            st.dir = p.to_string_lossy().to_string();
                            st.reload();
                            save_dir = true;
                        }
                    }
                });
                ui.add(egui::Label::new(egui::RichText::new(st.dir.clone()).weak()).truncate());
                let shown = filter_entries(&st.entries, &st.search);
                egui::ScrollArea::vertical().max_height(150.0).auto_shrink([false, true]).show(ui, |ui| {
                    ui.set_min_width(540.0);
                    if shown.is_empty() {
                        ui.label(tr("No profile files found"));
                    }
                    for &i in &shown {
                        let e = &st.entries[i];
                        let (text, bad) = match &e.result {
                            Ok(_) => (e.name.clone(), false),
                            Err(_) => (format!("{}  ({})", e.name, tr("cannot be read")), true),
                        };
                        let mut rt = egui::RichText::new(text);
                        if bad {
                            rt = rt.color(ui.visuals().error_fg_color);
                        }
                        let r = ui.selectable_label(st.selected == Some(i), rt);
                        if r.clicked() {
                            st.selected = Some(i);
                        }
                        if bad {
                            if let Err(msg) = &e.result {
                                r.on_hover_text(trd(msg));
                            }
                        }
                    }
                });
            }
        }
        ui.add_space(6.0);
        match st.current() {
            Some(a) => {
                draw_preview(ui, a);
                let (c, t) = a.camber_thickness();
                ui.horizontal(|ui| {
                    ui.strong(a.name.clone());
                    ui.label(trd(&format!("Thickness {:.2} %", t * 100.0)));
                    ui.label(trd(&format!("Camber {:.2} %", c * 100.0)));
                });
            }
            None => {
                ui.allocate_exact_size(Vec2::new(560.0, 190.0), Sense::hover());
                ui.label(tr("Select a profile"));
            }
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(tr("Apply to"));
            ui.selectable_value(&mut st.target, Target::Root, tr("Root"));
            ui.selectable_value(&mut st.target, Target::Tip, tr("Tip"));
            ui.selectable_value(&mut st.target, Target::Both, tr("Both"));
        });
        let (o, c) = crate::dialogs::feature_ok_cancel(ui);
        ok = o;
        cancel = c;
    });
    if save_dir {
        app.settings.profile_dir = st.dir.clone();
        let _ = app.settings.save();
    }
    let mut keep = open && !cancel;
    if ok {
        if let Some(a) = st.current().cloned() {
            apply(app, &a, st.target);
            keep = false;
        }
    }
    if keep {
        app.dlg.airfoils = Some(st);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dat(name: &str) -> String {
        let a = crate::profile::naca4(0.02, 0.4, 0.12, name);
        a.to_dat()
    }

    #[test]
    fn folder_listing_and_filter() {
        let dir = std::env::temp_dir().join(format!("hw_airfoils_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("b_Clark.dat"), dat("Clark")).unwrap();
        std::fs::write(dir.join("A_naca.DAT"), dat("A")).unwrap();
        std::fs::write(dir.join("c_broken.dat"), "not a profile\n").unwrap();
        std::fs::write(dir.join("notes.txt"), "hello").unwrap();
        let v = list_folder(&dir);
        assert_eq!(v.len(), 3);
        assert_eq!(v.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["A_naca.DAT", "b_Clark.dat", "c_broken.dat"]);
        assert_eq!(v.iter().filter(|e| e.result.is_ok()).count(), 2);
        assert!(v[2].result.is_err());
        assert_eq!(filter_entries(&v, "CLARK"), vec![1]);
        assert_eq!(filter_entries(&v, "a_N"), vec![0]);
        assert_eq!(filter_entries(&v, "").len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
