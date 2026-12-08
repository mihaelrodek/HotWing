//! Mass and volume: Area, volume and mass of the foam wing.
//!
//! The window is opened from the Project menu (`app.dlg.mass`) and drawn by `show`,
//! which `dialogs::show_all` calls in both interfaces.

use crate::app::HotWingApp;
use crate::i18n::tr;
use crate::model::{Panel, PlacedSection};
use crate::profile::{closed_curve, signed_area};

/// Default foam density in kg/m3.
pub const DEFAULT_DENSITY: f64 = 30.0;

/// What the open window holds while the user works in it.
pub struct State {
    /// Foam density in kg/m3.
    pub density: f64,
}

impl State {
    pub fn new(_app: &HotWingApp) -> State {
        State { density: DEFAULT_DENSITY }
    }
}

/// Figures of one panel, or a sum of panels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Figures {
    /// Span in mm (zero for sums).
    pub span: f64,
    /// Plan area in dm2.
    pub plan_dm2: f64,
    /// Foam volume in cm3.
    pub volume_cm3: f64,
    /// Foam mass in g.
    pub mass_g: f64,
}

impl std::ops::Add for Figures {
    type Output = Figures;
    fn add(self, o: Figures) -> Figures {
        Figures {
            span: 0.0,
            plan_dm2: self.plan_dm2 + o.plan_dm2,
            volume_cm3: self.volume_cm3 + o.volume_cm3,
            mass_g: self.mass_g + o.mass_g,
        }
    }
}

/// Area inside a placed section outline in mm2.
pub fn section_area(s: &PlacedSection) -> f64 {
    signed_area(&closed_curve(&s.upper, &s.lower)).abs()
}

/// Chord of a placed section in mm: x extent of its outline.
#[cfg_attr(not(test), allow(dead_code))]
pub fn section_chord(s: &PlacedSection) -> f64 {
    let pts = s.upper.iter().chain(s.lower.iter());
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for p in pts {
        lo = lo.min(p[0]);
        hi = hi.max(p[0]);
    }
    if lo > hi { 0.0 } else { hi - lo }
}

/// Foam volume in cm3 of a frustum with end areas `a1`, `a2` (mm2) and length `span` (mm).
pub fn frustum_volume_cm3(a1: f64, a2: f64, span: f64) -> f64 {
    span * (a1 + a2 + (a1 * a2).sqrt()) / 3.0 / 1000.0
}

/// Foam mass in g for a volume in cm3 and a density in kg/m3.
pub fn mass_g(volume_cm3: f64, density: f64) -> f64 {
    volume_cm3 * density / 1000.0
}

/// Volume in cm3 of the foam that the lightening holes of the panel take away. Only the holes
/// that are cut count: active ones that pass the fit check.
pub fn holes_volume_cm3(p: &Panel, root: &PlacedSection, tip: &PlacedSection) -> f64 {
    let bad: Vec<usize> = p.hole_problems().iter().map(|(i, _)| *i).collect();
    let area = |g: crate::model::HoleGeo| std::f64::consts::PI * g.r * g.r + 4.0 * g.half * g.r;
    p.holes
        .iter()
        .enumerate()
        .filter(|(i, h)| h.active && !bad.contains(i))
        .map(|(_, h)| frustum_volume_cm3(area(p.hole_geo(root, h, false)), area(p.hole_geo(tip, h, true)), p.span))
        .sum()
}

/// Figures of one panel at the given foam density.
pub fn panel_figures(p: &Panel, density: f64) -> Figures {
    let root = p.place(false);
    let tip = p.place(true);
    let a1 = section_area(&root);
    let a2 = section_area(&tip);
    let volume_cm3 = frustum_volume_cm3(a1, a2, p.span) - holes_volume_cm3(p, &root, &tip);
    Figures {
        span: p.span,
        plan_dm2: p.area_dm2(),
        volume_cm3,
        mass_g: mass_g(volume_cm3, density),
    }
}

