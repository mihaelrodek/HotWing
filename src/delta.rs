//! Delta wing: Make the panels of a delta wing from a few sizes.
//!
//! The window is opened from the Project menu (`app.dlg.delta`) and drawn by `show`,
//! which `dialogs::show_all` calls in both interfaces.
//!
//! In the model `Panel::sweep` is the x offset (mm, along the chord) of the tip leading edge
//! against the root leading edge, over the whole span of that panel (`Panel::tip_offset`).
//! It is not an angle. The leading edge of a straight wing is therefore a line through the
//! points (cumulative span, cumulative sweep), and the angle is `atan(sweep / span)`.

use crate::app::HotWingApp;
use crate::i18n::{tr, trd};
use crate::model::Panel;
use egui::{Color32, Pos2, Stroke};

/// How the leading-edge sweep is given.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SweepMode {
    /// Trailing edge perpendicular to the centre line (classic delta).
    TeStraight,
    /// Leading-edge sweep angle in degrees.
    Angle,
}

/// The sizes the user gives.
#[derive(Clone, Debug)]
pub struct Inputs {
    pub half_span: f64,
    pub root_chord: f64,
    pub tip_chord: f64,
    pub mode: SweepMode,
    /// Leading-edge sweep angle in degrees (used with `SweepMode::Angle`).
    pub angle: f64,
    /// Number of panels 1..=10 (used when `max_len` is `None`).
    pub panels: usize,
    /// Longest allowed panel (mm); the last panel takes the rest.
    pub max_len: Option<f64>,
    /// Washout at the tip in degrees, linear from the root.
    pub washout: f64,
}

pub const MAX_PANELS: usize = 10;

/// Why the inputs are refused. `text` is the English message.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Problem {
    Span,
    RootChord,
    TipChord,
    Angle,
    TipBehindRoot,
    PanelCount,
    MaxLen,
    TooManyBlocks,
}

impl Problem {
    pub fn text(self) -> &'static str {
        match self {
            Problem::Span => "The half span must be larger than zero.",
            Problem::RootChord => "The root chord must be larger than zero.",
            Problem::TipChord => "The tip chord must be larger than zero.",
            Problem::Angle => "The sweep angle must be between -80 and 80 degrees.",
            Problem::TipBehindRoot => "This sweep puts the tip trailing edge in front of the root leading edge.",
            Problem::PanelCount => "The number of panels must be from 1 to 10.",
            Problem::MaxLen => "The maximum block length must be larger than zero.",
            Problem::TooManyBlocks => "This block length needs more than 10 panels.",
        }
    }
}

/// One panel of the result, in the units of the model.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelSize {
    pub span: f64,
    pub root_chord: f64,
    pub tip_chord: f64,
    /// Tip leading edge x against root leading edge x (`Panel::sweep`).
    pub sweep: f64,
    pub root_washout: f64,
    pub tip_washout: f64,
}

impl Inputs {
    /// Total x offset of the tip leading edge over the half span.
    pub fn total_sweep(&self) -> f64 {
        match self.mode {
            SweepMode::TeStraight => self.root_chord - self.tip_chord,
            SweepMode::Angle => self.half_span * self.angle.to_radians().tan(),
        }
    }

    /// Leading-edge sweep angle in degrees.
    pub fn le_angle(&self) -> f64 {
        (self.total_sweep() / self.half_span).atan().to_degrees()
    }

    pub fn check(&self) -> Result<(), Problem> {
        let ok = |v: f64| v.is_finite() && v > 0.0;
        if !ok(self.half_span) {
            return Err(Problem::Span);
        }
        if !ok(self.root_chord) {
            return Err(Problem::RootChord);
        }
        if !ok(self.tip_chord) {
            return Err(Problem::TipChord);
        }
        if self.mode == SweepMode::Angle && !(self.angle.is_finite() && self.angle.abs() <= 80.0) {
            return Err(Problem::Angle);
        }
        // the tip trailing edge may not lie in front of the root leading edge
        if self.total_sweep() + self.tip_chord < 0.0 {
            return Err(Problem::TipBehindRoot);
        }
        match self.max_len {
            Some(l) if !ok(l) => return Err(Problem::MaxLen),
            None if !(1..=MAX_PANELS).contains(&self.panels) => return Err(Problem::PanelCount),
            _ => {}
        }
        if self.max_len.is_some() && self.count() > MAX_PANELS {
            return Err(Problem::TooManyBlocks);
        }
        Ok(())
    }

