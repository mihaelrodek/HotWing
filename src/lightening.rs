//! Lightening holes: Holes cut inside the profile to make the wing lighter.
//!
//! The window is opened from the Project menu (`app.dlg.lightening`) and drawn by `show`,
//! which `dialogs::show_all` calls in both interfaces.
//!
//! A hole is a round or slot-shaped cut centred on the mean line of the profile. The hot wire
//! reaches it by a straight slit from the upper or the lower surface while that surface is cut
//! (`cut.rs`); the drawing is in `views::draw_section`, the fit check in
//! `model::Panel::hole_problems`.

use crate::app::HotWingApp;
use crate::i18n::{tr, trd};
use crate::model::{hole_clearance, Hole, HoleShape, Panel};

/// Values of the automatic layout.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub count: usize,
    /// first and last chord position of the holes, % of chord
    pub from: f64,
    pub to: f64,
    /// minimum wall to the surfaces and between the holes, mm
    pub wall: f64,
    pub shape: HoleShape,
    pub from_upper: bool,
}

impl Default for Layout {
    fn default() -> Self {
        Layout { count: 3, from: 20.0, to: 70.0, wall: 3.0, shape: HoleShape::Round, from_upper: false }
    }
}

/// Holes for `panel` after `l`: the range from..to is cut into `count` equal cells, one hole in
/// the middle of each, as large as fits with the wall to both surfaces and to the neighbours,
/// at the root and at the tip (each its own size). Holes that would be smaller than 1 mm or
/// that touch a spar are left out. Returns the holes and the number left out.
pub fn auto_layout(panel: &Panel, l: &Layout) -> (Vec<Hole>, usize) {
    if !panel.wing_panel || l.count == 0 || !(l.to > l.from) || l.from <= 0.0 || l.to >= 100.0 || l.wall < 0.0 {
        return (Vec::new(), l.count);
    }
    let ps = [panel.place(false), panel.place(true)];
    let cell = (l.to - l.from) / l.count as f64;
    let mut holes = Vec::new();
    for k in 0..l.count {
        let mut h = Hole {
            active: true,
            shape: l.shape,
            from_upper: l.from_upper,
            position: l.from + cell * (k as f64 + 0.5),
            prop_tip: false,
            wall: l.wall,
            ..Hole::default()
        };
        let mut ok = true;
        for s in 0..2 {
            let tip = s == 1;
            // room along the chord: the cell less one wall (half a wall on each side)
            let room = cell / 100.0 * ps[s].chord - l.wall;
            let set = |h: &mut Hole, len: f64, ht: f64| {
                if tip {
                    h.tip_length = len;
                    h.tip_height = ht;
                } else {
                    h.root_length = len;
                    h.root_height = ht;
                }
            };
            let fits = |len: f64, ht: f64| -> bool {
                let mut t = h.clone();
                set(&mut t, len, ht);
                let g = panel.hole_geo(&ps[s], &t, tip);
                hole_clearance(&ps[s], &g) >= l.wall + 0.02
            };
            let len = (room * 10.0).floor() / 10.0;
            if len < 1.0 || !fits(len.min(1.0), 1.0) {
                ok = false;
                break;
            }
            // the largest height that fits (a round hole: its diameter, at most the room)
            let (mut lo, mut hi) = (1.0, len);
            for _ in 0..40 {
                let m = (lo + hi) / 2.0;
                if fits(len, m) {
                    lo = m;
                } else {
                    hi = m;
                }
            }
            let ht = (lo * 10.0).floor() / 10.0;
            let len = if l.shape == HoleShape::Round { ht } else { len };
            set(&mut h, len, ht);
        }
        if ok {
            holes.push(h);
        }
    }
    // leave out what still does not fit (a spar in the way); taking a hole away never makes
    // another one worse
    let mut test = panel.clone();
    loop {
        test.holes = holes.clone();
        let Some(&(i, _)) = test.hole_problems().first() else { break };
        holes.remove(i);
    }
    let left = l.count - holes.len();
    (holes, left)
}

/// What the open window holds while the user works in it.
pub struct State {
    holes: Vec<Hole>,
    sel: usize,
    layout: Layout,
    note: String,
}