/// Figures of every panel, the half wing (their sum) and the whole wing (twice the half).
pub fn wing_figures(panels: &[Panel], density: f64) -> (Vec<Figures>, Figures, Figures) {
    let rows: Vec<Figures> = panels.iter().map(|p| panel_figures(p, density)).collect();
    let half = rows.iter().fold(Figures::default(), |acc, f| acc + *f);
    let whole = Figures {
        span: 0.0,
        plan_dm2: half.plan_dm2 * 2.0,
        volume_cm3: half.volume_cm3 * 2.0,
        mass_g: half.mass_g * 2.0,
    };
    (rows, half, whole)
}

/// Draw the window when it is open.
pub fn show(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(st) = app.dlg.mass.as_mut() else {
        return;
    };
    let (rows, half, whole) = wing_figures(&app.project.panels, st.density);
    let mut open = true;
    let mut close = false;
    crate::dialogs::feature_window(ctx, "Mass and volume").open(&mut open).show(ctx, |ui| {
        crate::dialogs::feature_sheet(ui);
        ui.horizontal(|ui| {
            ui.label(tr("Foam density (kg/m3)"));
            ui.add(egui::DragValue::new(&mut st.density).range(5.0..=200.0).speed(0.5).max_decimals(1));
        });
        ui.add_space(8.0);
        egui::Grid::new("mass_volume_grid").striped(true).num_columns(5).spacing([16.0, 4.0]).show(ui, |ui| {
            ui.strong(tr("Panel"));
            right(ui, |ui| ui.strong(tr("Span (mm)")));
            right(ui, |ui| ui.strong(tr("Plan area (dm2)")));
            right(ui, |ui| ui.strong(tr("Volume (cm3)")));
            right(ui, |ui| ui.strong(tr("Mass (g)")));
            ui.end_row();
            for (i, f) in rows.iter().enumerate() {
                ui.label(format!("{}", i + 1));
                figure_cells(ui, f, false);
            }
            ui.strong(tr("Half wing"));
            figure_cells(ui, &half, true);
            ui.strong(tr("Whole wing"));
            figure_cells(ui, &whole, true);
        });
        ui.add_space(8.0);
        ui.label(tr("The mass is the foam only, without skin, spars, glue or equipment."));
        ui.add_space(8.0);
        if crate::dialogs::feature_close(ui) {
            close = true;
        }
    });
    if !open || close {
        app.dlg.mass = None;
    }
}

/// Right-aligned grid cell.
fn right(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> egui::Response) {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        add(ui);
    });
}