    /// Number of panels the inputs give.
    pub fn count(&self) -> usize {
        match self.max_len {
            Some(l) if l > 0.0 && self.half_span.is_finite() => {
                let n = (self.half_span / l - 1e-9).ceil();
                if n > 1000.0 { 1000 } else { (n as usize).max(1) }
            }
            _ => self.panels,
        }
    }

    /// Chord at distance `y` from the root.
    pub fn chord_at(&self, y: f64) -> f64 {
        self.root_chord + (self.tip_chord - self.root_chord) * y / self.half_span
    }

    /// Distances of the panel joints from the root, 0 first and the half span last.
    pub fn joints(&self) -> Vec<f64> {
        let n = self.count();
        let mut v = Vec::with_capacity(n + 1);
        v.push(0.0);
        match self.max_len {
            Some(l) => {
                for k in 1..n {
                    v.push(l * k as f64);
                }
            }
            None => {
                for k in 1..n {
                    v.push(self.half_span * k as f64 / n as f64);
                }
            }
        }
        v.push(self.half_span);
        v
    }
}

/// The panels of one half wing, root first. Pure geometry, no window and no model.
pub fn panel_sizes(inp: &Inputs) -> Result<Vec<PanelSize>, Problem> {
    inp.check()?;
    let j = inp.joints();
    let total = inp.total_sweep();
    let mut out = Vec::with_capacity(j.len() - 1);
    let mut used = 0.0;
    for k in 0..j.len() - 1 {
        let (y0, y1) = (j[k], j[k + 1]);
        // the last panel takes what is left, so the spans add up to the half span
        let span = if k + 2 == j.len() { inp.half_span - used } else { y1 - y0 };
        used += span;
        out.push(PanelSize {
            span,
            root_chord: if k == 0 { inp.root_chord } else { out_tip(&out) },
            tip_chord: if k + 2 == j.len() { inp.tip_chord } else { inp.chord_at(y1) },
            sweep: total * span / inp.half_span,
            root_washout: inp.washout * y0 / inp.half_span,
            tip_washout: if k + 2 == j.len() { inp.washout } else { inp.washout * y1 / inp.half_span },
        });
    }
    Ok(out)
}

fn out_tip(v: &[PanelSize]) -> f64 {
    v.last().map(|p| p.tip_chord).unwrap_or(0.0)
}

/// Half wing area in mm2.
pub fn half_area(inp: &Inputs) -> f64 {
    (inp.root_chord + inp.tip_chord) / 2.0 * inp.half_span
}

/// The model panels for `sizes`, copied from `template` (profile, cuts, margins, dihedral).
pub fn make_panels(template: &Panel, sizes: &[PanelSize], foam: f64) -> Vec<Panel> {
    let root0 = template.root.clone();
    let c0 = root0.chord.max(1e-9);
    // margins follow the chord, as the elliptical wing tool does
    let scale = |m: f64, c: f64| if m <= 0.0 { m } else { m * c / c0 };
    let mut out: Vec<Panel> = Vec::new();
    for s in sizes {
        let mut p = template.clone();
        p.wing_panel = true;
        p.x_centered = false;
        p.foam_thickness = foam;
        p.span = s.span;
        p.sweep = s.sweep;
        p.root = root0.clone();
        p.root.chord = s.root_chord;
        p.root.washout = s.root_washout;
        p.root.le_margin = scale(root0.le_margin, s.root_chord);
        p.root.te_margin = scale(root0.te_margin, s.root_chord);
        p.tip = root0.clone();
        p.tip.chord = s.tip_chord;
        p.tip.washout = s.tip_washout;
        p.tip.le_margin = scale(root0.le_margin, s.tip_chord);
        p.tip.te_margin = scale(root0.te_margin, s.tip_chord);
        p.diff_root_tip = s.root_chord != s.tip_chord || s.root_washout != s.tip_washout;
        if !p.diff_root_tip {
            p.tip = p.root.clone();
        }
        if let Some(prev) = out.last() {
            // a panel starts with the tip section of the one before it
            p.root.le_margin = prev.tip.le_margin;
            p.root.te_margin = prev.tip.te_margin;
        }
        out.push(p);
    }
    out
}

/// What the open window holds while the user works in it.
pub struct State {
    pub inp: Inputs,
    pub foam: f64,
    pub limit_len: bool,
    pub max_len: f64,
}