impl State {
    pub fn new(app: &HotWingApp) -> State {
        State { holes: app.project.panel().holes.clone(), sel: 0, layout: Layout::default(), note: String::new() }
    }
}

fn num(ui: &mut egui::Ui, on: bool, label: &str, v: &mut f64, lo: f64, hi: f64) {
    ui.add_enabled(on, egui::Label::new(label));
    ui.add_enabled(on, egui::DragValue::new(v).speed(0.1).range(lo..=hi).max_decimals(2).min_decimals(1));
    ui.end_row();
}

fn shape_box(ui: &mut egui::Ui, id: &str, shape: &mut HoleShape) {
    egui::ComboBox::from_id_salt(id).selected_text(tr(shape.label())).show_ui(ui, |ui| {
        for k in HoleShape::ALL {
            ui.selectable_value(shape, k, tr(k.label()));
        }
    });
}

fn slit_radios(ui: &mut egui::Ui, upper: &mut bool) {
    ui.horizontal(|ui| {
        ui.radio_value(upper, true, tr("Upper surface"));
        ui.radio_value(upper, false, tr("Lower surface"));
    });
}

/// Editor of one hole. `ratio` = tip chord / root chord.
fn edit(ui: &mut egui::Ui, h: &mut Hole, ratio: f64) {
    ui.checkbox(&mut h.active, tr("Active hole"));
    let a = h.active;
    ui.add_enabled_ui(a, |ui| {
        egui::Grid::new("lh_edit").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label(tr("Shape"));
            shape_box(ui, "lh_shape", &mut h.shape);
            ui.end_row();
            ui.label(tr("Slit from"));
            slit_radios(ui, &mut h.from_upper);
            ui.end_row();
            num(ui, true, tr("Centre position (% of chord)"), &mut h.position, 1.0, 99.0);
            let slot = h.shape == HoleShape::Slot;
            num(ui, true, if slot { tr("Root height (mm)") } else { tr("Root diameter (mm)") }, &mut h.root_height, 0.0, 1000.0);
            if slot {
                num(ui, true, tr("Root length (mm)"), &mut h.root_length, 0.0, 2000.0);
            }
            ui.label("");
            ui.checkbox(&mut h.prop_tip, tr("Tip proportional to the chord"));
            ui.end_row();
            if h.prop_tip {
                h.tip_height = h.root_height * ratio;
                h.tip_length = h.root_length * ratio;
            }
            let t = !h.prop_tip;
            num(ui, t, if slot { tr("Tip height (mm)") } else { tr("Tip diameter (mm)") }, &mut h.tip_height, 0.0, 1000.0);
            if slot {
                num(ui, t, tr("Tip length (mm)"), &mut h.tip_length, 0.0, 2000.0);
            }
            num(ui, true, tr("Minimum wall (mm)"), &mut h.wall, 0.0, 100.0);
        });
    });
}