/// The four number cells of a row: span, plan area, volume, mass. Totals leave the span empty.
fn figure_cells(ui: &mut egui::Ui, f: &Figures, total: bool) {
    if total {
        right(ui, |ui| ui.label(""));
    } else {
        right(ui, |ui| ui.label(format!("{:.1}", f.span)));
    }
    right(ui, |ui| ui.label(format!("{:.1}", f.plan_dm2)));
    let vol = if f.volume_cm3 > 100.0 { format!("{:.0}", f.volume_cm3) } else { format!("{:.1}", f.volume_cm3) };
    right(ui, |ui| ui.label(vol));
    right(ui, |ui| ui.label(format!("{:.1}", f.mass_g)));
    ui.end_row();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, rel: f64) -> bool {
        (a - b).abs() <= rel * b.abs().max(1e-9)
    }

    /// Panel with a constant chord (default: 150 mm chord, 300 mm span).
    fn constant_panel() -> Panel {
        Panel::default()
    }

    /// Panel with a tip chord half the root chord, same profile.
    fn tapered_panel() -> Panel {
        let mut p = Panel::default();
        p.diff_root_tip = true;
        p.tip = p.root.clone();
        p.tip.chord = p.root.chord / 2.0;
        p
    }

    #[test]
    fn constant_chord_plan_area_and_volume() {
        let p = constant_panel();
        let f = panel_figures(&p, DEFAULT_DENSITY);
        assert!(close(f.plan_dm2, p.root.chord * p.span / 10000.0, 1e-9));
        let a = section_area(&p.place(false));
        assert!(close(section_chord(&p.place(false)), 150.0, 1e-9));
        assert!(close(f.volume_cm3, a * p.span / 1000.0, 1e-6));
    }

    #[test]
    fn default_panel_is_4_5_dm2() {
        let f = panel_figures(&Panel::default(), DEFAULT_DENSITY);
        assert!(close(f.plan_dm2, 4.5, 1e-9));
    }

    #[test]
    fn half_chord_tip_has_quarter_area_and_frustum_volume() {
        let p = tapered_panel();
        let a1 = section_area(&p.place(false));
        let a2 = section_area(&p.place(true));
        assert!(close(a2, a1 / 4.0, 0.01), "a1={a1} a2={a2}");
        assert!(close(section_chord(&p.place(true)), 75.0, 1e-6));
        let f = panel_figures(&p, DEFAULT_DENSITY);
        let expected = p.span * a1 * (1.0 + 0.25 + 0.5) / 3.0 / 1000.0;
        assert!(close(f.volume_cm3, expected, 0.01), "{} vs {}", f.volume_cm3, expected);
    }

    #[test]
    fn mass_doubles_with_density() {
        let p = tapered_panel();
        let m1 = panel_figures(&p, 30.0).mass_g;
        let m2 = panel_figures(&p, 60.0).mass_g;
        assert!(close(m2, 2.0 * m1, 1e-9));
    }

    #[test]
    fn totals_are_sums_and_whole_wing_is_twice_half() {
        let panels = vec![constant_panel(), tapered_panel()];
        let (rows, half, whole) = wing_figures(&panels, DEFAULT_DENSITY);
        assert_eq!(rows.len(), 2);
        let sum_plan = rows[0].plan_dm2 + rows[1].plan_dm2;
        let sum_vol = rows[0].volume_cm3 + rows[1].volume_cm3;
        let sum_mass = rows[0].mass_g + rows[1].mass_g;
        assert!(close(half.plan_dm2, sum_plan, 1e-9));
        assert!(close(half.volume_cm3, sum_vol, 1e-9));
        assert!(close(half.mass_g, sum_mass, 1e-9));
        assert!(close(whole.plan_dm2, 2.0 * half.plan_dm2, 1e-9));
        assert!(close(whole.volume_cm3, 2.0 * half.volume_cm3, 1e-9));
        assert!(close(whole.mass_g, 2.0 * half.mass_g, 1e-9));
    }

    #[test]
    fn mass_formula_units() {
        // 1000 cm3 of foam at 30 kg/m3 is 30 g
        assert!(close(mass_g(1000.0, 30.0), 30.0, 1e-12));
        assert!(close(frustum_volume_cm3(100.0, 100.0, 1000.0), 100.0, 1e-12));
    }

    /// A round lightening hole takes its cylinder out of the volume; a hole that does not
    /// fit is not cut and takes nothing.
    #[test]
    fn holes_make_the_panel_lighter() {
        let mut p = Panel::default();
        let solid = panel_figures(&p, 30.0);
        p.holes.push(crate::model::Hole { root_height: 8.0, ..Default::default() });
        assert!(p.hole_problems().is_empty());
        let holed = panel_figures(&p, 30.0);
        let cylinder = std::f64::consts::PI * 4.0 * 4.0 * p.span / 1000.0;
        assert!((solid.volume_cm3 - holed.volume_cm3 - cylinder).abs() < 1e-6);
        p.holes[0].root_height = 80.0;
        assert!(!p.hole_problems().is_empty());
        assert_eq!(panel_figures(&p, 30.0).volume_cm3, solid.volume_cm3);
    }
}