impl State {
    pub fn new(app: &HotWingApp) -> State {
        let ps = &app.project.panels;
        let span: f64 = ps.iter().map(|p| p.span).sum();
        let root = ps.first().map(|p| p.root.chord).unwrap_or(400.0);
        let tip = ps.last().map(|p| p.tip_section().chord).unwrap_or(100.0);
        let cur = app.project.panel();
        let r = |v: f64| (v * 10.0).round() / 10.0;
        // a rectangular project gives no delta: propose a tip a third of the root
        let tip = if (tip - root).abs() < 1e-9 { root / 3.0 } else { tip };
        State {
            inp: Inputs {
                half_span: if span > 0.0 { r(span) } else { 500.0 },
                root_chord: if root > 0.0 { r(root) } else { 400.0 },
                tip_chord: if tip > 0.0 { r(tip) } else { 100.0 },
                mode: SweepMode::TeStraight,
                angle: 30.0,
                panels: ps.len().clamp(1, MAX_PANELS),
                max_len: None,
                washout: 0.0,
            },
            foam: cur.foam_thickness,
            limit_len: false,
            max_len: 250.0,
        }
    }

    fn inputs(&self) -> Inputs {
        let mut i = self.inp.clone();
        i.max_len = if self.limit_len { Some(self.max_len) } else { None };
        i
    }
}

fn drag(ui: &mut egui::Ui, v: &mut f64, suffix: &str, lo: f64, hi: f64) {
    ui.add(egui::DragValue::new(v).speed(1.0).range(lo..=hi).max_decimals(2).suffix(suffix));
}

/// Top view of the half wing: root at the left, tip at the right, leading edge at the top.
fn draw(ui: &mut egui::Ui, inp: &Inputs, valid: bool) {
    let modern = crate::theme::is_modern();
    let (bg, ink, joint, fill, grid) = if modern {
        let p = crate::theme::modern();
        (p.canvas, p.canvas_ink, p.accent_hover, p.accent_soft, p.canvas_grid)
    } else {
        (Color32::WHITE, Color32::BLACK, Color32::from_rgb(0, 0, 255), Color32::from_rgb(225, 232, 250), Color32::from_rgb(150, 150, 150))
    };
    let (resp, painter) = ui.allocate_painter(egui::vec2(440.0, 270.0), egui::Sense::hover());
    let r = resp.rect;
    painter.rect_filled(r, 0.0, bg);
    painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, grid), egui::StrokeKind::Inside);
    if !valid {
        return;
    }
    let total = inp.total_sweep();
    let (b, cr, ct) = (inp.half_span, inp.root_chord, inp.tip_chord);
    let (xmin, xmax) = ((0.0_f64).min(total), cr.max(total + ct));
    let m = 24.0_f32;
    let s = ((r.width() - 2.0 * m) as f64 / b).min((r.height() - 2.0 * m) as f64 / (xmax - xmin).max(1e-9)) as f32;
    let ox = r.left() + m + ((r.width() - 2.0 * m) - b as f32 * s) / 2.0;
    let oy = r.top() + m + ((r.height() - 2.0 * m) - (xmax - xmin) as f32 * s) / 2.0;
    let pt = |y: f64, x: f64| Pos2::new(ox + y as f32 * s, oy + (x - xmin) as f32 * s);
    let outline = [pt(0.0, 0.0), pt(b, total), pt(b, total + ct), pt(0.0, cr)];
    painter.add(egui::Shape::convex_polygon(outline.to_vec(), fill, Stroke::NONE));
    // centre line (the root edge)
    painter.line_segment([pt(0.0, xmin - 0.04 * (xmax - xmin)), pt(0.0, xmax + 0.04 * (xmax - xmin))], Stroke::new(1.0_f32, grid));
    let font = egui::FontId::proportional(11.0);
    let j = inp.joints();
    for (k, &y) in j.iter().enumerate() {
        let le = inp.total_sweep() * y / b;
        painter.line_segment([pt(y, le), pt(y, le + inp.chord_at(y))], Stroke::new(1.0_f32, joint));
        if k + 1 < j.len() {
            let ym = (y + j[k + 1]) / 2.0;
            let lm = total * ym / b + inp.chord_at(ym) / 2.0;
            painter.text(pt(ym, lm), egui::Align2::CENTER_CENTER, format!("T{}", k + 1), font.clone(), ink);
        }
    }
    painter.line_segment([pt(0.0, 0.0), pt(b, total)], Stroke::new(2.0_f32, ink));
    painter.line_segment([pt(0.0, cr), pt(b, total + ct)], Stroke::new(2.0_f32, ink));
    painter.line_segment([pt(b, total), pt(b, total + ct)], Stroke::new(1.0_f32, ink));
    painter.text(pt(0.0, 0.0) + egui::vec2(4.0, -3.0), egui::Align2::LEFT_BOTTOM, tr("Leading edge"), font.clone(), ink);
    painter.text(pt(0.0, cr) + egui::vec2(4.0, 3.0), egui::Align2::LEFT_TOP, tr("Trailing edge"), font.clone(), ink);
    painter.text(Pos2::new(r.left() + 4.0, r.bottom() - 3.0), egui::Align2::LEFT_BOTTOM, tr("Root"), font.clone(), ink);
    painter.text(Pos2::new(r.right() - 4.0, r.bottom() - 3.0), egui::Align2::RIGHT_BOTTOM, tr("Tip"), font, ink);
}