/// Draw the window when it is open.
pub fn show(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut st) = app.dlg.lightening.take() else { return };
    let panel = app.project.panel().clone();
    let ratio = panel.ratio();
    let mut open = true;
    let mut keep = true;
    crate::dialogs::feature_window(ctx, "Lightening holes").open(&mut open).show(ctx, |ui| {
        crate::dialogs::feature_sheet(ui);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(180.0);
                if st.holes.is_empty() {
                    ui.label(egui::RichText::new(tr("No holes yet")).weak());
                }
                for (i, h) in st.holes.iter().enumerate() {
                    // an inactive hole is shown faint
                    let mut t = egui::RichText::new(trd(&format!("Hole {} at {:.1} %", i + 1, h.position)));
                    if !h.active {
                        t = t.weak().italics();
                    }
                    if ui.selectable_label(st.sel == i, t).clicked() {
                        st.sel = i;
                    }
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button(tr("Add hole")).clicked() {
                        let mut h = st.holes.get(st.sel).cloned().unwrap_or_default();
                        h.active = true;
                        h.position = (h.position + 10.0).min(90.0);
                        st.holes.push(h);
                        st.sel = st.holes.len() - 1;
                    }
                    if ui.add_enabled(!st.holes.is_empty(), egui::Button::new(tr("Delete"))).clicked() && st.sel < st.holes.len() {
                        st.holes.remove(st.sel);
                        st.sel = st.sel.min(st.holes.len().saturating_sub(1));
                    }
                });
            });
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.set_min_width(330.0);
                let sel = st.sel;
                match st.holes.get_mut(sel) {
                    Some(h) => edit(ui, h, ratio),
                    None => {
                        ui.label(tr("Add a hole, or fill the list with the automatic layout below."));
                    }
                }
            });
        });
        ui.separator();
        ui.strong(tr("Automatic layout"));
        let l = &mut st.layout;
        egui::Grid::new("lh_auto").num_columns(4).spacing([12.0, 6.0]).show(ui, |ui| {
            ui.label(tr("Number of holes"));
            ui.add(egui::DragValue::new(&mut l.count).range(1..=20));
            ui.label(tr("Shape"));
            shape_box(ui, "lh_auto_shape", &mut l.shape);
            ui.end_row();
            ui.label(tr("From (% of chord)"));
            ui.add(egui::DragValue::new(&mut l.from).speed(0.5).range(1.0..=98.0).max_decimals(1));
            ui.label(tr("To (% of chord)"));
            ui.add(egui::DragValue::new(&mut l.to).speed(0.5).range(2.0..=99.0).max_decimals(1));
            ui.end_row();
            ui.label(tr("Minimum wall (mm)"));
            ui.add(egui::DragValue::new(&mut l.wall).speed(0.1).range(0.0..=100.0).max_decimals(2));
            ui.label(tr("Slit from"));
            slit_radios(ui, &mut l.from_upper);
            ui.end_row();
        });
        ui.horizontal(|ui| {
            if ui.button(tr("Fill the list")).clicked() {
                let (holes, left) = auto_layout(&panel, &st.layout);
                st.note = if left == 0 {
                    trd(&format!("{} holes placed", holes.len()))
                } else {
                    trd(&format!("{} holes placed, {} left out (no room)", holes.len(), left))
                };
                st.holes = holes;
                st.sel = 0;
            }
            ui.label(egui::RichText::new(tr("Replaces the list.")).weak());
            if !st.note.is_empty() {
                ui.label(&st.note);
            }
        });
        // the fit check of the cut, on the list as it is now
        if !st.holes.is_empty() {
            ui.separator();
            let mut test = panel.clone();
            test.holes = st.holes.clone();
            let bad = test.hole_problems();
            if bad.is_empty() {
                if st.holes.iter().any(|h| h.active) {
                    ui.label(tr("All active holes fit."));
                }
            } else {
                let red = ui.visuals().error_fg_color;
                for (i, why) in bad {
                    ui.label(egui::RichText::new(trd(&format!("Lightening hole {}: {}", i + 1, why))).color(red));
                }
            }
        }
        let (ok, cancel) = crate::dialogs::feature_ok_cancel(ui);
        if ok {
            app.project.panel_mut().holes = st.holes.clone();
            app.changed();
            keep = false;
        }
        if cancel {
            keep = false;
        }
    });
    if open && keep {
        app.dlg.lightening = Some(st);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Foam, Table};
    use crate::cut::{plan_panel, write_cut, write_gcode, CutOptions, GcodeOptions};
    use crate::model::{HoleGeo, SparKind};
    use crate::profile::P;

    /// The block far enough from the axis zero for the tapered panel.
    fn opts() -> CutOptions {
        CutOptions { offset_x0: 40.0, ..CutOptions::default() }
    }

    fn foam() -> Foam {
        Foam::named("x")
    }

    fn round(pos: f64, d: f64) -> Hole {
        Hole { position: pos, root_height: d, tip_height: d, wall: 2.0, ..Hole::default() }
    }

    fn tapered() -> Panel {
        let mut p = Panel::default();
        p.diff_root_tip = true;
        p.tip.chord = 100.0;
        p.sweep = 50.0; // straight trailing edge
        p.sync();
        let r = plan_panel(&p, &Table::default(), Some(&foam()), &opts());
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        p
    }

    /// The points that the hole adds to a path: the path with the hole less the one without.
    fn added(with: &[P], without: &[P]) -> Vec<P> {
        let k = with.iter().zip(without.iter()).position(|(a, b)| a != b).unwrap();
        let n = with.len() - without.len();
        assert_eq!(&with[k + n..], &without[k..], "only one block of points is added");
        with[k..k + n].to_vec()
    }

    #[test]
    fn no_holes_same_cut() {
        let t = Table::default();
        let f = foam();
        for p in [Panel::default(), tapered()] {
            let mut q = p.clone();
            q.holes = Vec::new();
            // an inactive hole changes nothing either
            let mut r = p.clone();
            r.holes = vec![Hole { active: false, ..Hole::default() }];
            let o = opts();
            let (a, b, c) = (plan_panel(&p, &t, Some(&f), &o), plan_panel(&q, &t, Some(&f), &o), plan_panel(&r, &t, Some(&f), &o));
            for x in [&b, &c] {
                assert_eq!(write_cut(&a.traj, &t, true), write_cut(&x.traj, &t, true));
                assert_eq!(write_gcode(&a.traj, &GcodeOptions::default()), write_gcode(&x.traj, &GcodeOptions::default()));
                assert_eq!(a.root_path, x.root_path);
            }
        }
        // a project without holes is saved without the field
        let s = serde_json::to_string(&crate::model::Project::default()).unwrap();
        assert!(!s.contains("holes"));
    }

    #[test]
    fn one_round_hole() {
        let t = Table::default();
        let f = foam();
        for (upper, base) in [(false, Panel::default()), (true, Panel::default()), (false, tapered())] {
            let mut p = base.clone();
            let mut h = round(40.0, 8.0);
            h.from_upper = upper;
            p.holes = vec![h.clone()];
            assert!(p.hole_problems().is_empty(), "{:?}", p.hole_problems());
            let o = CutOptions { kerf_lower_ref: false, ..opts() };
            let (a, b) = (plan_panel(&base, &t, Some(&f), &o), plan_panel(&p, &t, Some(&f), &o));
            assert!(b.errors.is_empty(), "{:?}", b.errors);
            assert_eq!(b.root_path.len(), b.tip_path.len());
            assert!(b.time > a.time);
            assert!(write_cut(&b.traj, &t, false).contains("// Lightening hole 1"));
            for (side, (w, wo)) in [(&b.root_path, &a.root_path), (&b.tip_path, &a.tip_path)].into_iter().enumerate() {
                let blk = added(w, wo);
                // slit point, 37 points around, slit point again
                assert_eq!(blk.len(), 39);
                assert_eq!(blk[0], blk[blk.len() - 1], "the path leaves and enters the surface at the same point");
                assert_eq!(blk[1], blk[blk.len() - 2], "the hole is closed");
                assert!((blk[0][0] - blk[1][0]).abs() < 1e-9, "the slit is straight across");
                // every hole point lies inside, with the wall to both surfaces (placed frame:
                // the paths have the dihedral and the lift taken off, there is none here)
                let ps = p.place(side == 1);
                let dummy = HoleGeo { center: [0.0, 0.0], half: 0.0, r: 0.0, slit: [0.0, 0.0] };
                for q in &blk[1..blk.len() - 1] {
                    let (yu, yl) = (crate::model::surface_y(&ps.cut_upper, q[0]), crate::model::surface_y(&ps.cut_lower, q[0]));
                    assert!(q[1] < yu - h.wall && q[1] > yl + h.wall, "{:?} {} {}", q, yu, yl);
                    let g = HoleGeo { center: *q, ..dummy };
                    assert!(hole_clearance(&ps, &g) >= h.wall, "{:?}", q);
                }
            }
        }
    }

    #[test]
    fn too_large_is_reported() {
        let t = Table::default();
        let f = foam();
        let mut p = Panel::default();
        p.holes = vec![round(40.0, 40.0)];
        assert_eq!(p.hole_problems().len(), 1);
        let (a, b) = (plan_panel(&Panel::default(), &t, Some(&f), &opts()), plan_panel(&p, &t, Some(&f), &opts()));
        assert!(b.errors.iter().any(|e| e.starts_with("Lightening hole 1:")), "{:?}", b.errors);
        // not cut
        assert_eq!(write_cut(&a.traj, &t, false), write_cut(&b.traj, &t, false));
        // two holes on top of each other, a hole outside the chord, a hole in a spar
        p.holes = vec![round(40.0, 6.0), round(42.0, 6.0)];
        assert_eq!(p.hole_problems().len(), 2);
        p.holes = vec![round(0.0, 6.0)];
        assert_eq!(p.hole_problems().len(), 1);
        p.holes = vec![round(50.0, 6.0)];
        p.spars[0].active = true;
        p.spars[0].kind = SparKind::LowerRound;
        p.spars[0].root_width = 8.0;
        p.spars[0].tip_width = 8.0;
        assert_eq!(p.hole_problems(), vec![(0, "overlaps a spar")]);
        // smaller than the kerf
        let mut p = Panel::default();
        p.holes = vec![round(40.0, 0.5)];
        let mut f2 = foam();
        f2.kerf = 1.2;
        f2.kerf_half = 1.2;
        let r = plan_panel(&p, &t, Some(&f2), &opts());
        assert!(r.errors.iter().any(|e| e.contains("smaller than the kerf")), "{:?}", r.errors);
    }

    #[test]
    fn layout_fits() {
        let t = Table::default();
        let f = foam();
        for p in [Panel::default(), tapered()] {
            for shape in HoleShape::ALL {
                for from_upper in [false, true] {
                    let l = Layout { count: 4, from: 15.0, to: 75.0, wall: 2.5, shape, from_upper };
                    let (holes, left) = auto_layout(&p, &l);
                    // the tip of the tapered panel is too thin for the last slot
                    assert_eq!(left, if p.diff_root_tip && shape == HoleShape::Slot { 1 } else { 0 }, "{:?}", shape);
                    assert_eq!(holes.len() + left, 4);
                    let mut q = p.clone();
                    q.holes = holes.clone();
                    assert!(q.hole_problems().is_empty(), "{:?}", q.hole_problems());
                    // as large as fits: 0.5 mm more does not fit
                    let mut big = q.clone();
                    big.holes[1].root_height += 0.5;
                    if shape == HoleShape::Round {
                        big.holes[1].root_length += 0.5;
                    }
                    assert!(!big.hole_problems().is_empty());
                    if p.diff_root_tip {
                        assert!(holes[1].tip_height < holes[1].root_height);
                    }
                    let r = plan_panel(&q, &t, Some(&f), &opts());
                    assert!(r.errors.is_empty(), "{:?}", r.errors);
                    assert_eq!(r.root_path.len(), r.tip_path.len());
                }
            }
        }
        // a spar in the way: that hole is left out
        let mut p = Panel::default();
        p.spars[0].active = true;
        p.spars[0].position = 37.5;
        p.spars[0].root_thickness = 8.0;
        let (holes, left) = auto_layout(&p, &Layout { count: 4, from: 15.0, to: 75.0, wall: 2.5, ..Layout::default() });
        assert_eq!(left, 1);
        let mut q = p.clone();
        q.holes = holes;
        assert!(q.hole_problems().is_empty());
    }

    #[test]
    fn save_and_open() {
        let mut pr = crate::model::Project::default();
        pr.panels[0].holes = vec![round(30.0, 6.0), Hole { shape: HoleShape::Slot, from_upper: true, prop_tip: false, ..Hole::default() }];
        let s = serde_json::to_string_pretty(&pr).unwrap();
        let back: crate::model::Project = serde_json::from_str(&s).unwrap();
        assert_eq!(back.panels[0].holes, pr.panels[0].holes);
        // an old project without the field
        let old = serde_json::to_string(&crate::model::Project::default()).unwrap();
        assert!(!old.contains("holes"));
        let back: crate::model::Project = serde_json::from_str(&old).unwrap();
        assert!(back.panels[0].holes.is_empty());
        // the old .cnc format carries no holes
        let bytes = crate::cnc::write(&pr, &[], &Default::default());
        let doc = crate::cnc::read(&bytes).unwrap();
        assert!(doc.project.panels[0].holes.is_empty());
        let mut no_holes = pr.clone();
        no_holes.panels[0].holes.clear();
        assert_eq!(bytes, crate::cnc::write(&no_holes, &[], &Default::default()));
    }
}