/// Draw the window when it is open.
pub fn show(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut st) = app.dlg.delta.take() else { return };
    let mut open = true;
    let mut close = false;
    let mut apply = false;
    crate::dialogs::feature_window(ctx, "Delta wing").open(&mut open).show(ctx, |ui| {
        crate::dialogs::feature_sheet(ui);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(250.0);
                egui::Grid::new("delta_in").num_columns(2).show(ui, |ui| {
                    ui.label(tr("Half-span (mm)"));
                    drag(ui, &mut st.inp.half_span, " mm", 0.0, 100000.0);
                    ui.end_row();
                    ui.label(tr("Root chord (mm)"));
                    drag(ui, &mut st.inp.root_chord, " mm", 0.0, 100000.0);
                    ui.end_row();
                    ui.label(tr("Tip chord (mm)"));
                    drag(ui, &mut st.inp.tip_chord, " mm", 0.0, 100000.0);
                    ui.end_row();
                    ui.label(tr("Washout (deg)"));
                    drag(ui, &mut st.inp.washout, " deg", -30.0, 30.0);
                    ui.end_row();
                    ui.label(tr("Foam Thickness (mm)"));
                    drag(ui, &mut st.foam, " mm", 1.0, 1000.0);
                    ui.end_row();
                });
                ui.add_space(4.0);
                ui.label(tr("Leading edge sweep"));
                ui.radio_value(&mut st.inp.mode, SweepMode::TeStraight, tr("Trailing edge straight"));
                ui.horizontal(|ui| {
                    ui.radio_value(&mut st.inp.mode, SweepMode::Angle, tr("Angle"));
                    ui.add_enabled_ui(st.inp.mode == SweepMode::Angle, |ui| {
                        drag(ui, &mut st.inp.angle, " deg", -89.0, 89.0);
                    });
                });
                ui.add_space(4.0);
                ui.label(tr("Panels"));
                ui.horizontal(|ui| {
                    ui.label(tr("Number of panels"));
                    ui.add_enabled_ui(!st.limit_len, |ui| {
                        ui.add(egui::DragValue::new(&mut st.inp.panels).range(1..=MAX_PANELS));
                    });
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut st.limit_len, tr("Maximum block length"));
                    ui.add_enabled_ui(st.limit_len, |ui| {
                        drag(ui, &mut st.max_len, " mm", 0.0, 100000.0);
                    });
                });
            });
            let inp = st.inputs();
            let res = panel_sizes(&inp);
            ui.vertical(|ui| {
                draw(ui, &inp, res.is_ok());
                ui.add_space(4.0);
                match &res {
                    Ok(_) => {
                        let area = half_area(&inp) * 2.0 / 10000.0;
                        let mean = (inp.root_chord + inp.tip_chord) / 2.0;
                        let ar = 2.0 * inp.half_span / mean;
                        egui::Grid::new("delta_fig").num_columns(4).spacing([16.0, 2.0]).show(ui, |ui| {
                            ui.label(tr("Wing area (dm2)"));
                            ui.label(format!("{area:.2}"));
                            ui.label(tr("Mean chord (mm)"));
                            ui.label(format!("{mean:.1}"));
                            ui.end_row();
                            ui.label(tr("Aspect ratio"));
                            ui.label(format!("{ar:.2}"));
                            ui.label(tr("Leading edge sweep (deg)"));
                            ui.label(format!("{:.1}", inp.le_angle()));
                            ui.end_row();
                        });
                        if st.limit_len {
                            ui.label(trd(&format!("Number of panels: {}", inp.count())));
                        }
                    }
                    Err(e) => {
                        let c = if crate::theme::is_modern() { crate::theme::modern().danger } else { Color32::from_rgb(200, 0, 0) };
                        ui.colored_label(c, tr(e.text()));
                    }
                }
            });
        });
        let valid = st.inputs().check().is_ok();
        let (ok, cancel) = crate::dialogs::feature_ok_cancel_if(ui, valid);
        apply = ok && valid;
        close = apply || cancel || ui.input(|i| i.key_pressed(egui::Key::Escape));
    });
    if apply {
        if let Ok(sizes) = panel_sizes(&st.inputs()) {
            let tpl = app.project.panel().clone();
            app.project.panels = make_panels(&tpl, &sizes, st.foam);
            app.project.current = 0;
            app.changed();
        }
    }
    if open && !close {
        app.dlg.delta = Some(st);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inp(n: usize) -> Inputs {
        Inputs { half_span: 600.0, root_chord: 400.0, tip_chord: 100.0, mode: SweepMode::TeStraight, angle: 30.0, panels: n, max_len: None, washout: 0.0 }
    }

    fn build(i: &Inputs) -> Vec<Panel> {
        make_panels(&Panel::default(), &panel_sizes(i).unwrap(), 50.0)
    }

    #[test]
    fn spans_and_chords_chain() {
        for n in 1..=10 {
            let i = inp(n);
            let s = panel_sizes(&i).unwrap();
            assert_eq!(s.len(), n);
            assert_eq!(s.iter().map(|p| p.span).sum::<f64>(), 600.0);
            assert_eq!(s[0].root_chord, 400.0);
            assert_eq!(s[n - 1].tip_chord, 100.0);
            for k in 1..n {
                assert_eq!(s[k].root_chord, s[k - 1].tip_chord);
            }
            let ps = build(&i);
            for k in 1..n {
                assert_eq!(ps[k].root.chord, ps[k - 1].tip_section().chord);
            }
        }
    }

    #[test]
    fn te_straight_same_x() {
        for n in [1, 3, 7] {
            let ps = build(&inp(n));
            let mut le = 0.0;
            for p in &ps {
                le += p.tip_offset();
                let te = le + p.tip_section().chord;
                assert!((te - 400.0).abs() < 1e-9, "te {te}");
            }
        }
    }

    #[test]
    fn angle_line() {
        let mut i = inp(5);
        i.mode = SweepMode::Angle;
        i.angle = 35.0;
        let ps = build(&i);
        let (mut y, mut x) = (0.0, 0.0);
        for p in &ps {
            y += p.span;
            x += p.tip_offset();
            assert!((x / y).atan().to_degrees() - 35.0 < 1e-9 && (x / y).atan().to_degrees() - 35.0 > -1e-9);
        }
        assert!((y - 600.0).abs() < 1e-9);
    }

    #[test]
    fn area() {
        for n in 1..=10 {
            let ps = build(&inp(n));
            let a: f64 = ps.iter().map(|p| (p.root.chord + p.tip_section().chord) / 2.0 * p.span).sum();
            assert!((a - 250.0 * 600.0).abs() < 1e-6);
        }
        assert_eq!(half_area(&inp(3)), 150000.0);
    }

    #[test]
    fn refused() {
        let bad = |f: &dyn Fn(&mut Inputs)| {
            let mut i = inp(3);
            f(&mut i);
            assert!(panel_sizes(&i).is_err());
        };
        bad(&|i| i.half_span = 0.0);
        bad(&|i| i.root_chord = -1.0);
        bad(&|i| i.tip_chord = -5.0);
        bad(&|i| i.tip_chord = 0.0);
        bad(&|i| i.panels = 0);
        bad(&|i| i.panels = 11);
        bad(&|i| i.max_len = Some(0.0));
        bad(&|i| i.max_len = Some(10.0));
        bad(&|i| {
            i.mode = SweepMode::Angle;
            i.angle = -85.0;
        });
        bad(&|i| {
            i.mode = SweepMode::Angle;
            i.angle = -75.0;
            i.half_span = 1000.0;
        });
        assert!(panel_sizes(&inp(3)).is_ok());
        // tip chord larger than root is allowed
        let mut i = inp(3);
        i.tip_chord = 500.0;
        assert!(panel_sizes(&i).is_ok());
    }

    #[test]
    fn max_block_length() {
        let mut i = inp(1);
        i.max_len = Some(250.0);
        let s = panel_sizes(&i).unwrap();
        assert_eq!(s.len(), 3);
        assert!(s.iter().all(|p| p.span <= 250.0 + 1e-9));
        assert_eq!(s[2].span, 100.0);
        assert_eq!(s.iter().map(|p| p.span).sum::<f64>(), 600.0);
        i.max_len = Some(300.0);
        let s = panel_sizes(&i).unwrap();
        assert_eq!(s.len(), 2);
        assert!(s.iter().all(|p| p.span <= 300.0));
    }

    #[test]
    fn washout_linear() {
        let mut i = inp(4);
        i.washout = -3.0;
        let s = panel_sizes(&i).unwrap();
        assert_eq!(s[0].root_washout, 0.0);
        assert_eq!(s[3].tip_washout, -3.0);
        assert!((s[1].tip_washout + 1.5).abs() < 1e-12);
    }
}
