//! Every dialog window of the program, plus the text and picture exports.

use crate::i18n::{tr, trd};
use crate::app::HotWingApp;
use crate::config::{Foam, Interface, Settings, Table};
use crate::cut::{self, CutOptions, CutResult, GcodeOptions, SpeedChoice, Trajectory, Trimming};
use crate::model::{Ellipse, Panel, Project, SparKind};
use crate::profile::P;
use egui::{Color32, RichText};

// ------------------------------------------------------------------ small widgets

fn row(ui: &mut egui::Ui, label: &str, v: &mut f64, speed: f64, dec: usize) -> bool {
    ui.label(trd(label));
    let r = ui.add(egui::DragValue::new(v).speed(speed).max_decimals(dec).min_decimals(dec.min(1)));
    ui.end_row();
    r.changed()
}

fn row_u(ui: &mut egui::Ui, label: &str, v: &mut u32, lo: u32, hi: u32) -> bool {
    ui.label(trd(label));
    let r = ui.add(egui::DragValue::new(v).range(lo..=hi));
    ui.end_row();
    r.changed()
}

fn foam_combo(ui: &mut egui::Ui, id: &str, foams: &[Foam], sel: &mut String) -> bool {
    let mut changed = false;
    let text = if foams.iter().any(|f| &f.name == sel) { sel.clone() } else { tr("<invalid foam>").to_string() };
    egui::ComboBox::from_id_salt(id).width(170.0).selected_text(text).show_ui(ui, |ui| {
        for f in foams {
            if ui.selectable_label(&f.name == sel, &f.name).clicked() {
                *sel = f.name.clone();
                changed = true;
            }
        }
    });
    changed
}

fn ok_cancel(ui: &mut egui::Ui) -> (bool, bool) {
    let mut ok = false;
    let mut cancel = false;
    ui.separator();
    ui.horizontal(|ui| {
        ok = ui.button(tr("   OK   ")).clicked();
        cancel = ui.button(tr(" Cancel ")).clicked();
    });
    (ok, cancel)
}

fn messages(ui: &mut egui::Ui, errors: &[String], info: &[String], colors: &crate::config::Colors) {
    egui::Frame::NONE.fill(Color32::WHITE).inner_margin(4.0).stroke(egui::Stroke::new(1.0_f32, Color32::GRAY)).show(ui, |ui| {
        ui.set_min_height(60.0);
        ui.set_width(ui.available_width());
        for e in errors {
            ui.label(RichText::new(trd(e)).color(crate::views::c32(colors.error)));
        }
        for i in info {
            ui.label(RichText::new(trd(i)).color(crate::views::c32(colors.message)));
        }
    });
}

fn save_text(name: &str, filter: &str, ext: &str, text: &str) -> Option<String> {
    let p = rfd::FileDialog::new().add_filter(filter, &[ext]).set_file_name(name).save_file()?;
    match std::fs::write(&p, text) {
        Ok(_) => Some(trd(&format!("Saved {}", p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()))),
        Err(e) => Some(trd(&format!("Error: {e}"))),
    }
}

/// Speed for a foam: maximum speed in computed heat mode, calibration speed in fixed heat mode.
fn foam_speed(foam: &Foam) -> f64 {
    foam.vmax
}

// ------------------------------------------------------------------ states

/// Dialog 244 "Ellipsoidal wing design" (class at 0x424ac0, DDX 0x424e40).
pub struct EllipseState {
    pub e: Ellipse,
    pub calc: crate::model::EllipseCalc,
    /// 1193, 1195, 1194, 1196 (+0x358, +0x35c, +0x360, +0x364)
    pub left_ellipse: bool,
    pub right_ellipse: bool,
    pub left_panels: bool,
    pub right_panels: bool,
    /// 1197 (+0x3d8); its handler 0x4281b0 is empty and OK does not read it
    pub joined: bool,
}

impl EllipseState {
    /// Values set by the command handler 0x467040 before the dialog opens.
    pub fn new(p: &Panel) -> Self {
        let mut st = EllipseState {
            e: Ellipse::from_panel(p),
            calc: Default::default(),
            left_ellipse: true,
            right_ellipse: false,
            left_panels: false,
            right_panels: true,
            joined: false,
        };
        st.recompute();
        st
    }
    /// 0x4257e0: the edit handlers (0x425c10..0x425d90) keep the whole number of the text, and
    /// nothing is calculated while one of the four values is outside its range.
    fn recompute(&mut self) {
        let t = Ellipse {
            half_span: self.e.half_span.trunc(),
            root_chord: self.e.root_chord.trunc(),
            tip_chord: self.e.tip_chord.trunc(),
            symmetry: self.e.symmetry.trunc(),
        };
        if t.valid() {
            self.e.compute(&mut self.calc);
        }
    }
}

/// Number as the read-only boxes of the original show it (`%.15g` of DDX_Text).
fn g15(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return if v == 0.0 { "0".into() } else { format!("{v}") };
    }
    let exp = v.abs().log10().floor() as i32;
    if !(-5..15).contains(&exp) {
        return format!("{v:e}");
    }
    let s = format!("{:.*}", (14 - exp).max(0) as usize, v);
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s }
}

pub struct TableMgt {
    pub tables: Vec<Table>,
    pub current: usize,
    pub sel: usize,
    pub name: String,
}

impl TableMgt {
    pub fn new(s: &Settings) -> Self {
        TableMgt { tables: s.tables.clone(), current: s.current_table, sel: s.current_table, name: s.table().name.clone() }
    }
}

pub struct FoamMgt {
    pub foams: Vec<Foam>,
    pub sel: usize,
    pub new_name: String,
}

impl FoamMgt {
    pub fn new(s: &Settings) -> Self {
        FoamMgt { foams: s.table().foams.clone(), sel: 0, new_name: String::new() }
    }
}

pub struct ZeroAxis {
    pub pos: [f64; 4],
    pub dist: [f64; 4],
    pub synchronized: bool,
    pub schizo: u32,
    pub min_time: f64,
    pub min_time_acc: f64,
    pub log: Vec<String>,
}

impl ZeroAxis {
    pub fn new(t: &Table) -> Self {
        ZeroAxis {
            pos: [0.0; 4],
            dist: [0.0; 4],
            synchronized: true,
            schizo: 1,
            min_time: t.x.min_time,
            min_time_acc: t.x.min_time_acc,
            log: Vec::new(),
        }
    }
}

pub struct PanelCutState {
    pub opt: CutOptions,
    pub foam: String,
    pub result: Option<CutResult>,
    pub step_details: bool,
    pub gcode: GcodeOptions,
    pub status: String,
}

impl PanelCutState {
    pub fn new(opt: CutOptions, foam: String) -> Self {
        PanelCutState { opt, foam, result: None, step_details: false, gcode: GcodeOptions::default(), status: String::new() }
    }
    pub fn recompute(&mut self, project: &Project, settings: &Settings) {
        let table = settings.table();
        let foam = table.foams.iter().find(|f| f.name == self.foam);
        self.result = Some(cut::plan_panel(project.panel(), table, foam, &self.opt));
    }
}

pub struct FoamCutState {
    pub foam: String,
    pub speed: f64,
    pub raise_at_max: bool,
    pub horizontal: bool,
    /// "Angle": the width of a vertical cut comes from the alpha angle
    pub angle: bool,
    pub height: f64,
    pub alpha: f64,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub status: Vec<String>,
}

impl Default for FoamCutState {
    fn default() -> Self {
        FoamCutState {
            foam: String::new(),
            // the dialog constructor of the original clears every value (0x455868)
            speed: 4.0,
            raise_at_max: false,
            horizontal: false,
            angle: false,
            height: 0.0,
            alpha: 0.0,
            x: 0.0,
            y: 0.0,
            width: 0.0,
            status: Vec::new(),
        }
    }
}

/// Half of the free width beside a centred block, in whole millimetres the way the original
/// converts it (`ftol`, then an integer division by two: 0x4653e8, 0x464f3f).
fn centered_offset(table: &Table, length: f64) -> f64 {
    ((table.wire_distance - length).trunc() as i64 / 2) as f64
}

/// Speed a cut dialog opens with. The original shows its last cut speed (0x55dd20) and takes
/// the speed S of a foam when one is picked; only the second is known here.
fn start_speed(table: &Table, foam: &str) -> f64 {
    table.foams.iter().find(|f| f.name == foam).map(foam_speed).unwrap_or(4.0)
}

/// Block shaping, dialog 154 (class CDressage, DDX 0x416b90).
pub struct ShapingState {
    pub foam: String,
    pub speed: f64,
    /// 1030, whole mm
    pub x0: f64,
    /// 1028
    pub centered: bool,
    /// 1029, whole mm
    pub left_offset: f64,
    /// 1040
    pub left_width: f64,
    /// 1041
    pub right_width: f64,
    /// 1042
    pub taper: f64,
    /// 1044
    pub length: f64,
    /// 1043 "Y dimension" in the group "Clearance height"
    pub clearance: f64,
    pub status: Vec<String>,
}

impl ShapingState {
    /// The values the original puts in the dialog before it opens (0x464e90): the block of
    /// the current panel.
    pub fn new(p: &Panel, opt: &CutOptions, table: &Table, foam: &str) -> Self {
        let width = |s: &crate::model::Section| s.le_margin + s.chord + s.te_margin;
        let (root, tip) = (width(&p.root), width(p.tip_section()));
        let (left_width, right_width, taper) = if opt.right_wing { (root, tip, p.sweep) } else { (tip, root, -p.sweep) };
        ShapingState {
            foam: foam.to_string(),
            speed: start_speed(table, foam),
            x0: opt.offset_x0,
            centered: opt.centered,
            left_offset: if opt.centered { centered_offset(table, p.span) } else { opt.root_axis_offset },
            left_width,
            right_width,
            taper,
            length: p.span,
            // 0x464f69: the clearance of the document, or the foam thickness + 20 (0x512bb0)
            clearance: (if opt.clearance != 0.0 { opt.clearance } else { p.foam_thickness + 20.0 }).trunc(),
            status: Vec::new(),
        }
    }
}

impl Default for ShapingState {
    fn default() -> Self {
        Self::new(&Panel::default(), &CutOptions::default(), &Table::default(), "")
    }
}

/// Spar cut, dialog 264 (class DecLong, DDX 0x430420). Position, width and depth are globals
/// of the original (0x55de70..0x55de98) that start at zero.
pub struct SparCutState {
    pub foam: String,
    pub speed: f64,
    /// radio 1119 / 1122 (0x55dea8)
    pub round: bool,
    /// 1030, whole mm
    pub x0: f64,
    /// 1029, whole mm
    pub left_offset: f64,
    /// 1044 (0x55dea0)
    pub length: f64,
    /// 1189
    pub height: f64,
    /// 1049 / 1050
    pub pos_left: f64,
    pub pos_right: f64,
    /// 1047 / 1048
    pub width_left: f64,
    pub width_right: f64,
    /// 1045 / 1046
    pub depth_left: f64,
    pub depth_right: f64,
    pub status: Vec<String>,
}

impl SparCutState {
    /// 0x4659f0: X0 offset, root axis offset, foam thickness and span of the current panel.
    pub fn new(p: &Panel, opt: &CutOptions, table: &Table, foam: &str) -> Self {
        SparCutState {
            foam: foam.to_string(),
            speed: start_speed(table, foam),
            round: false,
            x0: opt.offset_x0,
            left_offset: opt.root_axis_offset,
            length: p.span,
            height: p.foam_thickness,
            pos_left: 0.0,
            pos_right: 0.0,
            width_left: 0.0,
            width_right: 0.0,
            depth_left: 0.0,
            depth_right: 0.0,
            status: Vec::new(),
        }
    }
}

impl Default for SparCutState {
    fn default() -> Self {
        Self::new(&Panel::default(), &CutOptions::default(), &Table::default(), "")
    }
}

/// Wire cleaning, dialog 263 (class CCleanWire, DDX 0x41a190).
pub struct CleaningState {
    /// 1171
    pub height: f64,
    /// 1172, whole seconds
    pub time: u32,
    /// 1077
    pub heat: u32,
    pub status: Vec<String>,
}

impl Default for CleaningState {
    fn default() -> Self {
        // constructor 0x41a0f0: 10.0 (0x512b40), 30 s, 50 %
        CleaningState { height: 10.0, time: 30, heat: 50, status: Vec::new() }
    }
}

/// Test cut, dialog 158 (class CDecTest, DDX 0x417350). All lengths but the block length and
/// the clearance are whole millimetres in the original.
pub struct TestCutState {
    pub foam: String,
    pub speed: f64,
    /// 1009, 1..99
    pub heat: u32,
    /// 1133 (0x55db74)
    pub top_first: bool,
    /// 1028
    pub centered: bool,
    /// 1029
    pub left_offset: f64,
    /// 1030
    pub x0: f64,
    /// 1040
    pub left_width: f64,
    /// 1041
    pub right_width: f64,
    /// 1042
    pub taper: f64,
    /// 1044
    pub length: f64,
    /// 1047 "Height (mm)"
    pub height: f64,
    /// 1046
    pub spacing: f64,
    /// 1043 "Y dimension" in the group "Clearance Height"
    pub clearance: f64,
    pub status: Vec<String>,
}

impl TestCutState {
    /// The values the original puts in the dialog before it opens (0x465362..0x4655c3) with
    /// the document defaults of 0x4522c7: spacing 10, taper 0, no stored widths or length.
    pub fn new(p: &Panel, opt: &CutOptions, table: &Table, foam: &str) -> Self {
        let width = (p.root.le_margin + p.root.chord + p.root.te_margin).trunc();
        let f = table.foams.iter().find(|f| f.name == foam);
        TestCutState {
            foam: foam.to_string(),
            speed: start_speed(table, foam),
            // OnInitDialog 0x4175b0: the heat of the foam (+0x2c)
            heat: f.map(|f| f.heat_max).unwrap_or(0),
            top_first: false,
            centered: opt.centered,
            left_offset: if opt.centered { centered_offset(table, p.span) } else { opt.root_axis_offset },
            x0: opt.offset_x0,
            left_width: width,
            right_width: width,
            taper: 0.0,
            length: (p.span - 20.0).trunc(),
            height: p.foam_thickness.trunc(),
            spacing: 10.0,
            clearance: if opt.clearance != 0.0 { opt.clearance } else { (p.foam_thickness + 20.0).trunc() },
            status: Vec::new(),
        }
    }

    /// "Number of cuts" (1045): (height - 1) / spacing in whole numbers (0x4179d0, 0x4656ce).
    pub fn cuts(&self) -> i64 {
        let s = self.spacing.trunc() as i64;
        if s <= 0 {
            return 0;
        }
        ((self.height.trunc() as i64 - 1) / s).max(0)
    }
}

impl Default for TestCutState {
    fn default() -> Self {
        Self::new(&Panel::default(), &CutOptions::default(), &Table::default(), "")
    }
}

pub struct PreviewState {
    pub traj: Trajectory,
    pub title: String,
    pub t: f64,
    pub playing: bool,
    pub suspended: bool,
    pub factor: f64,
    pub step_details: bool,
    pub gcode: GcodeOptions,
    pub status: String,
    pub last: Option<f64>,
}

impl PreviewState {
    pub fn new(traj: Trajectory, title: String) -> Self {
        PreviewState {
            traj,
            title,
            t: 0.0,
            playing: false,
            suspended: false,
            factor: 10.0,
            step_details: false,
            gcode: GcodeOptions::default(),
            status: String::new(),
            last: None,
        }
    }
}

pub struct AlignState {
    pub root: Vec<P>,
    pub tip: Vec<P>,
    pub grid: bool,
    pub zero: usize,
    pub status: String,
}

impl AlignState {
    pub fn new(p: &Panel) -> Self {
        AlignState {
            root: p.root.airfoil.curve.clone(),
            tip: p.tip_section().airfoil.curve.clone(),
            grid: false,
            zero: 0,
            status: String::new(),
        }
    }
}

// ------------------------------------------------------------------ simple trajectories

fn finish_simple(table: &Table, traj: &Trajectory, status: &mut Vec<String>) -> bool {
    let mut errors = Vec::new();
    cut::check_limits(traj, table, &mut errors);
    status.clear();
    if errors.is_empty() {
        status.push(trd(&format!("Cut time: {}", cut::fmt_time(traj.total_time()))));
        true
    } else {
        status.extend(errors);
        false
    }
}

/// Foam cut of the original (0x455c10). "Raise Wire" first brings the wire to the far end of
/// the cut: (width, offset Y) for a horizontal cut, else (height * tan(alpha) with "Angle" or
/// the width, height). After the stop the wire cuts back to the start with mode 2 moves,
/// returns to zero and waits 3000 ms (0x518da8).
pub fn foam_cut_traj(st: &FoamCutState, table: &Table, foam: &Foam) -> Trajectory {
    use cut::Step;
    let (x, yd, yo) = if st.horizontal {
        (st.width.trunc(), 0.0, st.y)
    } else {
        (if st.angle { st.height * st.alpha.to_radians().tan() } else { st.x }, st.height, 0.0)
    };
    // every record of the foam cut carries the empty label 0x518b79; the strings 10096
    // "Raise Wire" and 10067 "Cut" are the two captions of button 1090 (0x456187, 0x4561fe)
    let free = |p: P| if st.raise_at_max { Step::Rapid(p, p, String::new()) } else { Step::Cut(p, p, String::new()) };
    let mut steps = Vec::new();
    if !st.raise_at_max {
        steps.push(Step::Cut([0.0, yo], [0.0, yo], String::new()));
    }
    steps.push(free([x, yd + yo]));
    steps.push(Step::Pause);
    steps.push(Step::Cut([0.0, yo], [0.0, yo], String::new()));
    steps.push(free([0.0, 0.0]));
    steps.push(Step::Wait(3.0));
    cut::steps_traj(table, foam, st.speed, None, &steps)
}

/// Block shaping of the original (0x464e90 -> 0x4419d0 -> 0x441b00): free moves above the
/// block at the clearance height and one vertical cut (down to the table, 4 s, up: 0x441810)
/// at the front and at the back of the block. No kerf is taken off.
pub fn shaping_traj(st: &ShapingState, table: &Table, foam: &Foam) -> Result<Trajectory, String> {
    use cut::Step;
    let zoff = if st.centered { centered_offset(table, st.length) } else { st.left_offset.trunc() };
    // 0x465200: the wider side starts at X0, the other one is moved by the difference
    let d = (st.left_width - st.right_width) - st.taper;
    let (mut xl, mut xr) = if d < 0.0 { (-d, 0.0) } else { (0.0, d) };
    xl += st.x0.trunc();
    xr += st.x0.trunc();
    let yc = st.clearance;
    let (bl, br) = (xl + st.left_width, xr + st.right_width);
    let rapid = |l: f64, r: f64, y: f64, lab: &str| Step::Rapid([l, y], [r, y], lab.into());
    let cutv = |l: f64, r: f64, y: f64, lab: &str| Step::Cut([l, y], [r, y], lab.into());
    let steps = vec![
        rapid(0.0, 0.0, yc, L_START),
        rapid(xl, xr, yc, L_START),
        cutv(xl, xr, 0.0, L_DOWN),
        Step::Wait(4.0),
        cutv(xl, xr, yc, L_UP),
        rapid(bl, br, yc, L_LE_MARGIN),
        cutv(bl, br, 0.0, L_DOWN),
        Step::Wait(4.0),
        cutv(bl, br, yc, L_UP),
        rapid(0.0, 0.0, yc, L_RETURN),
        rapid(0.0, 0.0, 0.0, L_RETURN),
    ];
    let heat = cut::heat_for(foam, st.speed).clamp(0.0, 100.0) as u32;
    // 0x441a43: the first wait is the heat time taken as milliseconds
    cut::block_traj(table, Some(&foam.name), heat, st.speed, zoff, st.length, table.heat_time, true, &steps)
}

const L_START: &str = "Move to block start"; // 10013
const L_RETURN: &str = "Return to the initial position"; // 10018
const L_DOWN: &str = "Down vertical cut"; // 10019
const L_LE_MARGIN: &str = "Move to leading edge margin"; // 10020
const L_UP: &str = "Up vertical cut"; // 10028

/// Spar cut of the original (0x430820). The left side is the first block side. A rectangular
/// slot is cut without kerf correction; a round one is a circle of 25 points (0, 15 .. 360
/// degrees) from its top, its radius less half a kerf. The wire travels 5 mm (0x514de0)
/// above the block.
pub fn spar_traj(st: &SparCutState, table: &Table, foam: &Foam) -> Result<Trajectory, String> {
    use cut::Step;
    let v = st.speed;
    let x0 = st.x0.trunc();
    let (h, up) = (st.height, st.height + 5.0);
    let (pl, pr) = (x0 + st.pos_left, x0 + st.pos_right);
    let (wl, wr) = (st.width_left, st.width_right);
    let (dl, dr) = (st.depth_left, st.depth_right);
    // 0x43095c: half kerfs only for a round spar
    let (kl, kr) = if st.round { (cut::half_kerf(foam, v, 1.0), cut::half_kerf(foam, v, (dr + 5.0) / (dl + 5.0))) } else { (0.0, 0.0) };
    let mut steps = vec![
        Step::Rapid([0.0, up], [0.0, up], "Montée Vmax".into()),
        Step::Rapid([pl + kl, up], [pr + kr, up], "Position X Vmax".into()),
        Step::Cut([pl + kl, h - dl], [pr + kr, h - dr], "Spar go down".into()),
    ];
    if st.round {
        let (cl, cr) = ([pl, h - dl - wl / 2.0], [pr, h - dr - wr / 2.0]);
        let rl = wl / 2.0 - cut::half_kerf(foam, v, 1.0);
        let rr = wr / 2.0 - cut::half_kerf(foam, v, wr / wl);
        for i in 0..=24 {
            // 0x55deb0 = 3.1415926535 / 180
            let a = (i * 15) as f64 * (3.1415926535 / 180.0);
            // the label is "Round spar %d" fed with the angle as a double: it always reads 0
            steps.push(Step::Cut(
                [a.sin() * rl + cl[0], a.cos() * rl + cl[1]],
                [a.sin() * rr + cr[0], a.cos() * rr + cr[1]],
                "Round spar 0".into(),
            ));
        }
        steps.push(Step::Cut([pl, up], [pr, up], "Spar go up".into()));
    } else {
        steps.push(Step::Cut([pl + wl - kl, h - dl], [pr + wr - kr, h - dr], "Spar down".into()));
        steps.push(Step::Cut([pl + wl - kl, up], [pr + wr - kr, up], "Spar go up".into()));
    }
    steps.push(Step::Rapid([0.0, up], [0.0, up], "Back 0x Vmax".into()));
    steps.push(Step::Rapid([0.0, 0.0], [0.0, 0.0], "Back 0 Vmax".into()));
    let heat = cut::heat_for(foam, v).clamp(0.0, 100.0) as u32;
    // 0x430882: the first wait is the heat time taken as milliseconds
    cut::block_traj(table, Some(&foam.name), heat, v, st.left_offset.trunc(), st.length, table.heat_time, false, &steps)
}

/// Wire cleaning of the original (0x41a210): warm up, free move up to the wire height, wait
/// the cleaning time, free move back to zero. The records carry an empty label.
pub fn cleaning_traj(st: &CleaningState, table: &Table) -> Result<Trajectory, String> {
    use cut::Step;
    if st.heat > 99 {
        return Err(format!("Invalid power coefficient {}", st.heat)); // 10027, 0x45e1c0
    }
    let h = st.height;
    let steps = [
        Step::Rapid([0.0, h], [0.0, h], String::new()),
        Step::Wait(st.time as f64),
        Step::Rapid([0.0, 0.0], [0.0, 0.0], String::new()),
    ];
    cut::block_traj(table, None, st.heat, 1.0, 0.0, 1.0, table.heat_time * 1000.0, false, &steps)
}

/// Test cut of the original (0x465320 -> 0x441dd0): horizontal passes through the block,
/// one spacing apart, joined at their ends; every move is a cut at the cutting speed.
pub fn test_traj(st: &TestCutState, table: &Table, _foam: &Foam) -> Result<Trajectory, String> {
    use cut::Step;
    if st.heat > 99 {
        return Err(format!("Invalid power coefficient {}", st.heat)); // 10027, 0x45e1c0
    }
    let zoff = if st.centered { centered_offset(table, st.length) } else { st.left_offset.trunc() };
    let (wl, wr) = (st.left_width.trunc(), st.right_width.trunc());
    let s = st.spacing.trunc();
    let top = st.clearance;
    // 0x4656ed: 5 mm (0x514de0) beside the narrow side, in proportion beside the wide one
    let (ml, mr) = if wr > wl { (5.0, wr * 5.0 / wl) } else { (wl * 5.0 / wr, 5.0) };
    let d = wl - wr - st.taper.trunc();
    let (mut xl, mut xr) = if d < 0.0 { (-d, 0.0) } else { (0.0, d) };
    xl += st.x0.trunc();
    xr += st.x0.trunc();
    let (al, ar) = (xl - ml, xr - mr);
    let (bl, br) = (xl + wl + ml, xr + wr + mr);
    let near = |y: f64, lab: &str| Step::Cut([al, y], [ar, y], lab.into());
    let far = |y: f64, lab: &str| Step::Cut([bl, y], [br, y], lab.into());
    let slice = |i: i64| format!("Slice cut {}", i); // 10021
    let mut n = st.cuts();
    let mut steps = Vec::new();
    let mut i = 0;
    if st.top_first {
        let mut y = if n % 2 == 0 {
            n as f64 * s
        } else {
            n += 1;
            top.max(n as f64 * s) // 0x441eb8
        };
        steps.push(near(y, L_START));
        while n > 0 {
            steps.push(near(y, &slice(i)));
            steps.push(far(y, &slice(i)));
            i += 1;
            y = (n - 1) as f64 * s;
            steps.push(far(y, &slice(i)));
            steps.push(near(y, &slice(i)));
            i += 1;
            n -= 2;
            y = n as f64 * s;
        }
    } else {
        let mut y = s;
        steps.push(near(y, L_START));
        while i < n {
            steps.push(near(y, &slice(i)));
            steps.push(far(y, &slice(i)));
            i += 1;
            // the label of the way back is made before the counter moves on again
            let lab = slice(i);
            if i < n {
                y += s;
                i += 1;
            } else {
                y = top;
            }
            steps.push(far(y, &lab));
            steps.push(near(y, &lab));
            y += s;
        }
    }
    steps.push(Step::Cut([0.0, 0.0], [0.0, 0.0], L_RETURN.into()));
    cut::block_traj(table, Some(&st.foam), st.heat, st.speed, zoff, st.length, table.heat_time * 1000.0, false, &steps)
}

// ------------------------------------------------------------------ exports

/// Text export of the original (document 0x461e60, section 0x44f3a0): the table, the cut
/// options, the current panel with all the points of its two sections, and the comments.
/// The labels are French in every language version; flags are written O / N (0x461ca0).
pub fn project_text_export(project: &Project, table: &Table, foam: Option<&Foam>, opt: &CutOptions) -> String {
    let on = |b: bool| if b { 'O' } else { 'N' };
    let p = project.panel();
    let mut s = String::new();
    s += "Configuration de la table:\n";
    s += &format!("Entre-axe XGXD: {} mm\n", table.wire_distance as i64);
    for (name, a, gap) in [("Axe X:", &table.x, "\n\n"), ("Axe Y:", &table.y, "\n")] {
        s += &format!("{name}\nNombre de pas par tour: {} mm\nPas de vis: {:.6} mm\nTemps minimum entre deux pas: {:.6} ms{gap}", a.steps_per_rev, a.thread, a.min_time);
    }
    let speed = if opt.speed == SpeedChoice::User { opt.user_speed } else { foam.map(foam_speed).unwrap_or(0.0) };
    s += &format!("Vitesse de découpe: {:.6} ms\n", speed);
    if let Some(f) = foam {
        s += &format!("Rayonnement: V {:.6} ms, Rv {:.6} mm, Rv1/2 {:.6} mm, Chauffe {} m\n\n", f.vmax, f.kerf, f.kerf_half, f.heat_max);
    }
    // the first flag is the cut order value itself (doc +0xa0, 1 = top first)
    s += &format!("Début découpe par l'intrados: {}\n", on(opt.top_first));
    s += &format!("Compensation du rayonnement: {}\n", on(opt.kerf_profile));
    s += &format!("Compensation du rayonnement Base: {}\n", on(opt.kerf_lower_ref));
    s += "Caractéristiques du troncon:\n";
    s += &format!("Emplanture/Saumon identiques: {}\n", on(!p.diff_root_tip));
    s += &format!("Coffrage: {}\n", on(p.skin));
    s += &format!("Fleche: {:.6} mm\n", p.sweep);
    s += &format!("Demi envergure: {:.6} mm\n", p.span);
    s += &format!("Coupe intermédiaire: {}\n", on(opt.intermediate));
    s += &format!("Position Coupe: {:.6} mm\n", opt.intermediate_z);
    s += &format!("Spline: {}\n", on(p.smooth));
    s += &format!("Epaisseur du bloc: {} mm\n", p.foam_thickness as i64);
    for (title, sec) in [("\nEmplanture:\n", &p.root), ("\nSaumon:\n", p.tip_section())] {
        s += title;
        s += &format!("Nom: {}\n", sec.airfoil.name);
        s += &format!("Corde: {:.6} mm\n", sec.chord);
        s += &format!("Hauteur de base: {} mm\n", sec.basic_height as i64);
        s += &format!("Peau: {:.6} mm\n", sec.skin);
        s += &format!("Marge BA: {:.6} mm\n", sec.le_margin);
        s += &format!("Marge BF: {:.6} mm\n", sec.te_margin);
        s += &format!("Vrillage: {:.6} mm\n", sec.washout);
        for (name, pts) in [("Extrados", &sec.airfoil.upper), ("Intrados", &sec.airfoil.lower)] {
            s += &format!("\n{name}: {} points\n", pts.len());
            for q in pts.iter() {
                s += &format!("{:.6} {:.6}\n", q[0], q[1]);
            }
        }
    }
    s += "\nCommentaires:\n";
    s += &project.comments;
    s
}

pub fn project_text(project: &Project, table: &Table, foam: Option<&Foam>) -> String {
    let mut s = String::new();
    s += "HotWing project\n===============\n\n";
    s += &format!("Table: {}\nFoam: {}\n", table.name, foam.map(|f| f.name.as_str()).unwrap_or("<invalid foam>"));
    s += &format!("Panels: {}   total span {:.1} mm   area {:.2} dm2\n\n", project.panels.len(), project.total_span(), project.total_area());
    for (i, p) in project.panels.iter().enumerate() {
        s += &format!("Panel {}\n--------\n", i + 1);
        s += &format!(
            "Foam thickness {:.2} mm, span {:.2} mm, sweep back {:.2} mm, dihedral {:.2} {}\n",
            p.foam_thickness,
            p.span,
            p.sweep,
            p.dihedral,
            if p.dihedral_in_degree { "deg" } else { "mm" }
        );
        s += &format!(
            "Wing panel {}, skin {}, X centered {}, LE cut {:?}, TE cut {:?}, spline {}\n",
            p.wing_panel, p.skin, p.x_centered, p.le_cut, p.te_cut, p.smooth
        );
        for (name, sec) in [("Root", &p.root), ("Tip", p.tip_section())] {
            s += &format!(
                "  {:4} profile {} ({}), chord {:.2}, LE margin {:.2}, TE margin {:.2}, washout {:.2}, basic height {:.2}, camber {:.3} %, thickness {:.3} %, skin {:.2}\n",
                name,
                sec.airfoil.name,
                sec.airfoil.file,
                sec.chord,
                sec.le_margin,
                sec.te_margin,
                sec.washout,
                sec.basic_height,
                sec.camber,
                sec.thickness,
                sec.skin
            );
        }
        for sp in p.spars.iter().filter(|s| s.active) {
            s += &format!(
                "  Spar {} ({}) at {:.2}{}, width {:.2}/{:.2}, thickness {:.2}/{:.2}\n",
                sp.label,
                sp.kind.label(),
                sp.position,
                if sp.in_percent { " %" } else { " mm" },
                sp.root_width,
                sp.tip_width,
                sp.root_thickness,
                sp.tip_thickness
            );
        }
        s += &format!("  Block X {:.2} mm, area {:.2} dm2\n\n", p.block_x(), p.area_dm2());
    }
    if !project.comments.is_empty() {
        s += "Comments\n--------\n";
        s += &project.comments;
        s += "\n";
    }
    s
}

pub fn project_svg(project: &Project, table: &Table, foam: Option<&Foam>, colors: &crate::config::Colors) -> String {
    let hex = |c: [u8; 3]| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
    let scale = 2.0;
    let mut body = String::new();
    let mut y0 = 40.0;
    let mut max_w: f64 = 400.0;
    body += &format!(
        "<text x='20' y='24' font-family='Arial' font-size='16'>HotWing project - table {} - foam {}</text>\n",
        xml(&table.name),
        xml(foam.map(|f| f.name.as_str()).unwrap_or("<invalid foam>"))
    );
    for (i, p) in project.panels.iter().enumerate() {
        for tip in [false, true] {
            let ps = p.place(tip);
            let h = ps.block_y.max(p.foam_thickness);
            let w = ps.block_x;
            max_w = max_w.max(w * scale + 60.0);
            let m = |q: P| format!("{:.2},{:.2}", 20.0 + q[0] * scale, y0 + 20.0 + (h - q[1]) * scale);
            let sec = if tip { p.tip_section() } else { &p.root };
            body += &format!(
                "<text x='20' y='{:.1}' font-family='Arial' font-size='12' fill='#000080'>Panel {} - {} : {}, {:.1} mm chord</text>\n",
                y0 + 12.0,
                i + 1,
                if tip { "Tip" } else { "Root" },
                xml(&sec.airfoil.name),
                sec.chord
            );
            body += &format!(
                "<rect x='20' y='{:.2}' width='{:.2}' height='{:.2}' fill='none' stroke='black'/>\n",
                y0 + 20.0,
                w * scale,
                h * scale
            );
            let (cu, cl) = if tip { (colors.tip_upper, colors.tip_lower) } else { (colors.root_upper, colors.root_lower) };
            for (pts, c) in [(&ps.upper, cu), (&ps.lower, cl)] {
                let d: Vec<String> = pts.iter().map(|q| m(*q)).collect();
                body += &format!("<polyline points='{}' fill='none' stroke='{}'/>\n", d.join(" "), hex(c));
            }
            let d: Vec<String> = ps.mean.iter().map(|q| m(*q)).collect();
            body += &format!("<polyline points='{}' fill='none' stroke='grey' stroke-dasharray='4 3'/>\n", d.join(" "));
            y0 += h * scale + 40.0;
        }
    }
    let mut text_y = y0 + 10.0;
    for line in project_text(project, table, foam).lines() {
        body += &format!("<text x='20' y='{:.1}' font-family='Courier New' font-size='11'>{}</text>\n", text_y, xml(line));
        text_y += 14.0;
    }
    format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{:.0}' height='{:.0}' style='background:white'>\n{}</svg>\n",
        max_w.max(900.0),
        text_y + 20.0,
        body
    )
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('\'', "&apos;")
}

// ------------------------------------------------------------------ all windows

pub fn show_all(app: &mut HotWingApp, ctx: &egui::Context) {
    if crate::theme::is_modern() {
        modern::show_all(app, ctx);
        return;
    }
    message(app, ctx);
    panel_params(app, ctx);
    spars(app, ctx);
    xle(app, ctx);
    comments(app, ctx);
    split(app, ctx);
    ellipse(app, ctx);
    table_mgt(app, ctx);
    table_cfg(app, ctx);
    foam_mgt(app, ctx);
    timer(app, ctx);
    zero_axis(app, ctx);
    files(app, ctx);
    panel_cut(app, ctx);
    foam_cut(app, ctx);
    shaping(app, ctx);
    spar_cut(app, ctx);
    cleaning(app, ctx);
    test_cut(app, ctx);
    preview(app, ctx);
    align(app, ctx);
    about(app, ctx);
    help(app, ctx);
    features(app, ctx);
}

/// The windows that live in their own modules.
fn features(app: &mut HotWingApp, ctx: &egui::Context) {
    crate::airfoils::show(app, ctx);
    crate::delta::show(app, ctx);
    crate::lightening::show(app, ctx);
    crate::mass::show(app, ctx);
}

/// A window in the look of the current interface, for the modules that draw their own window.
/// `title` is the English title; it is translated here.
pub(crate) fn feature_window<'a>(ctx: &egui::Context, title: &str) -> egui::Window<'a> {
    if crate::theme::is_modern() {
        modern::feature_window(ctx, title)
    } else {
        egui::Window::new(trd(title)).id(egui::Id::new(title)).collapsible(false).resizable(false).default_pos(egui::pos2(120.0, 90.0))
    }
}

/// Call first inside a `feature_window`: sets what every window of the interface shares.
pub(crate) fn feature_sheet(ui: &mut egui::Ui) {
    if crate::theme::is_modern() {
        modern::feature_sheet(ui);
    }
}

/// The OK / Cancel bar at the bottom of a `feature_window`. Returns (ok, cancel).
pub(crate) fn feature_ok_cancel(ui: &mut egui::Ui) -> (bool, bool) {
    if crate::theme::is_modern() {
        modern::feature_ok_cancel(ui)
    } else {
        ok_cancel(ui)
    }
}

/// `feature_ok_cancel` whose OK can be switched off (Cancel always works).
pub(crate) fn feature_ok_cancel_if(ui: &mut egui::Ui, ok_enabled: bool) -> (bool, bool) {
    if crate::theme::is_modern() {
        return modern::feature_ok_cancel_if(ui, ok_enabled);
    }
    let (mut ok, mut cancel) = (false, false);
    ui.separator();
    ui.horizontal(|ui| {
        ok = ui.add_enabled(ok_enabled, egui::Button::new(tr("   OK   "))).clicked();
        cancel = ui.button(tr(" Cancel ")).clicked();
    });
    (ok, cancel)
}

/// A bottom bar with one button that closes the window. Returns true when it was pressed.
pub(crate) fn feature_close(ui: &mut egui::Ui) -> bool {
    if crate::theme::is_modern() {
        modern::feature_close(ui)
    } else {
        ui.separator();
        ui.button(tr(" Close ")).clicked()
    }
}

fn win(title: &str) -> egui::Window<'_> {
    egui::Window::new(trd(title)).id(egui::Id::new(title)).collapsible(false).resizable(false).default_pos(egui::pos2(120.0, 90.0))
}

fn message(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some((t, m)) = app.dlg.message.clone() else { return };
    let mut close = false;
    win(&t).id(egui::Id::new("msgbox")).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        ui.set_max_width(420.0);
        ui.label(m);
        ui.separator();
        if ui.button(tr("   OK   ")).clicked() {
            close = true;
        }
    });
    if close {
        app.dlg.message = None;
    }
}

fn section_cols(ui: &mut egui::Ui, s: &mut crate::model::Section, label: &str, dir: &str, wing: bool) -> bool {
    let mut ch = false;
    ui.vertical(|ui| {
        ui.strong(trd(label));
        ui.horizontal(|ui| {
            ui.label(tr("Airfoil file"));
            ui.add(egui::Label::new(RichText::new(format!("{} ({})", s.airfoil.name, s.airfoil.file)).monospace()).truncate());
        });
        if ui.button(tr("Browse...")).clicked() {
            if let Some(r) = pick_profile(dir, wing) {
                match r {
                    Ok((a, chord)) => {
                        s.set_airfoil(a);
                        if let Some(c) = chord {
                            s.chord = c;
                        }
                        ch = true;
                    }
                    Err(e) => {
                        ui.label(RichText::new(trd(&e)).color(Color32::RED));
                    }
                }
            }
        }
        egui::Grid::new(format!("sec{label}")).num_columns(2).show(ui, |ui| {
            ch |= row(ui, tr("Chord (mm)"), &mut s.chord, 0.5, 2);
            ch |= row(ui, tr("Leading-Edge Margin (mm)"), &mut s.le_margin, 0.5, 2);
            ch |= row(ui, tr("Trailing-Edge Margin (mm)"), &mut s.te_margin, 0.5, 2);
            ch |= row(ui, tr("Washout (deg)"), &mut s.washout, 0.05, 2);
            ch |= row(ui, tr("Basic Height (mm)"), &mut s.basic_height, 0.5, 2);
            ch |= row(ui, tr("Camber (%)"), &mut s.camber, 0.01, 3);
            ch |= row(ui, tr("Thickness (%)"), &mut s.thickness, 0.01, 3);
            ch |= row(ui, tr("Skin (mm)"), &mut s.skin, 0.05, 2);
        });
    });
    ch
}

/// Ask for a profile file; returns the airfoil and, for drawings in complex-shape mode, the chord.
pub fn pick_profile(dir: &str, wing: bool) -> Option<Result<(crate::profile::Airfoil, Option<f64>), String>> {
    let mut d = rfd::FileDialog::new()
        .add_filter(tr("All Co-ordinate Files (*.cor,*.dat,*.dxf,*.plt)"), &["cor", "dat", "dxf", "plt"])
        .add_filter(tr("All Files"), &["*"]);
    if std::path::Path::new(dir).is_dir() {
        d = d.set_directory(dir);
    }
    let p = d.pick_file()?;
    let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let bytes = match std::fs::read(&p) {
        Ok(b) => b,
        Err(_) => return Some(Err(tr("Unable to Open file for Reading").into())),
    };
    let text = String::from_utf8_lossy(&bytes).to_string();
    let lower = name.to_lowercase();
    if lower.ends_with(".dxf") || lower.ends_with(".plt") {
        let pts = if lower.ends_with(".plt") {
            // HPGL plot file
            let v = crate::profile::load_hpgl(&bytes);
            if v.len() < 3 { Err(tr("Invalid .dat file").to_string()) } else { Ok(v) }
        } else {
            crate::profile::load_dxf(&text)
        };
        Some(pts.map(|pts| {
            let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let mut a = crate::profile::airfoil_from_curve(&pts, &stem, wing);
            a.file = name.clone();
            let chord = if wing {
                None
            } else {
                let (mn, mx) = pts.iter().fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q[0]), a.1.max(q[0])));
                Some(mx - mn)
            };
            (a, chord)
        }))
    } else {
        Some(crate::profile::load_coordinates(&text, &name).map(|a| (a, None)))
    }
}

fn panel_params(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut p) = app.dlg.panel.take() else { return };
    let mut open = true;
    let mut keep = true;
    let dir = app.settings.profile_dir.clone();
    win(tr("Panel Parameters")).open(&mut open).show(ctx, |ui| {
        ui.strong(tr("Global"));
        ui.horizontal(|ui| {
            egui::Grid::new("pglob").num_columns(2).show(ui, |ui| {
                row(ui, tr("Foam Thickness (mm)"), &mut p.foam_thickness, 0.5, 2);
                row(ui, tr("Panel span (mm)"), &mut p.span, 1.0, 2);
                row(ui, tr("Sweep Back (mm)"), &mut p.sweep, 0.5, 2);
                let l = if p.dihedral_in_degree { tr("Dihedral (deg)") } else { tr("Dihedral (mm)") };
                row(ui, l, &mut p.dihedral, 0.1, 2);
            });
            ui.vertical(|ui| {
                ui.checkbox(&mut p.wing_panel, tr("Wing panel"));
                ui.checkbox(&mut p.diff_root_tip, tr("Different Root/Tip"));
                ui.checkbox(&mut p.skin, tr("Skin"));
                ui.checkbox(&mut p.x_centered, tr("X centered"));
                // "Delta" (id 1038): the original only keeps its state while the window is open;
                // no code reads it (member +0x734 of the dialog, 0x4061a0)
                let id = egui::Id::new("panel_delta_check");
                let mut delta = ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
                if ui.checkbox(&mut delta, tr("Delta")).changed() {
                    ui.data_mut(|d| d.insert_temp(id, delta));
                }
                ui.checkbox(&mut p.dihedral_in_degree, tr("Dihedral in degree"));
            });
        });
        ui.separator();
        let wing = p.wing_panel;
        ui.horizontal_top(|ui| {
            section_cols(ui, &mut p.root, tr("Root"), &dir, wing);
            ui.add_space(12.0);
            if p.diff_root_tip {
                section_cols(ui, &mut p.tip, tr("Tip"), &dir, wing);
            } else {
                ui.vertical(|ui| {
                    ui.strong(tr("Tip"));
                    ui.label(tr("Same as root.\nTick \"Different Root/Tip\"\nto edit the tip."));
                });
            }
        });
        let ratio = p.tip_section().chord / p.root.chord.max(1e-9);
        ui.label(trd(&format!("Root/tip ratio {:.3}   panel area {:.2} dm2", ratio, p.area_dm2())));
        let (ok, cancel) = ok_cancel(ui);
        if ok {
            p.sync();
            *app.project.panel_mut() = p.clone();
            app.changed();
            keep = false;
        }
        if cancel {
            keep = false;
        }
    });
    if open && keep {
        app.dlg.panel = Some(p);
    }
}

fn spars(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some((mut list, mut sel)) = app.dlg.spars.take() else { return };
    // root and tip chord of the panel (dialog members +0x400, +0x408, set at 0x465b1e)
    let chords = {
        let p = app.project.panel();
        (p.root.chord, p.tip_section().chord)
    };
    let mut open = true;
    let mut keep = true;
    win(tr("Spar configuration")).open(&mut open).show(ctx, |ui| {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(170.0);
                for (i, s) in list.iter().enumerate() {
                    let t = format!("{} {}", if s.active { "●" } else { "○" }, s.label);
                    if ui.selectable_label(sel == i, t).clicked() {
                        sel = i;
                    }
                }
            });
            ui.add_space(12.0);
            let s = &mut list[sel];
            // dialog 210 (DDX 0x459280); enable rules 0x459e50, 0x459b60, 0x459d30
            ui.vertical(|ui| {
                ui.checkbox(&mut s.active, tr("Active Spar"));
                let a = s.active;
                let sole = matches!(s.kind, SparKind::LowerSole | SparKind::UpperSole);
                // three state box: off = tip as root, on = proportional, mixed = independent
                let tri = |ui: &mut egui::Ui, on: bool, mode: u8, label: &str| -> u8 {
                    let mut b = mode == 1;
                    let r = ui.add_enabled(on, egui::Checkbox::new(&mut b, label).indeterminate(mode == 2));
                    if r.clicked() { (mode + 1) % 3 } else { mode }
                };
                let num = |ui: &mut egui::Ui, on: bool, label: &str, v: &mut f64, range: Option<(f64, f64)>| {
                    ui.label(trd(label));
                    let mut d = egui::DragValue::new(v).speed(0.1).max_decimals(2).min_decimals(1);
                    if let Some((lo, hi)) = range {
                        d = d.range(lo..=hi).clamp_existing_to_range(false);
                    }
                    ui.add_enabled(on, d);
                    ui.end_row();
                };
                ui.horizontal(|ui| {
                    ui.label(tr("Label"));
                    ui.add_enabled(a, egui::TextEdit::singleline(&mut s.label));
                });
                ui.add_enabled_ui(a, |ui| {
                    egui::Grid::new("spk").num_columns(4).show(ui, |ui| {
                        for (i, k) in SparKind::ALL.iter().enumerate() {
                            if ui.radio_value(&mut s.kind, *k, tr(k.label())).clicked() && matches!(k, SparKind::LowerSole | SparKind::UpperSole) {
                                // 0x45a780, 0x45a810
                                s.set_thickness_mode(0);
                                s.set_width_mode(1);
                            }
                            if i % 4 == 3 {
                                ui.end_row();
                            }
                        }
                    });
                });
                let mut pct = s.in_percent;
                if ui.add_enabled(a, egui::Checkbox::new(&mut pct, tr("Distance LE-middle spar in %"))).changed() {
                    s.set_in_percent(pct, chords.0, chords.1);
                }
                egui::Grid::new("spg").num_columns(2).show(ui, |ui| {
                    let l = if s.in_percent { tr("Distance p LE-middle spar (%)") } else { tr("Distance p LE-middle spar (mm)") };
                    // DDV in 0x459280: 1..99 in percent, 0..root chord in mm; no position for the rudder
                    let range = if s.in_percent { (1.0, 99.0) } else { (0.0, chords.0) };
                    num(ui, a && s.kind != SparKind::Rudder, l, &mut s.position, Some(range));
                    ui.label("");
                    let m = tri(ui, a && !sole, s.width_mode(), tr("Proportional width"));
                    s.set_width_mode(m);
                    ui.end_row();
                    num(ui, a, tr("Root width (mm)"), &mut s.root_width, None);
                    num(ui, a && s.width_mode() == 2, tr("Tip width (mm)"), &mut s.tip_width, None);
                    ui.label("");
                    let m = tri(ui, a && !sole, s.thickness_mode(), tr("Proportional thickness"));
                    s.set_thickness_mode(m);
                    ui.end_row();
                    num(ui, a, tr("Root thickness (mm)"), &mut s.root_thickness, None);
                    num(ui, a && !sole && s.thickness_mode() == 2, tr("Tip thickness (mm)"), &mut s.tip_thickness, None);
                });
                s.sync_tip(chords.0, chords.1);
                if s.kind == SparKind::LowerRound || s.kind == SparKind::UpperRound {
                    ui.label(RichText::new(tr("Round spar: width = diameter")).weak());
                }
            });
        });
        let (ok, cancel) = ok_cancel(ui);
        if ok {
            app.project.panel_mut().spars = list.clone();
            app.changed();
            keep = false;
        }
        if cancel {
            keep = false;
        }
    });
    if open && keep {
        app.dlg.spars = Some((list, sel));
    }
}

fn xle(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some((mut r, mut t)) = app.dlg.xle.take() else { return };
    let mut open = true;
    let mut keep = true;
    let diff = app.project.panel().diff_root_tip;
    win(tr("X leading-edge configuration")).open(&mut open).show(ctx, |ui| {
        ui.horizontal_top(|ui| {
            for (name, x) in [(tr("Root"), &mut r), (tr("Tip"), &mut t)] {
                if name == "Tip" && !diff {
                    continue;
                }
                ui.vertical(|ui| {
                    ui.strong(name);
                    egui::Grid::new(format!("xle{name}")).num_columns(2).show(ui, |ui| {
                        row(ui, tr("Alpha angle (degree)"), &mut x.alpha, 0.5, 1);
                        row(ui, tr("Beta angle (degree)"), &mut x.beta, 0.5, 1);
                        row(ui, tr("Length l (mm)"), &mut x.length, 0.5, 2);
                        row(ui, tr("Upper height h1 (mm)"), &mut x.h1, 0.5, 2);
                        row(ui, tr("Lower height h2 (mm)"), &mut x.h2, 0.5, 2);
                    });
                });
            }
        });
        ui.label(RichText::new(tr("Alpha: angle between vertical and the lower branch. Beta: angle between vertical and the upper branch. l: clearing distance in front of the LE.")).weak());
        let (ok, cancel) = ok_cancel(ui);
        if ok {
            let p = app.project.panel_mut();
            p.root.xle = r.clone();
            if p.diff_root_tip {
                p.tip.xle = t.clone();
            } else {
                p.tip.xle = r.clone();
            }
            app.changed();
            keep = false;
        }
        if cancel {
            keep = false;
        }
    });
    if open && keep {
        app.dlg.xle = Some((r, t));
    }
}

fn comments(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut c) = app.dlg.comments.take() else { return };
    let mut open = true;
    let mut keep = true;
    win(tr("Comments")).open(&mut open).resizable(true).show(ctx, |ui| {
        ui.add(egui::TextEdit::multiline(&mut c).desired_rows(12).desired_width(420.0));
        ui.separator();
        if ui.button(tr("  Done  ")).clicked() {
            if app.project.comments != c {
                app.project.comments = c.clone();
                app.dirty = true;
            }
            keep = false;
        }
    });
    if open && keep {
        app.dlg.comments = Some(c);
    }
}

fn split(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut v) = app.dlg.split.take() else { return };
    let mut open = true;
    let mut keep = true;
    win(tr("Panel split")).open(&mut open).show(ctx, |ui| {
        ui.label(tr("Position of the split"));
        ui.horizontal(|ui| {
            ui.label(tr("Position in %"));
            ui.add(egui::DragValue::new(&mut v).range(1.0..=99.0).speed(0.5));
        });
        let span = app.project.panel().span;
        ui.label(trd(&format!("= {:.1} mm from the root", span * v / 100.0)));
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button(tr(" Split ")).clicked() {
                app.project.split_current(v);
                app.changed();
                keep = false;
            }
            if ui.button(tr(" Cancel ")).clicked() {
                keep = false;
            }
        });
    });
    if open && keep {
        app.dlg.split = Some(v);
    }
}

fn ellipse(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut st) = app.dlg.ellipse.take() else { return };
    let mut open = true;
    let mut keep = true;
    win(tr("Ellipsoidal wing design")).open(&mut open).show(ctx, |ui| {
        let ro = |ui: &mut egui::Ui, v: f64| {
            let mut t = g15(v);
            ui.add_enabled(false, egui::TextEdit::singleline(&mut t).desired_width(62.0));
        };
        let mut ch = false;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.strong(tr("Ellipse model definition"));
                egui::Grid::new("ell").num_columns(2).show(ui, |ui| {
                    ch |= row(ui, tr("Half-span (mm)"), &mut st.e.half_span, 1.0, 1);
                    ch |= row(ui, tr("Root chord (mm)"), &mut st.e.root_chord, 1.0, 1);
                    ch |= row(ui, tr("Tip chord (mm)"), &mut st.e.tip_chord, 1.0, 1);
                    ch |= row(ui, tr("Symmetry (0 - 100 %)"), &mut st.e.symmetry, 1.0, 1);
                    ui.label(tr("Length/Av. cord (mm)"));
                    ro(ui, st.e.length_ratio());
                    ui.end_row();
                    ui.label(tr("Half wing surface (dm2)"));
                    ro(ui, st.e.ellipse_area_dm2());
                    ui.end_row();
                });
                // 0x425e10..0x425e70: each box runs the calculation and the drawing again
                ch |= ui.checkbox(&mut st.left_ellipse, tr("Display left 1/2 ellipse")).changed();
                ch |= ui.checkbox(&mut st.left_panels, tr("Display left panels")).changed();
                ch |= ui.checkbox(&mut st.right_ellipse, tr("Display right 1/2 ellipse")).changed();
                ch |= ui.checkbox(&mut st.right_panels, tr("Display right panels")).changed();
            });
            if ch {
                st.recompute();
            }
            let (e, c) = (st.e, &st.calc);
            ui.vertical(|ui| {
                // drawing 0x4270d0: the span axis, the half ellipses (0x4279b0, 0x427ce0), the
                // panels (0x4277f0, 0x427fc0, 0x427b20, 0x427e50) and their names (0x428320)
                let (resp, painter) = ui.allocate_painter(egui::vec2(430.0, 190.0), egui::Sense::hover());
                let r = resp.rect;
                painter.rect_filled(r, 0.0, Color32::WHITE);
                let (b, a1, a2) = (e.half_span, e.symmetry * e.root_chord / 100.0, (100.0 - e.symmetry) * e.root_chord / 100.0);
                let s = ((r.width() - 20.0) as f64 / (2.0 * b).max(1.0)).min((r.height() - 50.0) as f64 / e.root_chord.max(1.0)) as f32;
                let y0 = r.top() + 25.0 + (a1 as f32) * s + ((r.height() - 50.0) - e.root_chord as f32 * s) / 2.0;
                let m = |z: f64, y: f64| egui::pos2(r.center().x + z as f32 * s, y0 - y as f32 * s);
                painter.add(egui::Shape::dashed_line(&[m(-b, 0.0), m(b, 0.0)], egui::Stroke::new(1.0_f32, Color32::from_rgb(150, 150, 150)), 3.0, 3.0));
                let red = egui::Stroke::new(1.5_f32, Color32::from_rgb(255, 0, 0));
                let blue = egui::Stroke::new(1.5_f32, Color32::from_rgb(0, 0, 255));
                for (side, on) in [(-1.0, st.left_ellipse), (1.0, st.right_ellipse)] {
                    if !on {
                        continue;
                    }
                    for a in [a1, -a2] {
                        let pts: Vec<egui::Pos2> = (0..=40).map(|i| {
                            let t = std::f64::consts::FRAC_PI_2 * i as f64 / 40.0;
                            m(side * b * t.cos(), a * t.sin())
                        }).collect();
                        painter.add(egui::Shape::line(pts, red));
                    }
                }
                for (side, on) in [(-1.0, st.left_panels), (1.0, st.right_panels)] {
                    if !on {
                        continue;
                    }
                    let mut le = vec![m(side * b, e.symmetry * e.tip_chord / 100.0)];
                    let mut te = vec![m(side * b, -((100.0 - e.symmetry) * e.tip_chord / 100.0))];
                    let mut z = b;
                    for k in 1..=c.n {
                        // line across the outer end of the panel
                        painter.line_segment([m(side * z, e.rear_at(c, k, z)), m(side * z, e.front_at(c, k, z))], blue);
                        let name_x = z - c.l[k] / 2.0;
                        z -= c.l[k];
                        le.push(m(side * z, e.front_at(c, k, z)));
                        te.push(m(side * z, e.rear_at(c, k, z)));
                        let ty = if e.symmetry <= 50.0 { -a2 / 2.0 } else { a1 / 2.0 };
                        painter.text(m(side * name_x, ty), egui::Align2::CENTER_CENTER, format!("T{}", c.n - k + 1), egui::FontId::proportional(10.0), Color32::BLACK);
                    }
                    painter.line_segment([m(0.0, -a2), m(0.0, a1)], blue);
                    painter.add(egui::Shape::line(le, blue));
                    painter.add(egui::Shape::line(te, blue));
                }
                ui.strong(tr("Panels calculation"));
                ui.horizontal(|ui| {
                    ui.label(tr("Number of panels"));
                    ro(ui, c.n as f64);
                    ui.checkbox(&mut st.joined, tr("Joined central panels"));
                });
                ui.horizontal(|ui| {
                    // 1022 (+0x3e0): the calculation sets it to 0, its handler 0x4281c0 is empty
                    ui.label(tr("Central sweep back (mm)"));
                    ro(ui, 0.0);
                    ui.label(tr("Half wing surface (dm2)"));
                    ro(ui, c.panels_area_dm2());
                });
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    egui::Grid::new("ellp").striped(true).show(ui, |ui| {
                        ui.label(tr("Root"));
                        for t in 1..=Ellipse::MAX_PANELS {
                            ui.label(format!("T{t}"));
                        }
                        ui.label(tr("Half-wing"));
                        ui.end_row();
                        let tot = c.totals();
                        for (ri, name) in [tr("Root cord (mm)"), tr("Tip cord (mm)"), tr("Length (mm)"), tr("Sweep back (mm)")].into_iter().enumerate() {
                            ui.label(name);
                            for t in 1..=Ellipse::MAX_PANELS {
                                ro(ui, c.column(t)[ri]);
                            }
                            match ri {
                                2 => ro(ui, tot.0),
                                3 => ro(ui, tot.1),
                                _ => {
                                    ui.label("");
                                }
                            }
                            ui.end_row();
                        }
                    });
                });
            });
        });
        let (ok, cancel) = ok_cancel(ui);
        if ok {
            // 0x467040
            app.project.apply_ellipse(&st.calc);
            app.changed();
            keep = false;
        }
        if cancel {
            keep = false;
        }
    });
    if open && keep {
        app.dlg.ellipse = Some(st);
    }
}

fn table_mgt(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut st) = app.dlg.table_mgt.take() else { return };
    let mut open = true;
    let mut keep = true;
    win(tr("Current table")).open(&mut open).show(ctx, |ui| {
        ui.label(trd(&format!("Current table: {}", st.tables[st.current].name)));
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(200.0);
                for (i, t) in st.tables.iter().enumerate() {
                    if ui.selectable_label(st.sel == i, &t.name).clicked() {
                        st.sel = i;
                        st.name = t.name.clone();
                    }
                }
            });
            ui.vertical(|ui| {
                if ui.button(tr("Validate selection")).clicked() {
                    st.current = st.sel;
                }
                if ui.button(tr("Duplicate")).clicked() {
                    let mut t = st.tables[st.sel].clone();
                    t.name = format!("{} copy", t.name);
                    st.tables.push(t);
                    st.sel = st.tables.len() - 1;
                    st.name = st.tables[st.sel].name.clone();
                }
                if ui.add_enabled(st.tables.len() > 1, egui::Button::new(tr("Delete table"))).clicked() {
                    st.tables.remove(st.sel);
                    st.sel = st.sel.min(st.tables.len() - 1);
                    st.current = st.current.min(st.tables.len() - 1);
                    st.name = st.tables[st.sel].name.clone();
                }
                ui.horizontal(|ui| {
                    ui.label(tr("Table's name"));
                    ui.text_edit_singleline(&mut st.name);
                });
                if ui.button(tr("Edit table name")).clicked() && !st.name.trim().is_empty() {
                    st.tables[st.sel].name = st.name.trim().to_string();
                }
                ui.separator();
                if ui.button(tr("Import old GMFC table (.bd)...")).on_hover_text(tr("Reads a <name>_table.bd file from the old program (and its <name>_foam.bd beside it)")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().add_filter(tr("GMFC table (*.bd)"), &["bd"]).pick_file() {
                        let text = String::from_utf8_lossy(&std::fs::read(&p).unwrap_or_default()).to_string();
                        let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                        // TableNames.bd lists every table of the old installation; else one table file
                        let files: Vec<(String, String)> = if stem.eq_ignore_ascii_case("TableNames") {
                            crate::config::import_table_names(&text)
                                .into_iter()
                                .filter_map(|n| std::fs::read(p.with_file_name(format!("{n}_table.bd"))).ok().map(|b| (n, String::from_utf8_lossy(&b).to_string())))
                                .collect()
                        } else {
                            vec![(stem.trim_end_matches("_table").to_string(), text)]
                        };
                        for (name, text) in files {
                            let mut t = crate::config::import_table_bd(&text, &name);
                            let foam_file = p.with_file_name(format!("{}_foam.bd", name));
                            if let Ok(b) = std::fs::read(&foam_file) {
                                let f = crate::config::import_foam_bd(&String::from_utf8_lossy(&b));
                                if !f.is_empty() {
                                    t.foams = f;
                                }
                            }
                            st.tables.push(t);
                        }
                        st.sel = st.tables.len() - 1;
                        st.name = st.tables[st.sel].name.clone();
                    }
                }
                if ui.button(tr("Export table (.bd)...")).clicked() && st.sel < st.tables.len() {
                    let t = &st.tables[st.sel];
                    save_text(&format!("{}_table.bd", t.name), tr("GMFC table (*.bd)"), "bd", &crate::config::export_table_bd(t));
                }
            });
        });
        let (ok, cancel) = ok_cancel(ui);
        if ok {
            app.settings.tables = st.tables.clone();
            app.settings.current_table = st.current;
            let _ = app.settings.save();
            app.last_cut = None;
            keep = false;
        }
        if cancel {
            keep = false;
        }
    });
    if open && keep {
        app.dlg.table_mgt = Some(st);
    }
}

fn axis_grid(ui: &mut egui::Ui, id: &str, a: &mut crate::config::Axis, name: &str) {
    egui::Grid::new(id).num_columns(2).show(ui, |ui| {
        row_u(ui, tr("Steps per revolution"), &mut a.steps_per_rev, 1, 100000);
        row(ui, tr("Screw thread (mm)"), &mut a.thread, 0.01, 4);
        row_u(ui, tr("Step lost/inverse direction"), &mut a.lost_steps, 0, 10000);
        ui.label(tr("Backlash speed (% of max)"));
        ui.add(egui::DragValue::new(&mut a.backlash_speed).range(1..=100));
        ui.end_row();
        row(ui, tr("Minimum time between steps no acceleration (ms)"), &mut a.min_time, 0.05, 3);
        ui.label(trd(&format!("Maximum speed in {} no acceleration (mm/s)", name)));
        ui.label(format!("{:.3}", a.vmax()));
        ui.end_row();
        row(ui, tr("Minimum time between steps with acceleration (ms)"), &mut a.min_time_acc, 0.05, 3);
        ui.label(trd(&format!("Maximum speed in {} with acceleration (mm/s)", name)));
        ui.label(format!("{:.3}", a.vmax_acc()));
        ui.end_row();
        row_u(ui, tr("Acceleration steps"), &mut a.acc_steps, 0, 100000);
        ui.label("");
        ui.horizontal(|ui| {
            ui.checkbox(&mut a.invert_left, tr("Left axis inversion"));
            ui.checkbox(&mut a.invert_right, tr("Right axis inversion"));
        });
        ui.end_row();
    });
}

fn table_cfg(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut t) = app.dlg.table_cfg.take() else { return };
    let mut open = true;
    let mut keep = true;
    win(tr("Table Configuration")).open(&mut open).show(ctx, |ui| {
        ui.label(trd(&format!("Current table: {}", t.name)));
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.strong(tr("X Axis Configuration"));
                axis_grid(ui, "ax", &mut t.x, tr("X"));
            });
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.strong(tr("Y Axis Configuration"));
                axis_grid(ui, "ay", &mut t.y, tr("Y"));
            });
        });
        ui.separator();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.strong(tr("Dimensions"));
                egui::Grid::new("dims").num_columns(2).show(ui, |ui| {
                    row(ui, tr("Distance bet. wire support (mm)"), &mut t.wire_distance, 1.0, 1);
                    row(ui, tr("X Axis travel (mm)"), &mut t.x_travel, 1.0, 1);
                    row(ui, tr("Y Axis travel (mm)"), &mut t.y_travel, 1.0, 1);
                    row(ui, tr("Zero position in X"), &mut t.zero_x, 0.5, 1);
                    row(ui, tr("Zero position in Y"), &mut t.zero_y, 0.5, 1);
                });
                ui.checkbox(&mut t.reverse_layout, tr("Reverse table layout"));
            });
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.strong(tr("Driver and Hardware Interface"));
                ui.radio_value(&mut t.interface, Interface::GCode, tr("G-code / .cut files (controller software)"));
                ui.radio_value(&mut t.interface, Interface::Usb, tr("USB interface (files)"));
                ui.radio_value(&mut t.interface, Interface::Parallel, tr("Parallel port (old PC only)"));
                ui.checkbox(&mut t.heat_acquisition, tr("Hardware interface with heat acquisition"));
                ui.strong(tr("Miscellaneous"));
                egui::Grid::new("misc").num_columns(2).show(ui, |ui| {
                    row(ui, tr("Timer value (us)"), &mut t.timer_us, 50.0, 0);
                    row(ui, tr("Time for wire heating (sec)"), &mut t.heat_time, 0.5, 1);
                });
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button(tr("   OK   ")).clicked() {
                *app.settings.table_mut() = t.clone();
                let _ = app.settings.save();
                app.last_cut = None;
                keep = false;
            }
            if ui.button(tr(" Cancel ")).clicked() {
                keep = false;
            }
            if ui.button(tr(" Default ")).clicked() {
                let name = t.name.clone();
                let foams = t.foams.clone();
                t = Table { name, foams, ..Table::default() };
            }
        });
    });
    if open && keep {
        app.dlg.table_cfg = Some(t);
    }
}

fn foam_mgt(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut st) = app.dlg.foam_mgt.take() else { return };
    let mut open = true;
    let mut keep = true;
    let table_name = app.settings.table().name.clone();
    win(tr("Foam management")).open(&mut open).show(ctx, |ui| {
        ui.label(trd(&format!("Table: {}", table_name)));
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(190.0);
                for (i, f) in st.foams.iter().enumerate() {
                    if ui.selectable_label(st.sel == i, &f.name).clicked() {
                        st.sel = i;
                    }
                }
                ui.separator();
                ui.text_edit_singleline(&mut st.new_name).on_hover_text(tr("Enter a new name for this material..."));
                ui.horizontal(|ui| {
                    if ui.button(tr("New")).clicked() {
                        let n = if st.new_name.trim().is_empty() { format!("Foam {}", st.foams.len() + 1) } else { st.new_name.trim().to_string() };
                        st.foams.push(Foam::named(&n));
                        st.sel = st.foams.len() - 1;
                        st.new_name.clear();
                    }
                    if ui.button(tr("Rename")).clicked() && !st.new_name.trim().is_empty() && !st.foams.is_empty() {
                        st.foams[st.sel].name = st.new_name.trim().to_string();
                        st.new_name.clear();
                    }
                    if ui.button(tr("Delete")).clicked() && !st.foams.is_empty() {
                        st.foams.remove(st.sel);
                        st.sel = st.sel.saturating_sub(1);
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button(tr("Import .bd")).on_hover_text(tr("Read an old <table>_foam.bd file")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter(tr("GMFC foams (*.bd)"), &["bd"]).pick_file() {
                            let f = crate::config::import_foam_bd(&String::from_utf8_lossy(&std::fs::read(p).unwrap_or_default()));
                            st.foams.extend(f);
                        }
                    }
                    if ui.button(tr("Export .bd")).clicked() {
                        save_text("foam.bd", tr("GMFC foams (*.bd)"), "bd", &crate::config::export_foam_bd(&st.foams));
                    }
                });
            });
            ui.add_space(12.0);
            if let Some(f) = st.foams.get_mut(st.sel) {
                ui.vertical(|ui| {
                    ui.strong(&f.name);
                    ui.radio_value(&mut f.computed_heat, true, tr("Computer controlled heat"));
                    ui.radio_value(&mut f.computed_heat, false, tr("Fixed heat"));
                    egui::Grid::new("foamg").num_columns(2).show(ui, |ui| {
                        if f.computed_heat {
                            row(ui, tr("Speed Smax (mm/s)"), &mut f.vmax, 0.05, 2);
                            row_u(ui, tr("Heat at Smax (%)"), &mut f.heat_max, 0, 100);
                            row(ui, tr("Speed Smin (mm/s)"), &mut f.vmin, 0.05, 2);
                            row_u(ui, tr("Heat at Smin (%)"), &mut f.heat_min, 0, 100);
                        } else {
                            row(ui, tr("Speed S (mm/s)"), &mut f.vmax, 0.05, 2);
                            row_u(ui, tr("Heat (%)"), &mut f.heat_max, 0, 100);
                        }
                        row(ui, tr("Kerf at S (mm)"), &mut f.kerf, 0.01, 3);
                        row(ui, tr("Kerf at S/2 (mm)"), &mut f.kerf_half, 0.01, 3);
                    });
                    // small reference-line chart
                    let (resp, painter) = ui.allocate_painter(egui::vec2(280.0, 110.0), egui::Sense::hover());
                    let r = resp.rect;
                    painter.rect_filled(r, 0.0, Color32::WHITE);
                    let vmax = (f.vmax * 1.2).max(0.5);
                    let mx = |v: f64| r.left() + 8.0 + (v / vmax) as f32 * (r.width() - 16.0);
                    let my = |v: f64, top: f64| r.bottom() - 8.0 - (v / top) as f32 * (r.height() - 16.0);
                    let kp: Vec<egui::Pos2> = (0..=20).map(|i| vmax * i as f64 / 20.0).map(|v| egui::pos2(mx(v), my(f.kerf_at(v), (f.kerf_half * 2.5).max(0.1)))).collect();
                    painter.add(egui::Shape::line(kp, egui::Stroke::new(1.0_f32, Color32::BLUE)));
                    if f.computed_heat {
                        let hp: Vec<egui::Pos2> = (0..=20).map(|i| vmax * i as f64 / 20.0).map(|v| egui::pos2(mx(v), my(f.heat_at(v).clamp(0.0, 100.0), 100.0))).collect();
                        painter.add(egui::Shape::line(hp, egui::Stroke::new(1.0_f32, Color32::RED)));
                    }
                    painter.text(r.left_top() + egui::vec2(6.0, 4.0), egui::Align2::LEFT_TOP, tr("kerf (blue), heat (red) vs speed"), egui::FontId::proportional(10.0), Color32::DARK_GRAY);
                });
            }
        });
        let (ok, cancel) = ok_cancel(ui);
        if ok {
            app.settings.table_mut().foams = st.foams.clone();
            let _ = app.settings.save();
            app.last_cut = None;
            keep = false;
        }
        if cancel {
            keep = false;
        }
    });
    if open && keep {
        app.dlg.foam_mgt = Some(st);
    }
}

fn timer(app: &mut HotWingApp, ctx: &egui::Context) {
    if !app.dlg.timer {
        return;
    }
    let mut open = true;
    let mut done = false;
    let t = app.settings.table().timer_us;
    win(tr("Timer Visualization")).open(&mut open).show(ctx, |ui| {
        ui.label(trd(&format!("Configured value (us): {:.0}", t)));
        ui.label(trd(&format!("Interrupt frequency: {:.0} Hz", 1.0e6 / t.max(1.0))));
        ui.label(trd(&format!("Heat period (100 timer periods): {:.0} ms", t * 100.0 / 1000.0)));
        ui.label(RichText::new(tr("Current value (us): no interface card connected")).color(Color32::DARK_RED));
        ui.label(RichText::new(tr("This version sends cuts to files (.cut or G-code) for a modern controller, so there is no timer card to measure.")).weak());
        if ui.button(tr("  Done  ")).clicked() {
            done = true;
        }
    });
    if !open || done {
        app.dlg.timer = false;
    }
}

fn zero_axis(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut st) = app.dlg.zero.take() else { return };
    let mut open = true;
    let mut keep = true;
    let tbl = app.settings.table().clone();
    win(tr("Zero axis")).open(&mut open).show(ctx, |ui| {
        ui.label(RichText::new(tr("Virtual machine: moves are simulated (no interface card). Use it to check distances, speeds and travel limits.")).weak());
        ui.horizontal(|ui| {
            ui.checkbox(&mut st.synchronized, tr("Synchronized"));
        });
        let names = [tr("XG"), tr("YG"), tr("XD"), tr("YD")];
        let step = [tbl.x.step(), tbl.y.step(), tbl.x.step(), tbl.y.step()];
        egui::Grid::new("zg").num_columns(5).show(ui, |ui| {
            for i in 0..4 {
                ui.label(names[i]);
                ui.label(format!("{:9.3} mm", st.pos[i]));
                let mut mv = 0.0;
                if ui.button(tr("◀ step")).clicked() {
                    mv = -step[i];
                }
                if ui.button(tr("step ▶")).clicked() {
                    mv = step[i];
                }
                ui.add(egui::DragValue::new(&mut st.dist[i]).speed(0.5).suffix(tr(" mm")));
                ui.end_row();
                if mv != 0.0 {
                    st.pos[i] += mv;
                    if st.synchronized {
                        st.pos[(i + 2) % 4] += mv;
                    }
                }
            }
        });
        ui.horizontal(|ui| {
            if ui.button(tr("Move")).clicked() {
                let reps = st.schizo.max(1);
                let mut total = 0.0;
                for r in 0..reps {
                    let sign = if r % 2 == 0 { 1.0 } else { -1.0 };
                    let mut d = st.dist;
                    for v in d.iter_mut() {
                        *v *= sign;
                    }
                    let t = (d[0].abs().max(d[2].abs()) / tbl.x.vmax()).max(d[1].abs().max(d[3].abs()) / tbl.y.vmax());
                    total += t;
                    for i in 0..4 {
                        st.pos[i] += d[i];
                    }
                }
                st.log.push(trd(&format!("Move done in {}", cut::fmt_time(total))));
                let lim = [tbl.x_travel, tbl.y_travel, tbl.x_travel, tbl.y_travel];
                for i in 0..4 {
                    if st.pos[i] - [tbl.zero_x, tbl.zero_y, tbl.zero_x, tbl.zero_y][i] > lim[i] || st.pos[i] < -lim[i] {
                        st.log.push(trd(&format!("{} axis limit overflow", names[i])));
                    }
                }
            }
            if ui.button(tr("Raz")).clicked() {
                st.dist = [0.0; 4];
            }
            if ui.button(tr("Chs")).clicked() {
                for v in st.dist.iter_mut() {
                    *v = -*v;
                }
            }
            ui.label(tr("Schizo Num"));
            ui.add(egui::DragValue::new(&mut st.schizo).range(1..=100));
        });
        ui.separator();
        ui.strong(tr("Motor speed"));
        let timer_ms = tbl.timer_us / 1000.0;
        ui.horizontal(|ui| {
            ui.label(tr("Min time between steps (ms)"));
            if ui.small_button("▼").clicked() {
                st.min_time = (st.min_time - timer_ms).max(timer_ms);
            }
            ui.label(format!("{:.3}", st.min_time));
            if ui.small_button("▲").clicked() {
                st.min_time += timer_ms;
            }
            let a = crate::config::Axis { min_time: st.min_time, ..tbl.x.clone() };
            ui.label(format!("= {:.2} mm/s", a.vmax()));
        });
        ui.horizontal(|ui| {
            ui.label(tr("Min time with acceleration (ms)"));
            if ui.small_button("▼").clicked() {
                st.min_time_acc = (st.min_time_acc - timer_ms).max(timer_ms);
            }
            ui.label(format!("{:.3}", st.min_time_acc));
            if ui.small_button("▲").clicked() {
                st.min_time_acc += timer_ms;
            }
        });
        for l in st.log.iter().rev().take(4) {
            ui.label(RichText::new(l).color(Color32::DARK_GREEN));
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button(tr("Set Zero")).clicked() {
                let t = app.settings.table_mut();
                t.x.min_time = st.min_time;
                t.y.min_time = st.min_time.max(t.y.min_time.min(st.min_time));
                t.x.min_time_acc = st.min_time_acc;
                let _ = app.settings.save();
                keep = false;
            }
            if ui.button(tr(" Cancel ")).clicked() {
                keep = false;
            }
        });
    });
    if open && keep {
        app.dlg.zero = Some(st);
    }
}

fn color_row(ui: &mut egui::Ui, label: &str, c: &mut [u8; 3]) {
    ui.label(trd(label));
    ui.color_edit_button_srgb(c);
    ui.end_row();
}

fn files(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut s) = app.dlg.files.take() else { return };
    let mut open = true;
    let mut keep = true;
    win(tr("Directories and configuration")).open(&mut open).show(ctx, |ui| {
        egui::Grid::new("dirs").num_columns(3).show(ui, |ui| {
            for (label, v) in [(tr("Profile Directory"), &mut s.profile_dir), (tr("Project Directory"), &mut s.project_dir)] {
                ui.label(label);
                ui.add(egui::TextEdit::singleline(v).desired_width(320.0));
                if ui.button(tr("Browse")).clicked() {
                    if let Some(p) = rfd::FileDialog::new().pick_folder() {
                        *v = p.to_string_lossy().to_string();
                    }
                }
                ui.end_row();
            }
            ui.label(tr("Configuration Directory"));
            ui.label(crate::config::config_dir().to_string_lossy().to_string());
            ui.end_row();
            ui.label(tr("Finished Cutting Sound"));
            ui.add(egui::TextEdit::singleline(&mut s.finish_sound).desired_width(320.0));
            if ui.button(tr("Browse")).clicked() {
                if let Some(p) = rfd::FileDialog::new().add_filter(tr("Sound (*.wav)"), &["wav"]).pick_file() {
                    s.finish_sound = p.to_string_lossy().to_string();
                }
            }
            ui.end_row();
        });
        ui.checkbox(&mut s.auto_update, tr("Detection of new HotWing versions through the net")).on_hover_text(tr("HotWing asks GitHub for a newer version when it starts, downloads it and uses it after a restart."));
        ui.separator();
        ui.horizontal_top(|ui| {
            egui::Grid::new("colr").num_columns(2).show(ui, |ui| {
                ui.strong(tr("Root profile colors"));
                ui.end_row();
                color_row(ui, tr("Upper surface"), &mut s.colors.root_upper);
                color_row(ui, tr("Lower surface"), &mut s.colors.root_lower);
            });
            egui::Grid::new("colt").num_columns(2).show(ui, |ui| {
                ui.strong(tr("Tip profile colors"));
                ui.end_row();
                color_row(ui, tr("Upper surface"), &mut s.colors.tip_upper);
                color_row(ui, tr("Lower surface"), &mut s.colors.tip_lower);
            });
            egui::Grid::new("colm").num_columns(2).show(ui, |ui| {
                ui.strong(tr("Messages"));
                ui.end_row();
                color_row(ui, tr("Comments"), &mut s.colors.message);
                color_row(ui, tr("Error"), &mut s.colors.error);
            });
        });
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button(tr("  Done  ")).clicked() {
                app.settings = s.clone();
                let _ = app.settings.save();
                keep = false;
            }
            if ui.button(tr(" Default ")).clicked() {
                let d = Settings::default();
                s.profile_dir = d.profile_dir;
                s.project_dir = d.project_dir;
                s.colors = d.colors;
                s.finish_sound.clear();
            }
            if ui.button(tr(" Cancel ")).clicked() {
                keep = false;
            }
        });
    });
    if open && keep {
        app.dlg.files = Some(s);
    }
}

fn panel_cut(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut st) = app.dlg.cut.take() else { return };
    let mut open = true;
    let mut keep = true;
    let mut ch = false;
    let table = app.settings.table().clone();
    let colors = app.settings.colors.clone();
    win(tr("Panel Cutting")).open(&mut open).show(ctx, |ui| {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(330.0);
                let o = &mut st.opt;
                ui.strong(tr("Section"));
                ui.horizontal(|ui| {
                    ch |= ui.radio_value(&mut o.right_wing, true, tr("Right")).changed();
                    ch |= ui.radio_value(&mut o.right_wing, false, tr("Left")).changed();
                    ui.separator();
                    ch |= ui.radio_value(&mut o.top_first, true, tr("Top")).changed();
                    ch |= ui.radio_value(&mut o.top_first, false, tr("Bottom")).changed();
                });
                ui.strong(tr("Wire Kerf Compensation"));
                ui.horizontal(|ui| {
                    ch |= ui.checkbox(&mut o.kerf_profile, tr("Profile")).changed();
                    ch |= ui.checkbox(&mut o.kerf_lower_ref, tr("Ref. Lower Surface")).changed();
                });
                ui.strong(tr("Block Trimming"));
                ui.horizontal(|ui| {
                    for (t, l) in [(Trimming::None, tr("None")), (Trimming::Before, tr("Before")), (Trimming::While, tr("While")), (Trimming::After, tr("After")), (Trimming::Only, tr("Only"))] {
                        ch |= ui.radio_value(&mut o.trimming, t, l).changed();
                    }
                });
                egui::Grid::new("pc1").num_columns(2).show(ui, |ui| {
                    ch |= row(ui, tr("Clearance (mm)"), &mut o.clearance, 1.0, 1);
                });
                ui.strong(tr("Block Position"));
                ch |= ui.checkbox(&mut o.centered, tr("Block Centered in Z")).changed();
                egui::Grid::new("pc2").num_columns(2).show(ui, |ui| {
                    if !o.centered {
                        ch |= row(ui, tr("Root Axis Offset (mm)"), &mut o.root_axis_offset, 1.0, 1);
                    }
                    ch |= row(ui, tr("Offset X0 (mm)"), &mut o.offset_x0, 0.5, 1);
                    ch |= row(ui, tr("Wedge Y0 (mm)"), &mut o.wedge_y0, 0.5, 1);
                    ch |= row(ui, tr("Margin outside Block (mm)"), &mut o.margin_outside, 0.5, 1);
                });
                ui.strong(tr("Intermediate Section"));
                ch |= ui.checkbox(&mut o.intermediate, tr("Section")).changed();
                if o.intermediate {
                    egui::Grid::new("pc3").num_columns(2).show(ui, |ui| {
                        ch |= row(ui, tr("Position Z (mm)"), &mut o.intermediate_z, 1.0, 1);
                    });
                    ui.horizontal(|ui| {
                        ch |= ui.radio_value(&mut o.intermediate_root_part, true, tr("Root part")).changed();
                        ch |= ui.radio_value(&mut o.intermediate_root_part, false, tr("Tip part")).changed();
                    });
                }
                ui.strong(tr("Cut parameters"));
                ui.horizontal(|ui| {
                    ui.label(tr("Foam Type"));
                    if foam_combo(ui, "pcfoam", &table.foams, &mut st.foam) {
                        ch = true;
                    }
                });
                let o = &mut st.opt;
                let fixed = table.foams.iter().find(|f| f.name == st.foam).map(|f| !f.computed_heat).unwrap_or(false);
                ui.horizontal(|ui| {
                    ui.label(tr("Cut speed"));
                    ch |= ui.radio_value(&mut o.speed, SpeedChoice::Auto, if fixed { tr("Measured") } else { tr("Maximum") }).changed();
                    ch |= ui.radio_value(&mut o.speed, SpeedChoice::User, tr("User choice")).changed();
                    if o.speed == SpeedChoice::User {
                        ch |= ui.add(egui::DragValue::new(&mut o.user_speed).speed(0.05).range(0.05..=50.0).suffix(tr(" mm/s"))).changed();
                    }
                });
                ch |= ui.checkbox(&mut o.raise_at_max, tr("Accelerated Positioning")).changed();
                ch |= ui.checkbox(&mut o.cut_accel, tr("Cutting with acceleration")).changed();
                ui.strong(tr("Repeat"));
                ui.horizontal(|ui| {
                    ui.label(tr("Number"));
                    ch |= ui.add(egui::DragValue::new(&mut o.repeat).range(1..=20)).changed();
                    ch |= ui.checkbox(&mut o.intertwined, tr("L/R panel intertwined")).changed();
                    ch |= ui.checkbox(&mut o.separation, tr("Block separation")).changed();
                });
            });
            ui.add_space(12.0);
            ui.vertical(|ui| {
                crate::views::table_views(ui, app.project.panel(), &table, &st.opt, egui::vec2(430.0, 300.0));
                if let Some(r) = &st.result {
                    let info = r.info.clone();
                    messages(ui, &r.errors, &info, &colors);
                }
                ui.horizontal(|ui| {
                    ui.checkbox(&mut st.step_details, tr("Step Details"));
                    ui.label(tr("G-code axes"));
                    for i in 0..4 {
                        let mut s = st.gcode.letters[i].to_string();
                        if ui.add(egui::TextEdit::singleline(&mut s).desired_width(14.0)).changed() {
                            if let Some(c) = s.chars().last() {
                                st.gcode.letters[i] = c.to_ascii_uppercase();
                            }
                        }
                    }
                });
                if !st.status.is_empty() {
                    ui.label(RichText::new(&st.status).color(Color32::DARK_GREEN));
                }
            });
        });
        ui.separator();
        let ok = st.result.as_ref().map(|r| r.errors.is_empty()).unwrap_or(false);
        ui.horizontal(|ui| {
            if ui.add_enabled(ok, egui::Button::new(tr("   Cut   "))).on_hover_text(tr("Run the cut on the virtual machine (preview)")).clicked() {
                if let Some(r) = &st.result {
                    app.dlg.preview = Some(PreviewState::new(r.traj.clone(), trd(&format!("Panel {} cut", app.project.current + 1))));
                    app.dlg.preview.as_mut().unwrap().playing = true;
                }
            }
            if ui.add_enabled(ok, egui::Button::new(tr("Cut to File"))).on_hover_text(tr("Write a .cut script")).clicked() {
                if let Some(r) = &st.result {
                    if let Some(m) = save_text(&format!("panel{}.cut", app.project.current + 1), tr("Scripts cut (*.cut)"), "cut", &cut::write_cut(&r.traj, &table, st.step_details)) {
                        st.status = m;
                    }
                }
            }
            if ui.add_enabled(ok, egui::Button::new(tr("Export G-code"))).on_hover_text(tr("Write a 4-axis G-code file for a hot-wire controller")).clicked() {
                if let Some(r) = &st.result {
                    if let Some(m) = save_text(&format!("panel{}.nc", app.project.current + 1), tr("G-code (*.nc)"), "nc", &cut::write_gcode(&r.traj, &st.gcode)) {
                        st.status = m;
                    }
                }
            }
            if ui.button(tr(" Cancel ")).clicked() {
                keep = false;
            }
        });
    });
    if ch {
        if app.project.foam != st.foam {
            app.project.foam = st.foam.clone();
            app.dirty = true;
        }
        st.recompute(&app.project, &app.settings);
        st.status.clear();
    }
    app.cut_opts = st.opt.clone();
    app.last_cut = st.result.clone();
    if open && keep {
        app.dlg.cut = Some(st);
    }
}

/// Shared bottom part of the simple-cut dialogs: messages, Cut / Cut to File / G-code / Cancel.
fn simple_buttons(
    ui: &mut egui::Ui,
    app: &mut HotWingApp,
    status: &mut Vec<String>,
    make: &dyn Fn(&Table, Option<&Foam>) -> Result<Trajectory, String>,
    title: &str,
    file: &str,
) -> bool {
    let table = app.settings.table().clone();
    let colors = app.settings.colors.clone();
    let (errs, info): (Vec<String>, Vec<String>) = status.iter().cloned().partition(|s| !s.starts_with("Cut time") && !s.starts_with("Saved"));
    messages(ui, &errs, &info, &colors);
    let mut keep = true;
    ui.separator();
    ui.horizontal(|ui| {
        let run = |kind: u8, status: &mut Vec<String>, app: &mut HotWingApp| {
            match make(&table, None) {
                Ok(t) => {
                    if !finish_simple(&table, &t, status) {
                        return;
                    }
                    match kind {
                        0 => {
                            let mut p = PreviewState::new(t, title.to_string());
                            p.playing = true;
                            app.dlg.preview = Some(p);
                        }
                        1 => {
                            if let Some(m) = save_text(&format!("{file}.cut"), tr("Scripts cut (*.cut)"), "cut", &cut::write_cut(&t, &table, false)) {
                                status.push(m);
                            }
                        }
                        _ => {
                            if let Some(m) = save_text(&format!("{file}.nc"), tr("G-code (*.nc)"), "nc", &cut::write_gcode(&t, &GcodeOptions::default())) {
                                status.push(m);
                            }
                        }
                    }
                }
                Err(e) => {
                    status.clear();
                    status.push(e);
                }
            }
        };
        if ui.button(tr("   Cut   ")).clicked() {
            run(0, status, app);
        }
        if ui.button(tr("Cut to File")).clicked() {
            run(1, status, app);
        }
        if ui.button(tr("Export G-code")).clicked() {
            run(2, status, app);
        }
        if ui.button(tr(" Done ")).clicked() {
            keep = false;
        }
    });
    keep
}

fn foam_and_speed(ui: &mut egui::Ui, id: &str, foams: &[Foam], foam: &mut String, speed: &mut f64) {
    ui.horizontal(|ui| {
        ui.label(tr("Foam type"));
        if foam_combo(ui, id, foams, foam) {
            if let Some(f) = foams.iter().find(|f| &f.name == foam) {
                *speed = foam_speed(f);
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label(tr("Cut speed"));
        ui.add(egui::DragValue::new(speed).speed(0.05).range(0.05..=50.0).suffix(tr(" mm/s")));
    });
}

fn find_foam(table: &Table, name: &str) -> Result<Foam, String> {
    table.foams.iter().find(|f| f.name == name).cloned().ok_or_else(|| tr("Invalid foam type, select a new foam").to_string())
}

fn foam_cut(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut st) = app.dlg.foam_cut.take() else { return };
    let mut open = true;
    let mut keep = true;
    let foams = app.settings.table().foams.clone();
    win(tr("Foam Cut")).open(&mut open).show(ctx, |ui| {
        foam_and_speed(ui, "fcfoam", &foams, &mut st.foam, &mut st.speed);
        ui.checkbox(&mut st.raise_at_max, tr("Raise Wire at maximum speed"));
        ui.checkbox(&mut st.horizontal, tr("Horizontal cut"));
        egui::Grid::new("fcg").num_columns(2).show(ui, |ui| {
            if st.horizontal {
                row(ui, tr("Offset in Y (mm)"), &mut st.y, 0.5, 2);
                row(ui, tr("Cut width (mm)"), &mut st.width, 1.0, 0);
            } else {
                row(ui, tr("Height of cut (mm)"), &mut st.height, 0.5, 2);
                ui.checkbox(&mut st.angle, tr("Angle"));
                ui.end_row();
                if st.angle {
                    row(ui, tr("Alpha angle (degree)"), &mut st.alpha, 0.1, 2);
                } else {
                    row(ui, tr("Width of cut (mm)"), &mut st.x, 0.5, 2);
                }
            }
        });
        let snap = st_clone_fc(&st);
        let mut status = std::mem::take(&mut st.status);
        keep = simple_buttons(
            ui,
            app,
            &mut status,
            &|t, _| find_foam(t, &snap.foam).map(|f| foam_cut_traj(&snap, t, &f)),
            tr("Foam cut"),
            "foamcut",
        );
        st.status = status;
    });
    if open && keep {
        app.dlg.foam_cut = Some(st);
    }
}

fn st_clone_fc(s: &FoamCutState) -> FoamCutState {
    FoamCutState { foam: s.foam.clone(), status: Vec::new(), ..*s }
}

fn shaping(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut st) = app.dlg.shaping.take() else { return };
    let mut open = true;
    let mut keep = true;
    let foams = app.settings.table().foams.clone();
    win(tr("Block shaping")).open(&mut open).show(ctx, |ui| {
        foam_and_speed(ui, "bsfoam", &foams, &mut st.foam, &mut st.speed);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.strong(tr("Block position in X"));
                egui::Grid::new("bs1").num_columns(2).show(ui, |ui| {
                    row(ui, tr("X0 offset (mm)"), &mut st.x0, 1.0, 0);
                });
                ui.strong(tr("Block position in Z"));
                // 0x416cf0: ticking the box fills the offset with half the free width
                if ui.checkbox(&mut st.centered, tr("Block centered")).changed() && st.centered {
                    st.left_offset = centered_offset(app.settings.table(), st.length);
                }
                if !st.centered {
                    egui::Grid::new("bs2").num_columns(2).show(ui, |ui| {
                        row(ui, tr("Left axis offset (mm)"), &mut st.left_offset, 1.0, 0);
                    });
                }
                ui.strong(tr("Clearance height"));
                egui::Grid::new("bs3").num_columns(2).show(ui, |ui| {
                    row(ui, tr("Y dimension (mm)"), &mut st.clearance, 1.0, 1);
                });
            });
            ui.vertical(|ui| {
                ui.strong(tr("Block dimensions"));
                egui::Grid::new("bs4").num_columns(2).show(ui, |ui| {
                    row(ui, tr("Left width (mm)"), &mut st.left_width, 0.5, 1);
                    row(ui, tr("Right width (mm)"), &mut st.right_width, 0.5, 1);
                    row(ui, tr("L-R taper (mm)"), &mut st.taper, 0.5, 1);
                    row(ui, tr("Length (mm)"), &mut st.length, 1.0, 1);
                });
            });
        });
        let snap = st_clone_bs(&st);
        let mut status = std::mem::take(&mut st.status);
        keep = simple_buttons(ui, app, &mut status, &|t, _| find_foam(t, &snap.foam).and_then(|f| shaping_traj(&snap, t, &f)), tr("Block shaping"), "shaping");
        st.status = status;
    });
    if open && keep {
        app.dlg.shaping = Some(st);
    }
}

fn st_clone_bs(s: &ShapingState) -> ShapingState {
    ShapingState { foam: s.foam.clone(), status: Vec::new(), ..*s }
}

fn spar_cut(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut st) = app.dlg.spar_cut.take() else { return };
    let mut open = true;
    let mut keep = true;
    let foams = app.settings.table().foams.clone();
    win(tr("Spar Cut")).open(&mut open).show(ctx, |ui| {
        foam_and_speed(ui, "scfoam", &foams, &mut st.foam, &mut st.speed);
        ui.horizontal(|ui| {
            ui.radio_value(&mut st.round, false, tr("Rectangular spar"));
            ui.radio_value(&mut st.round, true, tr("Round spar"));
        });
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.strong(tr("Block position"));
                egui::Grid::new("sc1").num_columns(2).show(ui, |ui| {
                    row(ui, tr("Offset X0 (mm)"), &mut st.x0, 1.0, 0);
                    row(ui, tr("Left axis offset (mm)"), &mut st.left_offset, 1.0, 0);
                });
                ui.strong(tr("Block dimensions"));
                egui::Grid::new("sc2").num_columns(2).show(ui, |ui| {
                    row(ui, tr("Length (mm)"), &mut st.length, 1.0, 1);
                    row(ui, tr("Height (mm)"), &mut st.height, 0.5, 1);
                });
            });
            ui.vertical(|ui| {
                egui::Grid::new("sc3").num_columns(3).show(ui, |ui| {
                    ui.label("");
                    ui.label(tr("Left (mm)"));
                    ui.label(tr("Right (mm)"));
                    ui.end_row();
                    ui.label(tr("Position P"));
                    ui.add(egui::DragValue::new(&mut st.pos_left).speed(0.5));
                    ui.add(egui::DragValue::new(&mut st.pos_right).speed(0.5));
                    ui.end_row();
                    ui.label(tr("Wide l"));
                    ui.add(egui::DragValue::new(&mut st.width_left).speed(0.1));
                    ui.add(egui::DragValue::new(&mut st.width_right).speed(0.1));
                    ui.end_row();
                    ui.label(tr("Depth e"));
                    ui.add(egui::DragValue::new(&mut st.depth_left).speed(0.1));
                    ui.add(egui::DragValue::new(&mut st.depth_right).speed(0.1));
                    ui.end_row();
                });
            });
        });
        let snap = st_clone_sc(&st);
        let mut status = std::mem::take(&mut st.status);
        keep = simple_buttons(ui, app, &mut status, &|t, _| find_foam(t, &snap.foam).and_then(|f| spar_traj(&snap, t, &f)), tr("Spar cut"), "spar");
        st.status = status;
    });
    if open && keep {
        app.dlg.spar_cut = Some(st);
    }
}

fn st_clone_sc(s: &SparCutState) -> SparCutState {
    SparCutState { foam: s.foam.clone(), status: Vec::new(), ..*s }
}

fn cleaning(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut st) = app.dlg.cleaning.take() else { return };
    let mut open = true;
    let mut keep = true;
    win(tr("Wire Cleaning")).open(&mut open).show(ctx, |ui| {
        egui::Grid::new("wc").num_columns(2).show(ui, |ui| {
            row(ui, tr("Wire height (mm)"), &mut st.height, 1.0, 1);
            row_u(ui, tr("Cleaning time (sec)"), &mut st.time, 0, 100000);
            row_u(ui, tr("Heat (%)"), &mut st.heat, 0, 100);
        });
        let (h, t, heat) = (st.height, st.time, st.heat);
        let mut status = std::mem::take(&mut st.status);
        keep = simple_buttons(
            ui,
            app,
            &mut status,
            &|tbl, _| cleaning_traj(&CleaningState { height: h, time: t, heat, status: Vec::new() }, tbl),
            tr("Wire cleaning"),
            "cleaning",
        );
        st.status = status;
    });
    if open && keep {
        app.dlg.cleaning = Some(st);
    }
}

fn test_cut(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut st) = app.dlg.test_cut.take() else { return };
    let mut open = true;
    let mut keep = true;
    let foams = app.settings.table().foams.clone();
    win(tr("Test Cut")).open(&mut open).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.label(tr("Foam type"));
            if foam_combo(ui, "tcfoam", &foams, &mut st.foam) {
                if let Some(f) = foams.iter().find(|f| f.name == st.foam) {
                    // 0x417820: speed S and heat of the foam
                    st.speed = foam_speed(f);
                    st.heat = f.heat_max;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr("Cut speed"));
            ui.add(egui::DragValue::new(&mut st.speed).speed(0.05).range(0.05..=50.0).suffix(tr(" mm/s")));
            ui.label(tr("Heat (%)"));
            ui.add(egui::DragValue::new(&mut st.heat).range(1..=99));
        });
        ui.checkbox(&mut st.top_first, tr("Start with the top"));
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.strong(tr("Block position in X"));
                egui::Grid::new("tc1").num_columns(2).show(ui, |ui| {
                    row(ui, tr("X0 offset (mm)"), &mut st.x0, 1.0, 0);
                });
                ui.strong(tr("Block position in Z"));
                ui.checkbox(&mut st.centered, tr("Block centered"));
                if !st.centered {
                    egui::Grid::new("tc2").num_columns(2).show(ui, |ui| {
                        row(ui, tr("Left axis offset (mm)"), &mut st.left_offset, 1.0, 0);
                    });
                }
                ui.strong(tr("Space between Cuts"));
                egui::Grid::new("tc3").num_columns(2).show(ui, |ui| {
                    row(ui, tr("Height (mm)"), &mut st.height, 1.0, 0);
                    row(ui, tr("Spacing (mm)"), &mut st.spacing, 1.0, 0);
                    st.height = st.height.max(1.0);
                    st.spacing = st.spacing.max(1.0);
                    // 1045 follows the two fields above (0x4179d0, 0x417a60)
                    ui.label(tr("Number of cuts"));
                    ui.label(st.cuts().to_string());
                    ui.end_row();
                });
                ui.strong(tr("Clearance Height"));
                egui::Grid::new("tc5").num_columns(2).show(ui, |ui| {
                    row(ui, tr("Y dimension (mm)"), &mut st.clearance, 1.0, 1);
                });
            });
            ui.vertical(|ui| {
                ui.strong(tr("Block Dimensions"));
                egui::Grid::new("tc4").num_columns(2).show(ui, |ui| {
                    row(ui, tr("Left width (mm)"), &mut st.left_width, 1.0, 0);
                    row(ui, tr("Right width (mm)"), &mut st.right_width, 1.0, 0);
                    row(ui, tr("Taper L-R (mm)"), &mut st.taper, 1.0, 0);
                    row(ui, tr("Length (mm)"), &mut st.length, 1.0, 1);
                });
            });
        });
        ui.label(RichText::new(tr("Measure the slices: kerf = spacing - slice thickness. Enter it in Foam management.")).weak());
        let snap = st_clone_tc(&st);
        let mut status = std::mem::take(&mut st.status);
        keep = simple_buttons(ui, app, &mut status, &|t, _| find_foam(t, &snap.foam).and_then(|f| test_traj(&snap, t, &f)), tr("Test cut"), "testcut");
        st.status = status;
    });
    if open && keep {
        app.dlg.test_cut = Some(st);
    }
}

fn st_clone_tc(s: &TestCutState) -> TestCutState {
    TestCutState { foam: s.foam.clone(), status: Vec::new(), ..*s }
}

fn preview(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut st) = app.dlg.preview.take() else { return };
    let mut open = true;
    let mut keep = true;
    let total = st.traj.total_time();
    let now = ctx.input(|i| i.time);
    if st.playing && !st.suspended {
        if let Some(l) = st.last {
            st.t = (st.t + (now - l) * st.factor).min(total);
        }
        st.last = Some(now);
        if st.t >= total {
            st.playing = false;
            st.last = None;
        }
        ctx.request_repaint();
    } else {
        st.last = None;
    }
    let table = app.settings.table().clone();
    win(&trd(&format!("{} - virtual cut", st.title))).id(egui::Id::new("preview")).open(&mut open).resizable(true).show(ctx, |ui| {
        crate::views::trajectory_view(ui, &st.traj, Some(st.t), egui::vec2(620.0, 360.0));
        // current heat
        let mut heat = 0;
        let mut acc = 0.0;
        let mut label = String::new();
        for s in &st.traj.segs {
            match s {
                cut::Seg::Heat(h) => heat = *h,
                cut::Seg::Comment(c) => label = c.clone(),
                cut::Seg::Move { t, .. } => {
                    acc += t;
                    if acc >= st.t {
                        break;
                    }
                }
                _ => {}
            }
        }
        ui.horizontal(|ui| {
            ui.label(format!("{} / {}", cut::fmt_time(st.t), cut::fmt_time(total)));
            ui.separator();
            ui.label(trd(&format!("Heat {} %", heat)));
            ui.separator();
            ui.label(trd(&label));
        });
        ui.add(egui::ProgressBar::new((st.t / total.max(1e-9)) as f32).desired_width(600.0));
        if st.suspended {
            ui.strong(tr("Cut suspended. What's next?"));
        }
        ui.horizontal(|ui| {
            if !st.playing {
                if ui.button(tr("▶ Run")).clicked() {
                    if st.t >= total {
                        st.t = 0.0;
                    }
                    st.playing = true;
                    st.suspended = false;
                }
            } else if !st.suspended {
                if ui.button(tr("⏸ Pause")).clicked() {
                    st.suspended = true;
                }
            } else {
                if ui.button(tr("Start again")).clicked() {
                    st.suspended = false;
                }
                if ui.button(tr("Stop and return to zero")).clicked() {
                    st.suspended = false;
                    st.playing = false;
                    st.t = 0.0;
                }
            }
            ui.label(tr("Simulation speed"));
            egui::ComboBox::from_id_salt("pfac").width(60.0).selected_text(format!("x{}", st.factor)).show_ui(ui, |ui| {
                for f in [1.0, 2.0, 5.0, 10.0, 50.0, 200.0] {
                    ui.selectable_value(&mut st.factor, f, format!("x{f}"));
                }
            });
            ui.add(egui::Slider::new(&mut st.t, 0.0..=total.max(0.001)).show_value(false));
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.checkbox(&mut st.step_details, tr("Step Details"));
            if ui.button(tr("Save .cut")).clicked() {
                if let Some(m) = save_text("cut.cut", tr("Scripts cut (*.cut)"), "cut", &cut::write_cut(&st.traj, &table, st.step_details)) {
                    st.status = m;
                }
            }
            if ui.button(tr("Save G-code")).clicked() {
                if let Some(m) = save_text("cut.nc", tr("G-code (*.nc)"), "nc", &cut::write_gcode(&st.traj, &st.gcode)) {
                    st.status = m;
                }
            }
            if ui.button(tr(" Close ")).clicked() {
                keep = false;
            }
            ui.label(RichText::new(&st.status).color(Color32::DARK_GREEN));
        });
        if !st.playing && st.t >= total && total > 0.0 {
            ui.label(RichText::new(tr("Cut finished.")).color(Color32::DARK_GREEN));
        }
    });
    if open && keep {
        app.dlg.preview = Some(st);
    }
}

fn align(app: &mut HotWingApp, ctx: &egui::Context) {
    let Some(mut st) = app.dlg.align.take() else { return };
    let mut open = true;
    let mut keep = true;
    win(tr("Alignment mode")).open(&mut open).resizable(true).show(ctx, |ui| {
        ui.label(trd(&format!("Root: {} points   Tip: {} points", st.root.len(), st.tip.len())));
        let (resp, painter) = ui.allocate_painter(egui::vec2(560.0, 320.0), egui::Sense::hover());
        let r = resp.rect;
        painter.rect_filled(r, 0.0, Color32::WHITE);
        // superposed and centred
        let cr = crate::profile::centroid(&st.root);
        let ct = crate::profile::centroid(&st.tip);
        let mut ext: f64 = 1e-6;
        for p in st.root.iter().map(|p| [p[0] - cr[0], p[1] - cr[1]]).chain(st.tip.iter().map(|p| [p[0] - ct[0], p[1] - ct[1]])) {
            ext = ext.max(p[0].abs() * 1.6).max(p[1].abs() * 2.8);
        }
        let s = (r.width() as f64 / 1.7 / ext).min(r.height() as f64 / 2.9 / ext * 1.0) as f32 * 1.0;
        let m = |p: P, c: P| egui::pos2(r.center().x + (p[0] - c[0]) as f32 * s, r.center().y - (p[1] - c[1]) as f32 * s);
        let rp: Vec<egui::Pos2> = st.root.iter().map(|p| m(*p, cr)).collect();
        let tp: Vec<egui::Pos2> = st.tip.iter().map(|p| m(*p, ct)).collect();
        if st.grid {
            for q in rp.iter().chain(tp.iter()) {
                painter.line_segment([r.center(), *q], egui::Stroke::new(0.5_f32, Color32::LIGHT_GRAY));
            }
        }
        painter.add(egui::Shape::line(rp.clone(), egui::Stroke::new(1.0_f32, Color32::RED)));
        painter.add(egui::Shape::line(tp.clone(), egui::Stroke::new(1.0_f32, Color32::from_rgb(0, 140, 0))));
        if let Some(p) = rp.first() {
            painter.circle_stroke(*p, 4.0, egui::Stroke::new(1.5_f32, Color32::BLUE));
            painter.text(*p + egui::vec2(5.0, -5.0), egui::Align2::LEFT_BOTTOM, "0", egui::FontId::proportional(11.0), Color32::BLUE);
        }
        if let Some(p) = tp.first() {
            painter.circle_stroke(*p, 4.0, egui::Stroke::new(1.5_f32, Color32::BLUE));
        }
        if st.zero < rp.len() {
            painter.circle_filled(rp[st.zero], 3.0, Color32::BLACK);
        }
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("Close shapes")).clicked() {
                for c in [&mut st.root, &mut st.tip] {
                    if c.len() > 1 && c.first() != c.last() {
                        let f = c[0];
                        c.push(f);
                    }
                }
            }
            if ui.button(tr("Reverse direction")).clicked() {
                st.root.reverse();
                st.tip.reverse();
            }
            if ui.button(tr("Segment synchronization")).on_hover_text(tr("Give both sides the same number of points, spread by length")).clicked() {
                let n = st.root.len().max(st.tip.len()).max(2);
                st.root = crate::profile::resample_by_length(&st.root, n);
                st.tip = crate::profile::resample_by_length(&st.tip, n);
                st.status = trd(&format!("Both sides now have {} points", n));
            }
            ui.checkbox(&mut st.grid, tr("Radial grid"));
            if ui.button(tr("Radial alignment")).clicked() {
                let (a, b) = crate::profile::radial_align(&st.root, &st.tip);
                st.root = a;
                st.tip = b;
                st.status = trd(&format!("Both sides now have {} points (counter clockwise)", st.root.len()));
            }
        });
        ui.horizontal(|ui| {
            ui.label(tr("Define point 0 (root point number)"));
            let max = st.root.len().saturating_sub(1);
            ui.add(egui::DragValue::new(&mut st.zero).range(0..=max));
            if ui.button(tr("Define point 0")).clicked() && st.zero < st.root.len() {
                let k = st.zero;
                let closed = st.root.len() > 2 && st.root.first() == st.root.last();
                if closed {
                    st.root.pop();
                }
                let kr = k.min(st.root.len().saturating_sub(1));
                st.root.rotate_left(kr);
                if closed {
                    let f = st.root[0];
                    st.root.push(f);
                }
                if st.tip.len() == st.root.len() || st.tip.len() + 1 == st.root.len() + 1 {
                    let tclosed = st.tip.len() > 2 && st.tip.first() == st.tip.last();
                    if tclosed {
                        st.tip.pop();
                    }
                    let kk = k.min(st.tip.len().saturating_sub(1));
                    st.tip.rotate_left(kk);
                    if tclosed {
                        let f = st.tip[0];
                        st.tip.push(f);
                    }
                }
                st.zero = 0;
            }
        });
        if !st.status.is_empty() {
            ui.label(RichText::new(&st.status).color(Color32::DARK_GREEN));
        }
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button(tr("Save to root/tip")).clicked() {
                let p = app.project.panel_mut();
                let rn = p.root.airfoil.name.clone();
                let tn = p.tip_section().airfoil.name.clone();
                // the edited points are the points of the profile objects, kept as they are
                let mut ra = crate::profile::complex_airfoil(st.root.clone(), &rn, false);
                ra.file = p.root.airfoil.file.clone();
                let mut ta = crate::profile::complex_airfoil(st.tip.clone(), &tn, false);
                ta.file = p.tip_section().airfoil.file.clone();
                p.root.airfoil = ra;
                p.diff_root_tip = true;
                p.tip.airfoil = ta;
                app.changed();
                st.status = tr("Saved to the current panel").into();
            }
            if ui.button(tr(" Exit alignment mode ")).clicked() {
                keep = false;
            }
        });
    });
    if open && keep {
        app.dlg.align = Some(st);
    }
}

fn about(app: &mut HotWingApp, ctx: &egui::Context) {
    if !app.dlg.about {
        return;
    }
    let mut open = true;
    let mut done = false;
    win(tr("About HotWing")).open(&mut open).show(ctx, |ui| {
        ui.heading(trd(&format!("HotWing - version {}", crate::update::VERSION)));
        ui.label(tr("Hot wire foam cutting: wing panels, shapes and blocks."));
        ui.label(tr("Wing designer for 4-axis hot-wire CNC foam cutters."));
        ui.label(tr("Cuts are sent to .cut scripts and 4-axis G-code, and can be watched on the virtual machine."));
        ui.label(trd(&format!("Settings folder: {}", crate::config::config_dir().to_string_lossy())));
        ui.label(trd(&format!("Open-source software. Licence: {}", crate::i18n::LICENCE)));
        ui.label(crate::i18n::AUTHOR);
        ui.hyperlink_to(crate::i18n::AUTHOR_SITE, crate::i18n::AUTHOR_URL);
        if ui.button(tr("   OK   ")).clicked() {
            done = true;
        }
    });
    if !open || done {
        app.dlg.about = false;
    }
}

pub(crate) const HELP: &[(&str, &str)] = &[
    ("Getting started", "1. HotWing / Table configuration: enter your machine (steps per revolution, screw thread, distance between the wire supports, travel, minimum time between steps).\n2. HotWing / Foam management: create your foam with its speeds, heats and the kerf measured at S and S/2 (use Cut / Test cut to measure it).\n3. Project / Current panel configuration: chord, span, sweep, margins, foam thickness. Project / Root profile loads a .dat, .cor or .dxf file.\n4. Cut / Panel cut: choose the foam and options; the messages tell the cutting time or what is wrong. Cut runs the virtual machine; Cut to File and Export G-code write the files for your controller."),
    ("Views", "Profiles shows the root and tip of the current panel in the foam block (upper surface red, lower green, mean line dashed). Wing shows the whole wing from the top and the front; click a panel to make it current. The tool bar toggles point numbers, superposed profiles, no sweep, legends, LE on top and full wing."),
    ("Wing panels", "A wing is made of panels. Panel management adds panels before or after the current one, deletes or splits them, and Elliptical wing builds a set of panels following an ellipse. The panel bar aligns panels on the upper side, lower side or middle, and Align makes the root of each panel equal to the tip of the previous one."),
    ("Leading and trailing edge", "Profile bar: no cut, horizontal cut or X cut at the leading edge (X leading edge sets its angles and lengths); trailing edge prolonged along the upper surface, the mean line, both surfaces, or horizontally. Spline smooths the profile with intermediate points."),
    ("Spars", "Project / Spars defines up to ten spars, soles, round spars and hinge lines, at a distance from the leading edge in % or mm, with root and tip width and thickness. Spars are cut together with the panel."),
    ("Wire kerf and heat", "The cut is done by radiance: the speed is constant at the root, and the tip moves at root speed x chord ratio. In computed heat mode the heat follows the line between (Smin, Hmin) and (Smax, Hmax) and the root kerf is the kerf at S. In fixed heat mode the heat is fixed and the kerf follows the line through the kerfs measured at S and S/2."),
    ("Complex shapes", "Untick Wing panel in the panel parameters to cut a fuselage or any outline: points are used as they are. The alignment mode (Align button) closes shapes, reverses the direction, gives both sides the same number of points (segment synchronization or radial alignment) and defines point 0."),
    ("Files", "Projects are saved as .hotwing files. Profiles can be exported to .dat. Export to text writes the project data; Print writes a printable page. .cut scripts can be run again with Cut / Script execution. Old table and foam files (.bd) can be imported in Tables management and Foam management."),
];

fn help(app: &mut HotWingApp, ctx: &egui::Context) {
    if !app.dlg.help {
        return;
    }
    let mut open = true;
    egui::Window::new(tr("HotWing help")).open(&mut open).default_size([520.0, 420.0]).resizable(true).show(ctx, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            let pages = crate::i18n::lang().help().unwrap_or(HELP);
            for (i, (t, body)) in pages.iter().enumerate() {
                egui::CollapsingHeader::new(*t).id_salt(i).default_open(i == 0).show(ui, |ui| {
                    ui.label(*body);
                });
            }
        });
    });
    if !open {
        app.dlg.help = false;
    }
}

// ------------------------------------------------------------------ modern windows

/// The dialogs in the Modern interface. Every window here writes the same settings, runs the
/// same checks and starts the same actions as its Classic version above; only the arrangement
/// (titled groups, aligned label/value columns, one button bar) and the colours differ.
mod modern {
    use super::*;
    use crate::theme;
    use egui::{Align, Align2, CornerRadius, Layout, Margin, Sense, Stroke, StrokeKind};

    // ---------------------------------------------------------------- building blocks

    /// Width of every number box in a form (wide enough for "50.00 mm/s").
    const FIELD_W: f32 = 88.0;
    /// Height of a form row and of its input box.
    const ROW_H: f32 = 28.0;
    /// Space between cards, and between the columns of cards (the 4 / 8 pt rhythm).
    const GAP: f32 = 12.0;

    /// Window chrome: centred under the tool bars, never taller than the screen (the content
    /// scrolls instead). The id is not the id of the Classic window with the same title:
    /// egui remembers the position and size of a window by its id, and a Modern window
    /// (anchored by its top centre, wider) must not move or resize its Classic twin when the
    /// interface is switched while the program runs.
    fn mwin<'a>(ctx: &egui::Context, title: &str) -> egui::Window<'a> {
        mwin_id(ctx, title, egui::Id::new(("modern", title)))
    }

    /// `mwin` with an id of its own. The title is a sheet header (semibold, a little larger
    /// than the body), the frame has the large radius and the shadow of the tokens, and the
    /// window is put on the list of windows that may carry the scrim (see `scrim`).
    fn mwin_id<'a>(ctx: &egui::Context, title: &str, id: egui::Id) -> egui::Window<'a> {
        let sr = ctx.screen_rect();
        reserve_scrim(ctx, id);
        egui::Window::new(RichText::new(trd(title)).font(theme::semibold(16.0)).color(theme::modern().text))
            .id(id)
            .frame(theme::sheet_frame(&ctx.style()))
            .collapsible(false)
            .resizable(false)
            .pivot(Align2::CENTER_TOP)
            .default_pos(egui::pos2(sr.center().x, sr.top() + 40.0))
    }

    thread_local! {
        /// Windows shown this frame, each with an empty shape at the bottom of its layer
        /// that `scrim` may fill.
        static SHEETS: std::cell::RefCell<Vec<(egui::LayerId, egui::layers::ShapeIdx)>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    /// Keeps an empty shape at the bottom of the layer of window `id`, before the window
    /// paints anything, so the scrim can later go under that window and over the rest.
    fn reserve_scrim(ctx: &egui::Context, id: egui::Id) {
        let layer = egui::LayerId::new(egui::Order::Middle, id);
        let idx = ctx.layer_painter(layer).add(egui::Shape::Noop);
        SHEETS.with(|s| s.borrow_mut().push((layer, idx)));
    }

    /// Dims the main window behind the open dialogs: one translucent rectangle over the whole
    /// screen, painted at the bottom of the layer of the topmost dialog only (so it never
    /// stacks, and the dialog itself stays clear). It is paint only: input, focus and the
    /// order of the windows are not touched.
    fn scrim(ctx: &egui::Context) {
        let sheets = SHEETS.with(|s| std::mem::take(&mut *s.borrow_mut()));
        let order: Vec<egui::LayerId> = ctx.memory(|m| m.layer_ids().collect());
        // a window shown for the first time is not in the order yet and egui paints it above
        // the others, so it counts as the topmost
        let rank = |l: &egui::LayerId| order.iter().position(|o| o == l).unwrap_or(usize::MAX);
        if let Some((layer, idx)) = sheets.iter().max_by_key(|(l, _)| rank(l)) {
            let shape = egui::Shape::rect_filled(ctx.screen_rect(), 0.0, theme::scrim());
            ctx.layer_painter(*layer).set(*idx, shape);
        }
    }

    /// The look shared by every modern window, set once at the top of its content: a clear
    /// accent focus ring on text and number boxes.
    fn sheet(ui: &mut egui::Ui) {
        let v = ui.visuals_mut();
        v.selection.stroke = Stroke::new(2.0_f32, theme::accent_ink());
    }

    /// A number box of a form: fixed width, row height, value right-aligned (also while it
    /// is typed in), drawn as an input (input background, input outline) rather than as a
    /// button.
    fn field(ui: &mut egui::Ui, widget: impl egui::Widget) -> egui::Response {
        let p = theme::modern();
        let layout = Layout::left_to_right(Align::Center).with_main_align(Align::Max).with_main_justify(true).with_cross_justify(true);
        ui.allocate_ui_with_layout(egui::vec2(FIELD_W, ROW_H), layout, |ui| {
            let w = &mut ui.visuals_mut().widgets;
            w.inactive.weak_bg_fill = p.input_bg;
            w.hovered.weak_bg_fill = p.input_bg;
            w.inactive.bg_stroke = Stroke::new(1.0_f32, p.border_strong);
            w.hovered.bg_stroke = Stroke::new(1.0_f32, theme::accent_ink().gamma_multiply(0.7));
            ui.add(widget)
        })
        .inner
    }

    /// The form part of a window: scrolls when the screen is too low for it, so the button
    /// bar under it always stays visible.
    fn body<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        let h = (ui.ctx().screen_rect().height() - 190.0).max(160.0);
        egui::ScrollArea::vertical().max_height(h).auto_shrink([true, true]).show(ui, add).inner
    }

    /// A titled group: a card one step above the window, with a hairline outline. `width`
    /// is the outer width.
    fn group<R>(ui: &mut egui::Ui, title: &str, width: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        let p = theme::modern();
        egui::Frame::NONE
            .fill(if theme::is_dark() { p.surface_alt } else { p.surface })
            .stroke(Stroke::new(1.0_f32, p.border))
            .corner_radius(CornerRadius::same(p.radius + 2))
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.set_width(width - 34.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    if !title.is_empty() {
                        theme::section_label(ui, &trd(title).to_uppercase());
                        ui.add_space(4.0);
                    }
                    let outer = FORM_W.with(|c| c.replace(width - 34.0));
                    let r = add(ui);
                    FORM_W.with(|c| c.set(outer));
                    r
                })
                .inner
            })
            .inner
    }

    thread_local! {
        /// Inner width of the group being drawn (0 outside a group): form rows use it to put
        /// every input box at the right edge of its group.
        static FORM_W: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
    }

    /// A column of groups with a fixed width.
    fn column<R>(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        ui.vertical(|ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = GAP;
            add(ui)
        })
        .inner
    }

    /// Two-column form: labels left, inputs aligned in the second column.
    fn form(id: impl std::hash::Hash) -> egui::Grid {
        egui::Grid::new(id).num_columns(2).spacing([16.0, 4.0]).min_row_height(ROW_H)
    }

    /// The label cell of a form row: it fills the row up to the input box, so the inputs of
    /// every form in a card end at its right edge.
    fn label_cell(ui: &mut egui::Ui, text: &str) {
        let w = FORM_W.with(|c| c.get()) - FIELD_W - 16.0;
        if w < 60.0 {
            ui.label(trd(text));
            return;
        }
        ui.allocate_ui_with_layout(egui::vec2(w, ROW_H), Layout::left_to_right(Align::Center), |ui| {
            ui.set_min_width(w);
            ui.add(egui::Label::new(trd(text)).wrap());
        });
    }

    fn mrow(ui: &mut egui::Ui, label: &str, v: &mut f64, speed: f64, dec: usize) -> bool {
        label_cell(ui, label);
        let r = field(ui, egui::DragValue::new(v).speed(speed).max_decimals(dec).min_decimals(dec.min(1)));
        ui.end_row();
        r.changed()
    }

    fn mrow_u(ui: &mut egui::Ui, label: &str, v: &mut u32, lo: u32, hi: u32) -> bool {
        label_cell(ui, label);
        let r = field(ui, egui::DragValue::new(v).range(lo..=hi));
        ui.end_row();
        r.changed()
    }

    /// A read-only value in a form: interface font, muted, right-aligned in the column of the
    /// number boxes (its right edge where their text ends).
    fn value(ui: &mut egui::Ui, text: impl Into<String>) {
        let p = theme::modern();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(FIELD_W, ROW_H), Sense::hover());
        if ui.is_rect_visible(rect) {
            let pad = ui.spacing().button_padding.x;
            let pos = rect.right_center() - egui::vec2(pad, 0.0);
            ui.painter().text(pos, Align2::RIGHT_CENTER, text.into().trim(), egui::FontId::proportional(theme::BODY_SIZE), p.text_muted);
        }
    }

    /// Heading of a column of number boxes: small, semibold, muted, right-aligned over them.
    fn col_head(ui: &mut egui::Ui, text: &str) {
        col_head_w(ui, text, FIELD_W);
    }

    /// `col_head` over boxes of width `w`.
    fn col_head_w(ui: &mut egui::Ui, text: &str, w: f32) {
        ui.allocate_ui_with_layout(egui::vec2(w, ROW_H), Layout::right_to_left(Align::Center), |ui| {
            ui.set_min_width(w);
            // inset like the text of the number boxes under it
            ui.add_space(ui.spacing().button_padding.x);
            ui.label(RichText::new(trd(text)).font(theme::semibold(theme::SMALL_SIZE + 1.0)).color(theme::modern().text_muted))
        });
    }

    /// A one-line text box of a form: as high as a form row, text centred vertically.
    fn tin(t: egui::TextEdit<'_>) -> egui::TextEdit<'_> {
        t.margin(Margin::symmetric(8, 6)).vertical_align(Align::Center)
    }

    /// A cell as wide as a number box with its content at the right edge.
    fn right_cell<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        ui.allocate_ui_with_layout(egui::vec2(FIELD_W, ROW_H), Layout::right_to_left(Align::Center), |ui| {
            ui.set_min_width(FIELD_W);
            add(ui)
        })
        .inner
    }

    /// A read-only number box (the grey boxes of the ellipse dialog): a flat well without an
    /// input outline, value right-aligned like the number boxes.
    fn ro_box(ui: &mut egui::Ui, v: f64, w: f32) {
        let p = theme::modern();
        let (rect, _) = ui.allocate_exact_size(egui::vec2(w, ROW_H - 2.0), Sense::hover());
        if ui.is_rect_visible(rect) {
            ui.painter().rect(rect, p.radius as f32, if theme::is_dark() { p.surface } else { p.surface_alt }, Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
            let pad = if w < 50.0 { 6.0 } else { ui.spacing().button_padding.x };
            let galley = ui.painter().layout_no_wrap(g15(v), egui::FontId::proportional(theme::BODY_SIZE - 0.5), p.text_muted);
            // right-aligned like the number boxes; a value too long for the box keeps its
            // leading digits (left-aligned, cut at the right edge)
            let x = if galley.size().x + 2.0 * pad <= rect.width() { rect.right() - pad - galley.size().x } else { rect.left() + pad };
            ui.painter_at(rect.shrink(1.0)).galley(egui::pos2(x, rect.center().y - galley.size().y / 2.0), galley, p.text_muted);
        }
    }

    /// A switch with its label (the label toggles too). The response is marked changed when
    /// the value changes.
    fn switch(ui: &mut egui::Ui, on: &mut bool, label: &str) -> egui::Response {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let mut r = theme::toggle(ui, on);
            let l = ui.add(egui::Label::new(trd(label)).sense(Sense::click()).selectable(false));
            if l.clicked() {
                *on = !*on;
                r.mark_changed();
            }
            r
        })
        .inner
    }

    fn primary(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
        ui.add_enabled(enabled, theme::primary_button(text.trim()).min_size(egui::vec2(88.0, 32.0)))
    }

    fn secondary(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
        ui.add_enabled(enabled, egui::Button::new(text.trim()).min_size(egui::vec2(88.0, 32.0)))
    }

    /// The bottom bar of a window: a hairline, then `add(ui, false)` for the tools on the left
    /// and `add(ui, true)` for the buttons laid out from the right edge (add Cancel / Close
    /// first, then the primary action).
    fn bar(ui: &mut egui::Ui, mut add: impl FnMut(&mut egui::Ui, bool)) {
        let p = theme::modern();
        let w = ui.min_rect().width().max(300.0);
        ui.add_space(GAP);
        // the hairline runs edge to edge of the window, like the line under the title
        let (line, _) = ui.allocate_exact_size(egui::vec2(w, 1.0), Sense::hover());
        let m = ui.spacing().window_margin.left as f32;
        ui.ctx().layer_painter(ui.layer_id()).hline((line.left() - m)..=(line.right() + m), line.center().y, Stroke::new(1.0_f32, p.border));
        ui.add_space(GAP);
        ui.allocate_ui_with_layout(egui::vec2(w, 32.0), Layout::left_to_right(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            add(ui, false);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| add(ui, true));
        });
    }

    /// OK / Cancel bar (primary OK). Returns (ok, cancel).
    fn ok_cancel(ui: &mut egui::Ui) -> (bool, bool) {
        let (mut ok, mut cancel) = (false, false);
        bar(ui, |ui, right| if right {
            cancel = secondary(ui, true, tr(" Cancel ")).clicked();
            ok = primary(ui, true, tr("   OK   ")).clicked();
        });
        (ok, cancel)
    }

    /// The result box: errors in the danger colour, information lines with a green mark, on
    /// a tinted panel. Nothing is drawn when there is nothing to say and `always` is false.
    fn status_panel(ui: &mut egui::Ui, errors: &[String], info: &[String], width: f32, always: bool) {
        if errors.is_empty() && info.is_empty() && !always {
            return;
        }
        let p = theme::modern();
        let tone = if !errors.is_empty() {
            p.danger
        } else if !info.is_empty() {
            p.success
        } else {
            p.border_strong
        };
        // the tint is the tone blended into the window surface, so it is a dark green on the
        // dark variant and a pale green on the light one
        let dark = theme::is_dark();
        let (fill_t, line_t) = if dark { (0.10, 0.38) } else { (0.06, 0.32) };
        egui::Frame::NONE
            .fill(if errors.is_empty() && info.is_empty() { p.surface_alt } else { theme::tint(p.surface, tone, fill_t) })
            .stroke(Stroke::new(1.0_f32, if errors.is_empty() && info.is_empty() { p.border } else { theme::tint(p.surface, tone, line_t) }))
            .corner_radius(CornerRadius::same(p.radius + 2))
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.set_width(width - 34.0);
                ui.spacing_mut().item_spacing.y = 4.0;
                let line = |ui: &mut egui::Ui, text: &str, dot: Color32, color: Color32| {
                    ui.horizontal_top(|ui| {
                        let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 16.0), Sense::hover());
                        ui.painter().circle_filled(egui::pos2(r.center().x, r.top() + 9.0), 3.0, dot);
                        ui.add(egui::Label::new(RichText::new(trd(text)).color(color)).wrap());
                    });
                };
                for e in errors {
                    line(ui, e, p.danger, p.danger);
                }
                for i in info {
                    line(ui, i, p.success, p.text);
                }
            });
    }

    /// A drawing area: canvas colour, soft outline, rounded corners.
    fn canvas(ui: &mut egui::Ui, size: egui::Vec2) -> (egui::Response, egui::Painter) {
        let p = theme::modern();
        let (resp, painter) = ui.allocate_painter(size, Sense::hover());
        painter.rect(resp.rect, p.radius as f32, p.canvas, Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
        (resp, painter)
    }

    /// Foam and speed rows of a form (same rules as `foam_and_speed`).
    fn foam_speed_rows(ui: &mut egui::Ui, id: &str, foams: &[Foam], foam: &mut String, speed: &mut f64) {
        ui.label(tr("Foam type"));
        if foam_combo(ui, id, foams, foam) {
            if let Some(f) = foams.iter().find(|f| &f.name == foam) {
                *speed = foam_speed(f);
            }
        }
        ui.end_row();
        ui.label(tr("Cut speed"));
        field(ui, egui::DragValue::new(speed).speed(0.05).range(0.05..=50.0).suffix(tr(" mm/s")));
        ui.end_row();
    }

    // ---------------------------------------------------------------- all windows

    pub(super) fn show_all(app: &mut HotWingApp, ctx: &egui::Context) {
        message(app, ctx);
        panel_params(app, ctx);
        spars(app, ctx);
        xle(app, ctx);
        comments(app, ctx);
        split(app, ctx);
        ellipse(app, ctx);
        table_mgt(app, ctx);
        table_cfg(app, ctx);
        foam_mgt(app, ctx);
        timer(app, ctx);
        zero_axis(app, ctx);
        files(app, ctx);
        panel_cut(app, ctx);
        foam_cut(app, ctx);
        shaping(app, ctx);
        spar_cut(app, ctx);
        cleaning(app, ctx);
        test_cut(app, ctx);
        preview(app, ctx);
        align(app, ctx);
        about(app, ctx);
        if app.dlg.help {
            // the help window is the classic one; its id is the one egui gives a window
            // from its title
            reserve_scrim(ctx, egui::Id::new(tr("HotWing help")));
        }
        super::help(app, ctx);
        super::features(app, ctx);
        scrim(ctx);
    }

    pub(super) fn feature_window<'a>(ctx: &egui::Context, title: &str) -> egui::Window<'a> {
        mwin(ctx, title)
    }

    pub(super) fn feature_sheet(ui: &mut egui::Ui) {
        sheet(ui);
    }

    pub(super) fn feature_ok_cancel(ui: &mut egui::Ui) -> (bool, bool) {
        ok_cancel(ui)
    }

    pub(super) fn feature_ok_cancel_if(ui: &mut egui::Ui, ok_enabled: bool) -> (bool, bool) {
        let (mut ok, mut cancel) = (false, false);
        bar(ui, |ui, right| if right {
            cancel = secondary(ui, true, tr(" Cancel ")).clicked();
            ok = primary(ui, ok_enabled, tr("   OK   ")).clicked();
        });
        (ok, cancel)
    }

    pub(super) fn feature_close(ui: &mut egui::Ui) -> bool {
        let mut close = false;
        bar(ui, |ui, right| if right {
            close = primary(ui, true, tr(" Close ")).clicked();
        });
        close
    }

    fn message(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some((t, m)) = app.dlg.message.clone() else { return };
        let mut close = false;
        mwin_id(ctx, &t, egui::Id::new("msgbox")).anchor(Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
            sheet(ui);
            ui.set_min_width(300.0);
            ui.set_max_width(440.0);
            ui.add_space(2.0);
            ui.label(m);
            ui.add_space(4.0);
            bar(ui, |ui, right| if right {
                close = primary(ui, true, tr("   OK   ")).clicked();
            });
        });
        if close {
            app.dlg.message = None;
        }
    }

    fn section_card(ui: &mut egui::Ui, s: &mut crate::model::Section, label: &str, dir: &str, wing: bool, width: f32) -> bool {
        let mut ch = false;
        group(ui, label, width, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::muted(tr("Airfoil file")));
                ui.add(egui::Label::new(RichText::new(format!("{} ({})", s.airfoil.name, s.airfoil.file)).color(theme::modern().text)).truncate());
            });
            if secondary(ui, true, tr("Browse...")).clicked() {
                if let Some(r) = pick_profile(dir, wing) {
                    match r {
                        Ok((a, chord)) => {
                            s.set_airfoil(a);
                            if let Some(c) = chord {
                                s.chord = c;
                            }
                            ch = true;
                        }
                        Err(e) => {
                            ui.label(RichText::new(trd(&e)).color(theme::modern().danger));
                        }
                    }
                }
            }
            ui.add_space(4.0);
            form(format!("msec{label}")).show(ui, |ui| {
                ch |= mrow(ui, tr("Chord (mm)"), &mut s.chord, 0.5, 2);
                ch |= mrow(ui, tr("Leading-Edge Margin (mm)"), &mut s.le_margin, 0.5, 2);
                ch |= mrow(ui, tr("Trailing-Edge Margin (mm)"), &mut s.te_margin, 0.5, 2);
                ch |= mrow(ui, tr("Washout (deg)"), &mut s.washout, 0.05, 2);
                ch |= mrow(ui, tr("Basic Height (mm)"), &mut s.basic_height, 0.5, 2);
                ch |= mrow(ui, tr("Camber (%)"), &mut s.camber, 0.01, 3);
                ch |= mrow(ui, tr("Thickness (%)"), &mut s.thickness, 0.01, 3);
                ch |= mrow(ui, tr("Skin (mm)"), &mut s.skin, 0.05, 2);
            });
        });
        ch
    }

    fn panel_params(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some(mut p) = app.dlg.panel.take() else { return };
        let mut open = true;
        let mut keep = true;
        let dir = app.settings.profile_dir.clone();
        mwin(ctx, tr("Panel Parameters")).open(&mut open).show(ctx, |ui| {
            sheet(ui);
            const W: f32 = 330.0;
            body(ui, |ui| ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                column(ui, W - 20.0, |ui| {
                    group(ui, tr("Global"), W - 20.0, |ui| {
                        form("mpglob").show(ui, |ui| {
                            mrow(ui, tr("Foam Thickness (mm)"), &mut p.foam_thickness, 0.5, 2);
                            mrow(ui, tr("Panel span (mm)"), &mut p.span, 1.0, 2);
                            mrow(ui, tr("Sweep Back (mm)"), &mut p.sweep, 0.5, 2);
                            let l = if p.dihedral_in_degree { tr("Dihedral (deg)") } else { tr("Dihedral (mm)") };
                            mrow(ui, l, &mut p.dihedral, 0.1, 2);
                        });
                        ui.add_space(6.0);
                        switch(ui, &mut p.wing_panel, tr("Wing panel"));
                        switch(ui, &mut p.diff_root_tip, tr("Different Root/Tip"));
                        switch(ui, &mut p.skin, tr("Skin"));
                        switch(ui, &mut p.x_centered, tr("X centered"));
                        // "Delta" (id 1038): kept only while the window is open, as in Classic
                        let id = egui::Id::new("panel_delta_check");
                        let mut delta = ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
                        if switch(ui, &mut delta, tr("Delta")).changed() {
                            ui.data_mut(|d| d.insert_temp(id, delta));
                        }
                        switch(ui, &mut p.dihedral_in_degree, tr("Dihedral in degree"));
                    });
                    let ratio = p.tip_section().chord / p.root.chord.max(1e-9);
                    ui.label(theme::muted(trd(&format!("Root/tip ratio {:.3}   panel area {:.2} dm2", ratio, p.area_dm2()))));
                });
                let wing = p.wing_panel;
                section_card(ui, &mut p.root, tr("Root"), &dir, wing, W);
                if p.diff_root_tip {
                    section_card(ui, &mut p.tip, tr("Tip"), &dir, wing, W);
                } else {
                    group(ui, tr("Tip"), W, |ui| {
                        ui.label(theme::muted(tr("Same as root.\nTick \"Different Root/Tip\"\nto edit the tip.")));
                    });
                }
            }));
            let (ok, cancel) = ok_cancel(ui);
            if ok {
                p.sync();
                *app.project.panel_mut() = p.clone();
                app.changed();
                keep = false;
            }
            if cancel {
                keep = false;
            }
        });
        if open && keep {
            app.dlg.panel = Some(p);
        }
    }

    fn spars(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some((mut list, mut sel)) = app.dlg.spars.take() else { return };
        let chords = {
            let p = app.project.panel();
            (p.root.chord, p.tip_section().chord)
        };
        let mut open = true;
        let mut keep = true;
        mwin(ctx, tr("Spar configuration")).open(&mut open).show(ctx, |ui| {
            sheet(ui);
            let pal = theme::modern();
            body(ui, |ui| ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                group(ui, "", 190.0, |ui| {
                    for (i, s) in list.iter().enumerate() {
                        let dot = RichText::new(if s.active { "●" } else { "○" }).color(if s.active { pal.success } else { pal.text_muted });
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(dot);
                            ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                                if ui.selectable_label(sel == i, &s.label).clicked() {
                                    sel = i;
                                }
                            });
                        });
                    }
                });
                let s = &mut list[sel];
                group(ui, "", 560.0, |ui| {
                    switch(ui, &mut s.active, tr("Active Spar"));
                    let a = s.active;
                    let sole = matches!(s.kind, SparKind::LowerSole | SparKind::UpperSole);
                    let tri = |ui: &mut egui::Ui, on: bool, mode: u8, label: &str| -> u8 {
                        let mut b = mode == 1;
                        let r = ui.add_enabled(on, egui::Checkbox::new(&mut b, label).indeterminate(mode == 2));
                        if r.clicked() { (mode + 1) % 3 } else { mode }
                    };
                    let num = |ui: &mut egui::Ui, on: bool, label: &str, v: &mut f64, range: Option<(f64, f64)>| {
                        ui.add_enabled(on, egui::Label::new(trd(label)));
                        let mut d = egui::DragValue::new(v).speed(0.1).max_decimals(2).min_decimals(1);
                        if let Some((lo, hi)) = range {
                            d = d.range(lo..=hi).clamp_existing_to_range(false);
                        }
                        ui.add_enabled_ui(on, |ui| field(ui, d));
                        ui.end_row();
                    };
                    ui.add_space(4.0);
                    form("mspl").show(ui, |ui| {
                        ui.add_enabled(a, egui::Label::new(tr("Label")));
                        ui.add_enabled(a, tin(egui::TextEdit::singleline(&mut s.label).desired_width(200.0)));
                        ui.end_row();
                    });
                    ui.add_space(6.0);
                    ui.add_enabled_ui(a, |ui| {
                        egui::Grid::new("mspk").num_columns(4).spacing([14.0, 6.0]).show(ui, |ui| {
                            for (i, k) in SparKind::ALL.iter().enumerate() {
                                if ui.radio_value(&mut s.kind, *k, tr(k.label())).clicked() && matches!(k, SparKind::LowerSole | SparKind::UpperSole) {
                                    s.set_thickness_mode(0);
                                    s.set_width_mode(1);
                                }
                                if i % 4 == 3 {
                                    ui.end_row();
                                }
                            }
                        });
                    });
                    ui.add_space(6.0);
                    let mut pct = s.in_percent;
                    if ui.add_enabled_ui(a, |ui| switch(ui, &mut pct, tr("Distance LE-middle spar in %"))).inner.changed() {
                        s.set_in_percent(pct, chords.0, chords.1);
                    }
                    ui.add_space(4.0);
                    egui::Grid::new("mspg").num_columns(2).spacing([16.0, 6.0]).show(ui, |ui| {
                        let l = if s.in_percent { tr("Distance p LE-middle spar (%)") } else { tr("Distance p LE-middle spar (mm)") };
                        let range = if s.in_percent { (1.0, 99.0) } else { (0.0, chords.0) };
                        num(ui, a && s.kind != SparKind::Rudder, l, &mut s.position, Some(range));
                        ui.label("");
                        let m = tri(ui, a && !sole, s.width_mode(), tr("Proportional width"));
                        s.set_width_mode(m);
                        ui.end_row();
                        num(ui, a, tr("Root width (mm)"), &mut s.root_width, None);
                        num(ui, a && s.width_mode() == 2, tr("Tip width (mm)"), &mut s.tip_width, None);
                        ui.label("");
                        let m = tri(ui, a && !sole, s.thickness_mode(), tr("Proportional thickness"));
                        s.set_thickness_mode(m);
                        ui.end_row();
                        num(ui, a, tr("Root thickness (mm)"), &mut s.root_thickness, None);
                        num(ui, a && !sole && s.thickness_mode() == 2, tr("Tip thickness (mm)"), &mut s.tip_thickness, None);
                    });
                    s.sync_tip(chords.0, chords.1);
                    if s.kind == SparKind::LowerRound || s.kind == SparKind::UpperRound {
                        ui.label(theme::muted(tr("Round spar: width = diameter")));
                    }
                });
            }));
            let (ok, cancel) = ok_cancel(ui);
            if ok {
                app.project.panel_mut().spars = list.clone();
                app.changed();
                keep = false;
            }
            if cancel {
                keep = false;
            }
        });
        if open && keep {
            app.dlg.spars = Some((list, sel));
        }
    }

    fn xle(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some((mut r, mut t)) = app.dlg.xle.take() else { return };
        let mut open = true;
        let mut keep = true;
        let diff = app.project.panel().diff_root_tip;
        mwin(ctx, tr("X leading-edge configuration")).open(&mut open).show(ctx, |ui| {
            sheet(ui);
            const W: f32 = 300.0;
            body(ui, |ui| ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for (name, x) in [(tr("Root"), &mut r), (tr("Tip"), &mut t)] {
                    if name == "Tip" && !diff {
                        continue;
                    }
                    group(ui, name, W, |ui| {
                        form(format!("mxle{name}")).show(ui, |ui| {
                            mrow(ui, tr("Alpha angle (degree)"), &mut x.alpha, 0.5, 1);
                            mrow(ui, tr("Beta angle (degree)"), &mut x.beta, 0.5, 1);
                            mrow(ui, tr("Length l (mm)"), &mut x.length, 0.5, 2);
                            mrow(ui, tr("Upper height h1 (mm)"), &mut x.h1, 0.5, 2);
                            mrow(ui, tr("Lower height h2 (mm)"), &mut x.h2, 0.5, 2);
                        });
                    });
                }
            }));
            let w = ui.min_rect().width();
            ui.add_space(4.0);
            ui.allocate_ui(egui::vec2(w, 0.0), |ui| {
                ui.add(egui::Label::new(theme::muted(tr("Alpha: angle between vertical and the lower branch. Beta: angle between vertical and the upper branch. l: clearing distance in front of the LE."))).wrap());
            });
            let (ok, cancel) = ok_cancel(ui);
            if ok {
                let p = app.project.panel_mut();
                p.root.xle = r.clone();
                if p.diff_root_tip {
                    p.tip.xle = t.clone();
                } else {
                    p.tip.xle = r.clone();
                }
                app.changed();
                keep = false;
            }
            if cancel {
                keep = false;
            }
        });
        if open && keep {
            app.dlg.xle = Some((r, t));
        }
    }

    fn comments(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some(mut c) = app.dlg.comments.take() else { return };
        let mut open = true;
        let mut keep = true;
        mwin(ctx, tr("Comments")).open(&mut open).resizable(true).show(ctx, |ui| {
            sheet(ui);
            ui.add(egui::TextEdit::multiline(&mut c).desired_rows(12).desired_width(460.0).margin(Margin::same(8)));
            bar(ui, |ui, right| if right {
                if primary(ui, true, tr("  Done  ")).clicked() {
                    if app.project.comments != c {
                        app.project.comments = c.clone();
                        app.dirty = true;
                    }
                    keep = false;
                }
            });
        });
        if open && keep {
            app.dlg.comments = Some(c);
        }
    }

    fn split(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some(mut v) = app.dlg.split.take() else { return };
        let mut open = true;
        let mut keep = true;
        mwin(ctx, tr("Panel split")).open(&mut open).show(ctx, |ui| {
            sheet(ui);
            let span = app.project.panel().span;
            group(ui, tr("Position of the split"), 320.0, |ui| {
                form("msplit").show(ui, |ui| {
                    ui.label(tr("Position in %"));
                    field(ui, egui::DragValue::new(&mut v).range(1.0..=99.0).speed(0.5));
                    ui.end_row();
                });
                ui.label(theme::muted(trd(&format!("= {:.1} mm from the root", span * v / 100.0))));
            });
            bar(ui, |ui, right| if right {
                if secondary(ui, true, tr(" Cancel ")).clicked() {
                    keep = false;
                }
                if primary(ui, true, tr(" Split ")).clicked() {
                    app.project.split_current(v);
                    app.changed();
                    keep = false;
                }
            });
        });
        if open && keep {
            app.dlg.split = Some(v);
        }
    }

    fn ellipse(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some(mut st) = app.dlg.ellipse.take() else { return };
        let mut open = true;
        let mut keep = true;
        mwin(ctx, tr("Ellipsoidal wing design")).open(&mut open).show(ctx, |ui| {
            sheet(ui);
            let pal = theme::modern();
            let mut ch = false;
            body(ui, |ui| ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                column(ui, 300.0, |ui| {
                    group(ui, tr("Ellipse model definition"), 300.0, |ui| {
                        form("mell").show(ui, |ui| {
                            ch |= mrow(ui, tr("Half-span (mm)"), &mut st.e.half_span, 1.0, 1);
                            ch |= mrow(ui, tr("Root chord (mm)"), &mut st.e.root_chord, 1.0, 1);
                            ch |= mrow(ui, tr("Tip chord (mm)"), &mut st.e.tip_chord, 1.0, 1);
                            ch |= mrow(ui, tr("Symmetry (0 - 100 %)"), &mut st.e.symmetry, 1.0, 1);
                            ui.label(tr("Length/Av. cord (mm)"));
                            ro_box(ui, st.e.length_ratio(), FIELD_W);
                            ui.end_row();
                            ui.label(tr("Half wing surface (dm2)"));
                            ro_box(ui, st.e.ellipse_area_dm2(), FIELD_W);
                            ui.end_row();
                        });
                        ui.add_space(6.0);
                        ch |= switch(ui, &mut st.left_ellipse, tr("Display left 1/2 ellipse")).changed();
                        ch |= switch(ui, &mut st.left_panels, tr("Display left panels")).changed();
                        ch |= switch(ui, &mut st.right_ellipse, tr("Display right 1/2 ellipse")).changed();
                        ch |= switch(ui, &mut st.right_panels, tr("Display right panels")).changed();
                    });
                });
                if ch {
                    st.recompute();
                }
                let (e, c) = (st.e, &st.calc);
                column(ui, 560.0, |ui| {
                    let (resp, painter) = canvas(ui, egui::vec2(560.0, 200.0));
                    let r = resp.rect;
                    let (b, a1, a2) = (e.half_span, e.symmetry * e.root_chord / 100.0, (100.0 - e.symmetry) * e.root_chord / 100.0);
                    let s = ((r.width() - 20.0) as f64 / (2.0 * b).max(1.0)).min((r.height() - 50.0) as f64 / e.root_chord.max(1.0)) as f32;
                    let y0 = r.top() + 25.0 + (a1 as f32) * s + ((r.height() - 50.0) - e.root_chord as f32 * s) / 2.0;
                    let m = |z: f64, y: f64| egui::pos2(r.center().x + z as f32 * s, y0 - y as f32 * s);
                    painter.add(egui::Shape::dashed_line(&[m(-b, 0.0), m(b, 0.0)], Stroke::new(1.0_f32, pal.canvas_grid), 4.0, 3.0));
                    let curve = Stroke::new(1.6_f32, theme::accent_ink());
                    let panel = Stroke::new(1.2_f32, pal.canvas_ink);
                    for (side, on) in [(-1.0, st.left_ellipse), (1.0, st.right_ellipse)] {
                        if !on {
                            continue;
                        }
                        for a in [a1, -a2] {
                            let pts: Vec<egui::Pos2> = (0..=40)
                                .map(|i| {
                                    let t = std::f64::consts::FRAC_PI_2 * i as f64 / 40.0;
                                    m(side * b * t.cos(), a * t.sin())
                                })
                                .collect();
                            painter.add(egui::Shape::line(pts, curve));
                        }
                    }
                    for (side, on) in [(-1.0, st.left_panels), (1.0, st.right_panels)] {
                        if !on {
                            continue;
                        }
                        let mut le = vec![m(side * b, e.symmetry * e.tip_chord / 100.0)];
                        let mut te = vec![m(side * b, -((100.0 - e.symmetry) * e.tip_chord / 100.0))];
                        let mut z = b;
                        for k in 1..=c.n {
                            painter.line_segment([m(side * z, e.rear_at(c, k, z)), m(side * z, e.front_at(c, k, z))], panel);
                            let name_x = z - c.l[k] / 2.0;
                            z -= c.l[k];
                            le.push(m(side * z, e.front_at(c, k, z)));
                            te.push(m(side * z, e.rear_at(c, k, z)));
                            let ty = if e.symmetry <= 50.0 { -a2 / 2.0 } else { a1 / 2.0 };
                            painter.text(m(side * name_x, ty), Align2::CENTER_CENTER, format!("T{}", c.n - k + 1), egui::FontId::proportional(10.5), pal.text_muted);
                        }
                        painter.line_segment([m(0.0, -a2), m(0.0, a1)], panel);
                        painter.add(egui::Shape::line(le, panel));
                        painter.add(egui::Shape::line(te, panel));
                    }
                    group(ui, tr("Panels calculation"), 560.0, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(tr("Number of panels"));
                            ro_box(ui, c.n as f64, 40.0);
                            ui.add_space(12.0);
                            switch(ui, &mut st.joined, tr("Joined central panels"));
                        });
                        ui.horizontal(|ui| {
                            ui.label(tr("Central sweep back (mm)"));
                            ro_box(ui, 0.0, 62.0);
                            ui.add_space(12.0);
                            ui.label(tr("Half wing surface (dm2)"));
                            ro_box(ui, c.panels_area_dm2(), 62.0);
                        });
                        ui.add_space(4.0);
                        egui::ScrollArea::horizontal().show(ui, |ui| {
                            egui::Grid::new("mellp").striped(true).spacing([6.0, 4.0]).show(ui, |ui| {
                                ui.label(RichText::new(tr("Root")).font(theme::semibold(theme::SMALL_SIZE + 1.0)).color(pal.text_muted));
                                for t in 1..=Ellipse::MAX_PANELS {
                                    col_head_w(ui, &format!("T{t}"), 62.0);
                                }
                                col_head_w(ui, tr("Half-wing"), 62.0);
                                ui.end_row();
                                let tot = c.totals();
                                for (ri, name) in [tr("Root cord (mm)"), tr("Tip cord (mm)"), tr("Length (mm)"), tr("Sweep back (mm)")].into_iter().enumerate() {
                                    ui.label(name);
                                    for t in 1..=Ellipse::MAX_PANELS {
                                        ro_box(ui, c.column(t)[ri], 62.0);
                                    }
                                    match ri {
                                        2 => ro_box(ui, tot.0, 62.0),
                                        3 => ro_box(ui, tot.1, 62.0),
                                        _ => {
                                            ui.label("");
                                        }
                                    }
                                    ui.end_row();
                                }
                            });
                        });
                    });
                });
            }));
            let (ok, cancel) = ok_cancel(ui);
            if ok {
                app.project.apply_ellipse(&st.calc);
                app.changed();
                keep = false;
            }
            if cancel {
                keep = false;
            }
        });
        if open && keep {
            app.dlg.ellipse = Some(st);
        }
    }

    /// A list of names in a card; returns the clicked index.
    fn pick_list<'a>(ui: &mut egui::Ui, id: &str, names: impl Iterator<Item = &'a str>, sel: usize) -> Option<usize> {
        let mut out = None;
        egui::ScrollArea::vertical().id_salt(id).max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
            ui.with_layout(Layout::top_down_justified(Align::LEFT), |ui| {
                for (i, n) in names.enumerate() {
                    if ui.selectable_label(sel == i, n).clicked() {
                        out = Some(i);
                    }
                }
            });
        });
        out
    }

    fn table_mgt(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some(mut st) = app.dlg.table_mgt.take() else { return };
        let mut open = true;
        let mut keep = true;
        mwin(ctx, tr("Current table")).open(&mut open).show(ctx, |ui| {
            sheet(ui);
            theme::chip(ui, trd(&format!("Current table: {}", st.tables[st.current].name)));
            ui.add_space(6.0);
            body(ui, |ui| ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                group(ui, "", 240.0, |ui| {
                    if let Some(i) = pick_list(ui, "mtl", st.tables.iter().map(|t| t.name.as_str()), st.sel) {
                        st.sel = i;
                        st.name = st.tables[i].name.clone();
                    }
                });
                group(ui, "", 300.0, |ui| {
                    let full = |ui: &mut egui::Ui, enabled: bool, text: &str| ui.add_enabled(enabled, egui::Button::new(text).min_size(egui::vec2(ui.available_width(), 28.0)));
                    if full(ui, true, tr("Validate selection")).clicked() {
                        st.current = st.sel;
                    }
                    if full(ui, true, tr("Duplicate")).clicked() {
                        let mut t = st.tables[st.sel].clone();
                        t.name = format!("{} copy", t.name);
                        st.tables.push(t);
                        st.sel = st.tables.len() - 1;
                        st.name = st.tables[st.sel].name.clone();
                    }
                    if full(ui, st.tables.len() > 1, tr("Delete table")).clicked() {
                        st.tables.remove(st.sel);
                        st.sel = st.sel.min(st.tables.len() - 1);
                        st.current = st.current.min(st.tables.len() - 1);
                        st.name = st.tables[st.sel].name.clone();
                    }
                    ui.add_space(6.0);
                    theme::section_label(ui, &tr("Table's name").to_uppercase());
                    ui.add(tin(egui::TextEdit::singleline(&mut st.name).desired_width(f32::INFINITY)));
                    if full(ui, true, tr("Edit table name")).clicked() && !st.name.trim().is_empty() {
                        st.tables[st.sel].name = st.name.trim().to_string();
                    }
                    ui.add_space(6.0);
                    if full(ui, true, tr("Import old GMFC table (.bd)...")).on_hover_text(tr("Reads a <name>_table.bd file from the old program (and its <name>_foam.bd beside it)")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter(tr("GMFC table (*.bd)"), &["bd"]).pick_file() {
                            let text = String::from_utf8_lossy(&std::fs::read(&p).unwrap_or_default()).to_string();
                            let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                            let files: Vec<(String, String)> = if stem.eq_ignore_ascii_case("TableNames") {
                                crate::config::import_table_names(&text)
                                    .into_iter()
                                    .filter_map(|n| std::fs::read(p.with_file_name(format!("{n}_table.bd"))).ok().map(|b| (n, String::from_utf8_lossy(&b).to_string())))
                                    .collect()
                            } else {
                                vec![(stem.trim_end_matches("_table").to_string(), text)]
                            };
                            for (name, text) in files {
                                let mut t = crate::config::import_table_bd(&text, &name);
                                let foam_file = p.with_file_name(format!("{}_foam.bd", name));
                                if let Ok(b) = std::fs::read(&foam_file) {
                                    let f = crate::config::import_foam_bd(&String::from_utf8_lossy(&b));
                                    if !f.is_empty() {
                                        t.foams = f;
                                    }
                                }
                                st.tables.push(t);
                            }
                            st.sel = st.tables.len() - 1;
                            st.name = st.tables[st.sel].name.clone();
                        }
                    }
                    if full(ui, true, tr("Export table (.bd)...")).clicked() && st.sel < st.tables.len() {
                        let t = &st.tables[st.sel];
                        save_text(&format!("{}_table.bd", t.name), tr("GMFC table (*.bd)"), "bd", &crate::config::export_table_bd(t));
                    }
                });
            }));
            let (ok, cancel) = ok_cancel(ui);
            if ok {
                app.settings.tables = st.tables.clone();
                app.settings.current_table = st.current;
                let _ = app.settings.save();
                app.last_cut = None;
                keep = false;
            }
            if cancel {
                keep = false;
            }
        });
        if open && keep {
            app.dlg.table_mgt = Some(st);
        }
    }

    /// Both axes in one table: a label column, then X and Y side by side (same fields and
    /// ranges as `axis_grid`).
    fn axes_grid(ui: &mut egui::Ui, x: &mut crate::config::Axis, y: &mut crate::config::Axis) {
        let f = |ui: &mut egui::Ui, d: egui::DragValue| {
            field(ui, d);
        };
        egui::Grid::new("maxes").num_columns(3).spacing([14.0, 6.0]).show(ui, |ui| {
            ui.label("");
            col_head(ui, tr("X"));
            col_head(ui, tr("Y"));
            ui.end_row();
            ui.label(tr("Steps per revolution"));
            for a in [&mut *x, &mut *y] {
                f(ui, egui::DragValue::new(&mut a.steps_per_rev).range(1..=100000));
            }
            ui.end_row();
            ui.label(tr("Screw thread (mm)"));
            for a in [&mut *x, &mut *y] {
                f(ui, egui::DragValue::new(&mut a.thread).speed(0.01).max_decimals(4).min_decimals(1));
            }
            ui.end_row();
            ui.label(tr("Step lost/inverse direction"));
            for a in [&mut *x, &mut *y] {
                f(ui, egui::DragValue::new(&mut a.lost_steps).range(0..=10000));
            }
            ui.end_row();
            ui.label(tr("Backlash speed (% of max)"));
            for a in [&mut *x, &mut *y] {
                f(ui, egui::DragValue::new(&mut a.backlash_speed).range(1..=100));
            }
            ui.end_row();
            ui.label(tr("Minimum time between steps no acceleration (ms)"));
            for a in [&mut *x, &mut *y] {
                f(ui, egui::DragValue::new(&mut a.min_time).speed(0.05).max_decimals(3).min_decimals(1));
            }
            ui.end_row();
            ui.label(trd(&format!("Maximum speed in {} no acceleration (mm/s)", "X / Y")));
            for a in [&*x, &*y] {
                value(ui, format!("{:.3}", a.vmax()));
            }
            ui.end_row();
            ui.label(tr("Minimum time between steps with acceleration (ms)"));
            for a in [&mut *x, &mut *y] {
                f(ui, egui::DragValue::new(&mut a.min_time_acc).speed(0.05).max_decimals(3).min_decimals(1));
            }
            ui.end_row();
            ui.label(trd(&format!("Maximum speed in {} with acceleration (mm/s)", "X / Y")));
            for a in [&*x, &*y] {
                value(ui, format!("{:.3}", a.vmax_acc()));
            }
            ui.end_row();
            ui.label(tr("Acceleration steps"));
            for a in [&mut *x, &mut *y] {
                f(ui, egui::DragValue::new(&mut a.acc_steps).range(0..=100000));
            }
            ui.end_row();
            ui.label(tr("Left axis inversion"));
            for a in [&mut *x, &mut *y] {
                right_cell(ui, |ui| theme::toggle(ui, &mut a.invert_left));
            }
            ui.end_row();
            ui.label(tr("Right axis inversion"));
            for a in [&mut *x, &mut *y] {
                right_cell(ui, |ui| theme::toggle(ui, &mut a.invert_right));
            }
            ui.end_row();
        });
    }

    fn table_cfg(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some(mut t) = app.dlg.table_cfg.take() else { return };
        let mut open = true;
        let mut keep = true;
        mwin(ctx, tr("Table Configuration")).open(&mut open).show(ctx, |ui| {
            sheet(ui);
            theme::chip(ui, trd(&format!("Current table: {}", t.name)));
            ui.add_space(6.0);
            body(ui, |ui| ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                group(ui, &format!("{}  /  {}", tr("X Axis Configuration"), tr("Y Axis Configuration")), 560.0, |ui| {
                    axes_grid(ui, &mut t.x, &mut t.y);
                });
                column(ui, 360.0, |ui| {
                    group(ui, tr("Dimensions"), 360.0, |ui| {
                        form("mdims").show(ui, |ui| {
                            mrow(ui, tr("Distance bet. wire support (mm)"), &mut t.wire_distance, 1.0, 1);
                            mrow(ui, tr("X Axis travel (mm)"), &mut t.x_travel, 1.0, 1);
                            mrow(ui, tr("Y Axis travel (mm)"), &mut t.y_travel, 1.0, 1);
                            mrow(ui, tr("Zero position in X"), &mut t.zero_x, 0.5, 1);
                            mrow(ui, tr("Zero position in Y"), &mut t.zero_y, 0.5, 1);
                        });
                        ui.add_space(4.0);
                        switch(ui, &mut t.reverse_layout, tr("Reverse table layout"));
                    });
                    group(ui, tr("Driver and Hardware Interface"), 360.0, |ui| {
                        ui.radio_value(&mut t.interface, Interface::GCode, tr("G-code / .cut files (controller software)"));
                        ui.radio_value(&mut t.interface, Interface::Usb, tr("USB interface (files)"));
                        ui.radio_value(&mut t.interface, Interface::Parallel, tr("Parallel port (old PC only)"));
                        ui.add_space(4.0);
                        switch(ui, &mut t.heat_acquisition, tr("Hardware interface with heat acquisition"));
                    });
                    group(ui, tr("Miscellaneous"), 360.0, |ui| {
                        form("mmisc").show(ui, |ui| {
                            mrow(ui, tr("Timer value (us)"), &mut t.timer_us, 50.0, 0);
                            mrow(ui, tr("Time for wire heating (sec)"), &mut t.heat_time, 0.5, 1);
                        });
                    });
                });
            }));
            bar(
                ui,
                |ui, right| if !right {
                    if secondary(ui, true, tr(" Default ")).clicked() {
                        let name = t.name.clone();
                        let foams = t.foams.clone();
                        t = Table { name, foams, ..Table::default() };
                    }
                } else {
                    if secondary(ui, true, tr(" Cancel ")).clicked() {
                        keep = false;
                    }
                    if primary(ui, true, tr("   OK   ")).clicked() {
                        *app.settings.table_mut() = t.clone();
                        let _ = app.settings.save();
                        app.last_cut = None;
                        keep = false;
                    }
                },
            );
        });
        if open && keep {
            app.dlg.table_cfg = Some(t);
        }
    }

    fn foam_mgt(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some(mut st) = app.dlg.foam_mgt.take() else { return };
        let mut open = true;
        let mut keep = true;
        let table_name = app.settings.table().name.clone();
        mwin(ctx, tr("Foam management")).open(&mut open).show(ctx, |ui| {
            sheet(ui);
            let pal = theme::modern();
            theme::chip(ui, trd(&format!("Table: {}", table_name)));
            ui.add_space(6.0);
            body(ui, |ui| ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                group(ui, "", 250.0, |ui| {
                    if let Some(i) = pick_list(ui, "mfl", st.foams.iter().map(|f| f.name.as_str()), st.sel) {
                        st.sel = i;
                    }
                    ui.add_space(6.0);
                    ui.add(tin(egui::TextEdit::singleline(&mut st.new_name).desired_width(f32::INFINITY).hint_text(tr("Enter a new name for this material..."))))
                        .on_hover_text(tr("Enter a new name for this material..."));
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if ui.button(tr("New")).clicked() {
                            let n = if st.new_name.trim().is_empty() { format!("Foam {}", st.foams.len() + 1) } else { st.new_name.trim().to_string() };
                            st.foams.push(Foam::named(&n));
                            st.sel = st.foams.len() - 1;
                            st.new_name.clear();
                        }
                        if ui.button(tr("Rename")).clicked() && !st.new_name.trim().is_empty() && !st.foams.is_empty() {
                            st.foams[st.sel].name = st.new_name.trim().to_string();
                            st.new_name.clear();
                        }
                        if ui.button(RichText::new(tr("Delete")).color(pal.danger)).clicked() && !st.foams.is_empty() {
                            st.foams.remove(st.sel);
                            st.sel = st.sel.saturating_sub(1);
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if ui.button(tr("Import .bd")).on_hover_text(tr("Read an old <table>_foam.bd file")).clicked() {
                            if let Some(p) = rfd::FileDialog::new().add_filter(tr("GMFC foams (*.bd)"), &["bd"]).pick_file() {
                                let f = crate::config::import_foam_bd(&String::from_utf8_lossy(&std::fs::read(p).unwrap_or_default()));
                                st.foams.extend(f);
                            }
                        }
                        if ui.button(tr("Export .bd")).clicked() {
                            save_text("foam.bd", tr("GMFC foams (*.bd)"), "bd", &crate::config::export_foam_bd(&st.foams));
                        }
                    });
                });
                if let Some(f) = st.foams.get_mut(st.sel) {
                    group(ui, &f.name.clone(), 360.0, |ui| {
                        theme::segmented(ui, &mut f.computed_heat, &[(true, tr("Computer controlled heat")), (false, tr("Fixed heat"))]);
                        ui.add_space(6.0);
                        form("mfoamg").show(ui, |ui| {
                            if f.computed_heat {
                                mrow(ui, tr("Speed Smax (mm/s)"), &mut f.vmax, 0.05, 2);
                                mrow_u(ui, tr("Heat at Smax (%)"), &mut f.heat_max, 0, 100);
                                mrow(ui, tr("Speed Smin (mm/s)"), &mut f.vmin, 0.05, 2);
                                mrow_u(ui, tr("Heat at Smin (%)"), &mut f.heat_min, 0, 100);
                            } else {
                                mrow(ui, tr("Speed S (mm/s)"), &mut f.vmax, 0.05, 2);
                                mrow_u(ui, tr("Heat (%)"), &mut f.heat_max, 0, 100);
                            }
                            mrow(ui, tr("Kerf at S (mm)"), &mut f.kerf, 0.01, 3);
                            mrow(ui, tr("Kerf at S/2 (mm)"), &mut f.kerf_half, 0.01, 3);
                        });
                        ui.add_space(6.0);
                        // reference-line chart: kerf (accent) and heat (danger) against speed
                        let (resp, painter) = canvas(ui, egui::vec2(330.0, 120.0));
                        let r = resp.rect.shrink2(egui::vec2(12.0, 10.0));
                        for i in 0..=4 {
                            let y = egui::lerp(r.bottom()..=(r.top() + 14.0), i as f32 / 4.0);
                            painter.hline(r.x_range(), y, Stroke::new(1.0_f32, pal.canvas_grid));
                        }
                        let vmax = (f.vmax * 1.2).max(0.5);
                        let mx = |v: f64| r.left() + (v / vmax) as f32 * r.width();
                        let my = |v: f64, top: f64| r.bottom() - (v / top) as f32 * (r.height() - 14.0);
                        let kp: Vec<egui::Pos2> = (0..=20).map(|i| vmax * i as f64 / 20.0).map(|v| egui::pos2(mx(v), my(f.kerf_at(v), (f.kerf_half * 2.5).max(0.1)))).collect();
                        painter.add(egui::Shape::line(kp, Stroke::new(1.8_f32, theme::accent_ink())));
                        // heat: the reference line of a computer-controlled foam; a fixed-heat
                        // foam is cut at one heat whatever the speed, so its line is flat (the
                        // chart used to draw nothing then, which left the "heat (red)" of the
                        // caption without a curve)
                        let heat = |v: f64| if f.computed_heat { f.heat_at(v) } else { f.heat_max as f64 };
                        let hp: Vec<egui::Pos2> = (0..=20).map(|i| vmax * i as f64 / 20.0).map(|v| egui::pos2(mx(v), my(heat(v).clamp(0.0, 100.0), 100.0))).collect();
                        painter.add(egui::Shape::line(hp, Stroke::new(1.8_f32, pal.danger)));
                        painter.text(resp.rect.left_top() + egui::vec2(10.0, 6.0), Align2::LEFT_TOP, tr("kerf (blue), heat (red) vs speed"), egui::FontId::proportional(11.0), pal.text_muted);
                    });
                }
            }));
            let (ok, cancel) = ok_cancel(ui);
            if ok {
                app.settings.table_mut().foams = st.foams.clone();
                let _ = app.settings.save();
                app.last_cut = None;
                keep = false;
            }
            if cancel {
                keep = false;
            }
        });
        if open && keep {
            app.dlg.foam_mgt = Some(st);
        }
    }

    fn timer(app: &mut HotWingApp, ctx: &egui::Context) {
        if !app.dlg.timer {
            return;
        }
        let mut open = true;
        let mut done = false;
        let t = app.settings.table().timer_us;
        mwin(ctx, tr("Timer Visualization")).open(&mut open).show(ctx, |ui| {
            sheet(ui);
            let pal = theme::modern();
            group(ui, "", 420.0, |ui| {
                ui.label(trd(&format!("Configured value (us): {:.0}", t)));
                ui.label(trd(&format!("Interrupt frequency: {:.0} Hz", 1.0e6 / t.max(1.0))));
                ui.label(trd(&format!("Heat period (100 timer periods): {:.0} ms", t * 100.0 / 1000.0)));
            });
            ui.add_space(8.0);
            ui.label(RichText::new(tr("Current value (us): no interface card connected")).color(pal.warning));
            ui.allocate_ui(egui::vec2(420.0, 0.0), |ui| {
                ui.add(egui::Label::new(theme::muted(tr("This version sends cuts to files (.cut or G-code) for a modern controller, so there is no timer card to measure."))).wrap());
            });
            bar(ui, |ui, right| if right {
                done = primary(ui, true, tr("  Done  ")).clicked();
            });
        });
        if !open || done {
            app.dlg.timer = false;
        }
    }

    fn zero_axis(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some(mut st) = app.dlg.zero.take() else { return };
        let mut open = true;
        let mut keep = true;
        let tbl = app.settings.table().clone();
        mwin(ctx, tr("Zero axis")).open(&mut open).show(ctx, |ui| {
            sheet(ui);
            const W: f32 = 500.0;
            ui.allocate_ui(egui::vec2(W, 0.0), |ui| {
                ui.add(egui::Label::new(theme::muted(tr("Virtual machine: moves are simulated (no interface card). Use it to check distances, speeds and travel limits."))).wrap());
            });
            ui.add_space(6.0);
            let names = [tr("XG"), tr("YG"), tr("XD"), tr("YD")];
            let step = [tbl.x.step(), tbl.y.step(), tbl.x.step(), tbl.y.step()];
            group(ui, "", W, |ui| {
                switch(ui, &mut st.synchronized, tr("Synchronized"));
                ui.add_space(4.0);
                egui::Grid::new("mzg").num_columns(5).spacing([10.0, 6.0]).show(ui, |ui| {
                    for i in 0..4 {
                        ui.label(RichText::new(names[i]).color(theme::modern().text));
                        value(ui, format!("{:9.3} mm", st.pos[i]));
                        let mut mv = 0.0;
                        if ui.button(tr("◀ step")).clicked() {
                            mv = -step[i];
                        }
                        if ui.button(tr("step ▶")).clicked() {
                            mv = step[i];
                        }
                        field(ui, egui::DragValue::new(&mut st.dist[i]).speed(0.5).suffix(tr(" mm")));
                        ui.end_row();
                        if mv != 0.0 {
                            st.pos[i] += mv;
                            if st.synchronized {
                                st.pos[(i + 2) % 4] += mv;
                            }
                        }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.add(theme::primary_button(tr("Move")).min_size(egui::vec2(70.0, 28.0))).clicked() {
                        let reps = st.schizo.max(1);
                        let mut total = 0.0;
                        for r in 0..reps {
                            let sign = if r % 2 == 0 { 1.0 } else { -1.0 };
                            let mut d = st.dist;
                            for v in d.iter_mut() {
                                *v *= sign;
                            }
                            let t = (d[0].abs().max(d[2].abs()) / tbl.x.vmax()).max(d[1].abs().max(d[3].abs()) / tbl.y.vmax());
                            total += t;
                            for i in 0..4 {
                                st.pos[i] += d[i];
                            }
                        }
                        st.log.push(trd(&format!("Move done in {}", cut::fmt_time(total))));
                        let lim = [tbl.x_travel, tbl.y_travel, tbl.x_travel, tbl.y_travel];
                        for i in 0..4 {
                            if st.pos[i] - [tbl.zero_x, tbl.zero_y, tbl.zero_x, tbl.zero_y][i] > lim[i] || st.pos[i] < -lim[i] {
                                st.log.push(trd(&format!("{} axis limit overflow", names[i])));
                            }
                        }
                    }
                    if ui.button(tr("Raz")).clicked() {
                        st.dist = [0.0; 4];
                    }
                    if ui.button(tr("Chs")).clicked() {
                        for v in st.dist.iter_mut() {
                            *v = -*v;
                        }
                    }
                    ui.add_space(8.0);
                    ui.label(tr("Schizo Num"));
                    field(ui, egui::DragValue::new(&mut st.schizo).range(1..=100));
                });
            });
            ui.add_space(8.0);
            let timer_ms = tbl.timer_us / 1000.0;
            group(ui, tr("Motor speed"), W, |ui| {
                egui::Grid::new("mzspeed").num_columns(5).spacing([8.0, 6.0]).show(ui, |ui| {
                    ui.label(tr("Min time between steps (ms)"));
                    if ui.small_button("▼").clicked() {
                        st.min_time = (st.min_time - timer_ms).max(timer_ms);
                    }
                    value(ui, format!("{:.3}", st.min_time));
                    if ui.small_button("▲").clicked() {
                        st.min_time += timer_ms;
                    }
                    let a = crate::config::Axis { min_time: st.min_time, ..tbl.x.clone() };
                    value(ui, format!("= {:.2} mm/s", a.vmax()));
                    ui.end_row();
                    ui.label(tr("Min time with acceleration (ms)"));
                    if ui.small_button("▼").clicked() {
                        st.min_time_acc = (st.min_time_acc - timer_ms).max(timer_ms);
                    }
                    value(ui, format!("{:.3}", st.min_time_acc));
                    if ui.small_button("▲").clicked() {
                        st.min_time_acc += timer_ms;
                    }
                    ui.label("");
                    ui.end_row();
                });
            });
            let log: Vec<String> = st.log.iter().rev().take(4).cloned().collect();
            if !log.is_empty() {
                ui.add_space(8.0);
                status_panel(ui, &[], &log, W, false);
            }
            bar(ui, |ui, right| if right {
                if secondary(ui, true, tr(" Cancel ")).clicked() {
                    keep = false;
                }
                if primary(ui, true, tr("Set Zero")).clicked() {
                    let t = app.settings.table_mut();
                    t.x.min_time = st.min_time;
                    t.y.min_time = st.min_time.max(t.y.min_time.min(st.min_time));
                    t.x.min_time_acc = st.min_time_acc;
                    let _ = app.settings.save();
                    keep = false;
                }
            });
        });
        if open && keep {
            app.dlg.zero = Some(st);
        }
    }

    fn files(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some(mut s) = app.dlg.files.take() else { return };
        let mut open = true;
        let mut keep = true;
        mwin(ctx, tr("Directories and configuration")).open(&mut open).show(ctx, |ui| {
            sheet(ui);
            const W: f32 = 660.0;
            group(ui, "", W, |ui| {
                egui::Grid::new("mdirs").num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
                    for (label, v) in [(tr("Profile Directory"), &mut s.profile_dir), (tr("Project Directory"), &mut s.project_dir)] {
                        ui.label(label);
                        ui.add(tin(egui::TextEdit::singleline(v).desired_width(340.0)));
                        if ui.button(tr("Browse")).clicked() {
                            if let Some(p) = rfd::FileDialog::new().pick_folder() {
                                *v = p.to_string_lossy().to_string();
                            }
                        }
                        ui.end_row();
                    }
                    ui.label(tr("Configuration Directory"));
                    ui.add(egui::Label::new(theme::muted(crate::config::config_dir().to_string_lossy().to_string())).truncate());
                    ui.end_row();
                    ui.label(tr("Finished Cutting Sound"));
                    ui.add(tin(egui::TextEdit::singleline(&mut s.finish_sound).desired_width(340.0)));
                    if ui.button(tr("Browse")).clicked() {
                        if let Some(p) = rfd::FileDialog::new().add_filter(tr("Sound (*.wav)"), &["wav"]).pick_file() {
                            s.finish_sound = p.to_string_lossy().to_string();
                        }
                    }
                    ui.end_row();
                });
                ui.add_space(4.0);
                switch(ui, &mut s.auto_update, tr("Detection of new HotWing versions through the net")).on_hover_text(tr("HotWing asks GitHub for a newer version when it starts, downloads it and uses it after a restart."));
            });
            ui.add_space(10.0);
            body(ui, |ui| ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                let cw = (W - 24.0) / 3.0;
                for (title, id, rows) in [
                    (tr("Root profile colors"), "mcolr", [(tr("Upper surface"), 0usize), (tr("Lower surface"), 1)]),
                    (tr("Tip profile colors"), "mcolt", [(tr("Upper surface"), 2), (tr("Lower surface"), 3)]),
                    (tr("Messages"), "mcolm", [(tr("Comments"), 4), (tr("Error"), 5)]),
                ] {
                    group(ui, title, cw, |ui| {
                        form(id).show(ui, |ui| {
                            for (label, k) in rows {
                                let c = match k {
                                    0 => &mut s.colors.root_upper,
                                    1 => &mut s.colors.root_lower,
                                    2 => &mut s.colors.tip_upper,
                                    3 => &mut s.colors.tip_lower,
                                    4 => &mut s.colors.message,
                                    _ => &mut s.colors.error,
                                };
                                color_row(ui, label, c);
                            }
                        });
                    });
                }
            }));
            bar(
                ui,
                |ui, right| if !right {
                    if secondary(ui, true, tr(" Default ")).clicked() {
                        let d = Settings::default();
                        s.profile_dir = d.profile_dir;
                        s.project_dir = d.project_dir;
                        s.colors = d.colors;
                        s.finish_sound.clear();
                    }
                } else {
                    if secondary(ui, true, tr(" Cancel ")).clicked() {
                        keep = false;
                    }
                    if primary(ui, true, tr("  Done  ")).clicked() {
                        app.settings = s.clone();
                        let _ = app.settings.save();
                        keep = false;
                    }
                },
            );
        });
        if open && keep {
            app.dlg.files = Some(s);
        }
    }

    // ---------------------------------------------------------------- cutting

    /// Left form column of the panel cut: side and order, kerf, trimming, block position.
    fn cut_form_a(ui: &mut egui::Ui, o: &mut CutOptions, w: f32) -> bool {
        let mut ch = false;
        column(ui, w, |ui| {
            group(ui, tr("Section"), w, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ch |= theme::segmented(ui, &mut o.right_wing, &[(true, tr("Right")), (false, tr("Left"))]);
                    ui.add_space(4.0);
                    ch |= theme::segmented(ui, &mut o.top_first, &[(true, tr("Top")), (false, tr("Bottom"))]);
                });
            });
            group(ui, tr("Wire Kerf Compensation"), w, |ui| {
                ch |= switch(ui, &mut o.kerf_profile, tr("Profile")).changed();
                ch |= switch(ui, &mut o.kerf_lower_ref, tr("Ref. Lower Surface")).changed();
            });
            group(ui, tr("Block Trimming"), w, |ui| {
                let trims = [(Trimming::None, tr("None")), (Trimming::Before, tr("Before")), (Trimming::While, tr("While")), (Trimming::After, tr("After")), (Trimming::Only, tr("Only"))];
                let cur = trims.iter().find(|(t, _)| *t == o.trimming).map(|x| x.1).unwrap_or("");
                egui::ComboBox::from_id_salt("mpc_trim").width(w - 34.0).selected_text(cur).show_ui(ui, |ui| {
                    for (t, l) in trims {
                        ch |= ui.selectable_value(&mut o.trimming, t, l).changed();
                    }
                });
                ui.add_space(2.0);
                form("mpc1").show(ui, |ui| {
                    ch |= mrow(ui, tr("Clearance (mm)"), &mut o.clearance, 1.0, 1);
                });
            });
            group(ui, tr("Block Position"), w, |ui| {
                ch |= switch(ui, &mut o.centered, tr("Block Centered in Z")).changed();
                ui.add_space(2.0);
                form("mpc2").show(ui, |ui| {
                    if !o.centered {
                        ch |= mrow(ui, tr("Root Axis Offset (mm)"), &mut o.root_axis_offset, 1.0, 1);
                    }
                    ch |= mrow(ui, tr("Offset X0 (mm)"), &mut o.offset_x0, 0.5, 1);
                    ch |= mrow(ui, tr("Wedge Y0 (mm)"), &mut o.wedge_y0, 0.5, 1);
                    ch |= mrow(ui, tr("Margin outside Block (mm)"), &mut o.margin_outside, 0.5, 1);
                });
            });
        });
        ch
    }

    /// Second form column of the panel cut: intermediate section, foam and speed, repeat.
    fn cut_form_b(ui: &mut egui::Ui, st: &mut PanelCutState, table: &Table, w: f32) -> bool {
        let mut ch = false;
        column(ui, w, |ui| {
            group(ui, tr("Cut parameters"), w, |ui| {
                form("mpc4").show(ui, |ui| {
                    ui.label(tr("Foam Type"));
                    if foam_combo(ui, "pcfoam", &table.foams, &mut st.foam) {
                        ch = true;
                    }
                    ui.end_row();
                });
                let o = &mut st.opt;
                let fixed = table.foams.iter().find(|f| f.name == st.foam).map(|f| !f.computed_heat).unwrap_or(false);
                ui.add_space(2.0);
                ui.label(tr("Cut speed"));
                ch |= theme::segmented(ui, &mut o.speed, &[(SpeedChoice::Auto, if fixed { tr("Measured") } else { tr("Maximum") }), (SpeedChoice::User, tr("User choice"))]);
                if o.speed == SpeedChoice::User {
                    ch |= field(ui, egui::DragValue::new(&mut o.user_speed).speed(0.05).range(0.05..=50.0).suffix(tr(" mm/s"))).changed();
                }
                ui.add_space(4.0);
                ch |= switch(ui, &mut o.raise_at_max, tr("Accelerated Positioning")).changed();
                ch |= switch(ui, &mut o.cut_accel, tr("Cutting with acceleration")).changed();
            });
            let o = &mut st.opt;
            group(ui, tr("Intermediate Section"), w, |ui| {
                ch |= switch(ui, &mut o.intermediate, tr("Section")).changed();
                if o.intermediate {
                    ui.add_space(2.0);
                    form("mpc3").show(ui, |ui| {
                        ch |= mrow(ui, tr("Position Z (mm)"), &mut o.intermediate_z, 1.0, 1);
                    });
                    ch |= theme::segmented(ui, &mut o.intermediate_root_part, &[(true, tr("Root part")), (false, tr("Tip part"))]);
                }
            });
            group(ui, tr("Repeat"), w, |ui| {
                form("mpc5").show(ui, |ui| {
                    label_cell(ui, tr("Number"));
                    ch |= field(ui, egui::DragValue::new(&mut o.repeat).range(1..=20)).changed();
                    ui.end_row();
                });
                ui.add_space(2.0);
                ch |= switch(ui, &mut o.intertwined, tr("L/R panel intertwined")).changed();
                ch |= switch(ui, &mut o.separation, tr("Block separation")).changed();
            });
        });
        ch
    }

    fn panel_cut(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some(mut st) = app.dlg.cut.take() else { return };
        let mut open = true;
        let mut keep = true;
        let mut ch = false;
        let table = app.settings.table().clone();
        // three columns when the window is wide enough, else the views go under the form
        let wide = ctx.screen_rect().width() >= 1100.0;
        mwin(ctx, tr("Panel Cutting")).open(&mut open).show(ctx, |ui| {
            sheet(ui);
            const COL: f32 = 300.0;
            const VIEW: f32 = 440.0;
            let views = |ui: &mut egui::Ui, st: &mut PanelCutState, app: &HotWingApp| {
                column(ui, VIEW, |ui| {
                    group(ui, "", VIEW, |ui| {
                        // the captions of the two views are strong labels, which egui draws in
                        // the accent; give them the colour and weight of the section labels
                        ui.visuals_mut().widgets.active.fg_stroke.color = theme::modern().text_muted;
                        ui.style_mut().override_font_id = Some(theme::semibold(theme::SMALL_SIZE + 1.0));
                        crate::views::table_views(ui, app.project.panel(), &table, &st.opt, egui::vec2(VIEW - 30.0, 290.0));
                    });
                    let (errs, mut info) = match &st.result {
                        Some(r) => (r.errors.clone(), r.info.clone()),
                        None => (Vec::new(), Vec::new()),
                    };
                    if !st.status.is_empty() {
                        info.push(st.status.clone());
                    }
                    status_panel(ui, &errs, &info, VIEW, true);
                    ui.horizontal(|ui| {
                        switch(ui, &mut st.step_details, tr("Step Details"));
                        ui.add_space(10.0);
                        ui.label(theme::muted(tr("G-code axes")));
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for i in 0..4 {
                            let mut s = st.gcode.letters[i].to_string();
                            if ui.add(egui::TextEdit::singleline(&mut s).desired_width(16.0).horizontal_align(Align::Center)).changed() {
                                if let Some(c) = s.chars().last() {
                                    st.gcode.letters[i] = c.to_ascii_uppercase();
                                }
                            }
                        }
                    });
                });
            };
            body(ui, |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = GAP;
                    ch |= cut_form_a(ui, &mut st.opt, COL);
                    ch |= cut_form_b(ui, &mut st, &table, COL);
                    if wide {
                        views(ui, &mut st, app);
                    }
                });
                if !wide {
                    ui.add_space(10.0);
                    views(ui, &mut st, app);
                }
            });
            let ok = st.result.as_ref().map(|r| r.errors.is_empty()).unwrap_or(false);
            bar(
                ui,
                |ui, right| if !right {
                    if secondary(ui, ok, tr("Cut to File")).on_hover_text(tr("Write a .cut script")).clicked() {
                        if let Some(r) = &st.result {
                            if let Some(m) = save_text(&format!("panel{}.cut", app.project.current + 1), tr("Scripts cut (*.cut)"), "cut", &cut::write_cut(&r.traj, &table, st.step_details)) {
                                st.status = m;
                            }
                        }
                    }
                    if secondary(ui, ok, tr("Export G-code")).on_hover_text(tr("Write a 4-axis G-code file for a hot-wire controller")).clicked() {
                        if let Some(r) = &st.result {
                            if let Some(m) = save_text(&format!("panel{}.nc", app.project.current + 1), tr("G-code (*.nc)"), "nc", &cut::write_gcode(&r.traj, &st.gcode)) {
                                st.status = m;
                            }
                        }
                    }
                } else {
                    if secondary(ui, true, tr(" Cancel ")).clicked() {
                        keep = false;
                    }
                    if primary(ui, ok, tr("   Cut   ")).on_hover_text(tr("Run the cut on the virtual machine (preview)")).clicked() {
                        if let Some(r) = &st.result {
                            app.dlg.preview = Some(PreviewState::new(r.traj.clone(), trd(&format!("Panel {} cut", app.project.current + 1))));
                            app.dlg.preview.as_mut().unwrap().playing = true;
                        }
                    }
                },
            );
        });
        if ch {
            if app.project.foam != st.foam {
                app.project.foam = st.foam.clone();
                app.dirty = true;
            }
            st.recompute(&app.project, &app.settings);
            st.status.clear();
        }
        app.cut_opts = st.opt.clone();
        app.last_cut = st.result.clone();
        if open && keep {
            app.dlg.cut = Some(st);
        }
    }

    /// Bottom part of the simple-cut windows (same actions as `simple_buttons`): the result
    /// panel, then Cut to File / Export G-code on the left and Cut / Done on the right.
    fn simple_buttons(
        ui: &mut egui::Ui,
        app: &mut HotWingApp,
        status: &mut Vec<String>,
        make: &dyn Fn(&Table, Option<&Foam>) -> Result<Trajectory, String>,
        title: &str,
        file: &str,
    ) -> bool {
        let table = app.settings.table().clone();
        let (errs, info): (Vec<String>, Vec<String>) = status.iter().cloned().partition(|s| !s.starts_with("Cut time") && !s.starts_with("Saved"));
        let w = ui.min_rect().width();
        if !errs.is_empty() || !info.is_empty() {
            ui.add_space(10.0);
            status_panel(ui, &errs, &info, w, false);
        }
        let mut keep = true;
        let run = |kind: u8, status: &mut Vec<String>, app: &mut HotWingApp| match make(&table, None) {
            Ok(t) => {
                if !finish_simple(&table, &t, status) {
                    return;
                }
                match kind {
                    0 => {
                        let mut p = PreviewState::new(t, title.to_string());
                        p.playing = true;
                        app.dlg.preview = Some(p);
                    }
                    1 => {
                        if let Some(m) = save_text(&format!("{file}.cut"), tr("Scripts cut (*.cut)"), "cut", &cut::write_cut(&t, &table, false)) {
                            status.push(m);
                        }
                    }
                    _ => {
                        if let Some(m) = save_text(&format!("{file}.nc"), tr("G-code (*.nc)"), "nc", &cut::write_gcode(&t, &GcodeOptions::default())) {
                            status.push(m);
                        }
                    }
                }
            }
            Err(e) => {
                status.clear();
                status.push(e);
            }
        };
        let mut action = None;
        bar(
            ui,
            |ui, right| if !right {
                if secondary(ui, true, tr("Cut to File")).clicked() {
                    action = Some(1);
                }
                if secondary(ui, true, tr("Export G-code")).clicked() {
                    action = Some(2);
                }
            } else {
                if secondary(ui, true, tr(" Done ")).clicked() {
                    keep = false;
                }
                if primary(ui, true, tr("   Cut   ")).clicked() {
                    action = Some(0);
                }
            },
        );
        if let Some(k) = action {
            run(k, status, app);
        }
        keep
    }

    fn foam_cut(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some(mut st) = app.dlg.foam_cut.take() else { return };
        let mut open = true;
        let mut keep = true;
        let foams = app.settings.table().foams.clone();
        mwin(ctx, tr("Foam Cut")).open(&mut open).show(ctx, |ui| {
            sheet(ui);
            const W: f32 = 340.0;
            body(ui, |ui| ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                group(ui, tr("Cut parameters"), W, |ui| {
                    form("mfc0").show(ui, |ui| foam_speed_rows(ui, "fcfoam", &foams, &mut st.foam, &mut st.speed));
                    ui.add_space(4.0);
                    switch(ui, &mut st.raise_at_max, tr("Raise Wire at maximum speed"));
                });
                group(ui, "", W, |ui| {
                    switch(ui, &mut st.horizontal, tr("Horizontal cut"));
                    ui.add_space(4.0);
                    form("mfcg").show(ui, |ui| {
                        if st.horizontal {
                            mrow(ui, tr("Offset in Y (mm)"), &mut st.y, 0.5, 2);
                            mrow(ui, tr("Cut width (mm)"), &mut st.width, 1.0, 0);
                        } else {
                            mrow(ui, tr("Height of cut (mm)"), &mut st.height, 0.5, 2);
                            switch(ui, &mut st.angle, tr("Angle"));
                            ui.end_row();
                            if st.angle {
                                mrow(ui, tr("Alpha angle (degree)"), &mut st.alpha, 0.1, 2);
                            } else {
                                mrow(ui, tr("Width of cut (mm)"), &mut st.x, 0.5, 2);
                            }
                        }
                    });
                });
            }));
            let snap = st_clone_fc(&st);
            let mut status = std::mem::take(&mut st.status);
            keep = simple_buttons(ui, app, &mut status, &|t, _| find_foam(t, &snap.foam).map(|f| foam_cut_traj(&snap, t, &f)), tr("Foam cut"), "foamcut");
            st.status = status;
        });
        if open && keep {
            app.dlg.foam_cut = Some(st);
        }
    }

    fn shaping(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some(mut st) = app.dlg.shaping.take() else { return };
        let mut open = true;
        let mut keep = true;
        let foams = app.settings.table().foams.clone();
        mwin(ctx, tr("Block shaping")).open(&mut open).show(ctx, |ui| {
            sheet(ui);
            const W: f32 = 320.0;
            body(ui, |ui| ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                column(ui, W, |ui| {
                    group(ui, tr("Cut parameters"), W, |ui| {
                        form("mbs0").show(ui, |ui| foam_speed_rows(ui, "bsfoam", &foams, &mut st.foam, &mut st.speed));
                    });
                    group(ui, tr("Block dimensions"), W, |ui| {
                        form("mbs4").show(ui, |ui| {
                            mrow(ui, tr("Left width (mm)"), &mut st.left_width, 0.5, 1);
                            mrow(ui, tr("Right width (mm)"), &mut st.right_width, 0.5, 1);
                            mrow(ui, tr("L-R taper (mm)"), &mut st.taper, 0.5, 1);
                            mrow(ui, tr("Length (mm)"), &mut st.length, 1.0, 1);
                        });
                    });
                });
                column(ui, W, |ui| {
                    group(ui, tr("Block position in X"), W, |ui| {
                        form("mbs1").show(ui, |ui| {
                            mrow(ui, tr("X0 offset (mm)"), &mut st.x0, 1.0, 0);
                        });
                    });
                    group(ui, tr("Block position in Z"), W, |ui| {
                        // ticking the box fills the offset with half the free width
                        if switch(ui, &mut st.centered, tr("Block centered")).changed() && st.centered {
                            st.left_offset = centered_offset(app.settings.table(), st.length);
                        }
                        if !st.centered {
                            form("mbs2").show(ui, |ui| {
                                mrow(ui, tr("Left axis offset (mm)"), &mut st.left_offset, 1.0, 0);
                            });
                        }
                    });
                    group(ui, tr("Clearance height"), W, |ui| {
                        form("mbs3").show(ui, |ui| {
                            mrow(ui, tr("Y dimension (mm)"), &mut st.clearance, 1.0, 1);
                        });
                    });
                });
            }));
            let snap = st_clone_bs(&st);
            let mut status = std::mem::take(&mut st.status);
            keep = simple_buttons(ui, app, &mut status, &|t, _| find_foam(t, &snap.foam).and_then(|f| shaping_traj(&snap, t, &f)), tr("Block shaping"), "shaping");
            st.status = status;
        });
        if open && keep {
            app.dlg.shaping = Some(st);
        }
    }

    fn spar_cut(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some(mut st) = app.dlg.spar_cut.take() else { return };
        let mut open = true;
        let mut keep = true;
        let foams = app.settings.table().foams.clone();
        mwin(ctx, tr("Spar Cut")).open(&mut open).show(ctx, |ui| {
            sheet(ui);
            const W: f32 = 320.0;
            body(ui, |ui| ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                column(ui, W, |ui| {
                    group(ui, tr("Cut parameters"), W, |ui| {
                        form("msc0").show(ui, |ui| foam_speed_rows(ui, "scfoam", &foams, &mut st.foam, &mut st.speed));
                    });
                    group(ui, tr("Block position"), W, |ui| {
                        form("msc1").show(ui, |ui| {
                            mrow(ui, tr("Offset X0 (mm)"), &mut st.x0, 1.0, 0);
                            mrow(ui, tr("Left axis offset (mm)"), &mut st.left_offset, 1.0, 0);
                        });
                    });
                    group(ui, tr("Block dimensions"), W, |ui| {
                        form("msc2").show(ui, |ui| {
                            mrow(ui, tr("Length (mm)"), &mut st.length, 1.0, 1);
                            mrow(ui, tr("Height (mm)"), &mut st.height, 0.5, 1);
                        });
                    });
                });
                group(ui, "", W, |ui| {
                    theme::segmented(ui, &mut st.round, &[(false, tr("Rectangular spar")), (true, tr("Round spar"))]);
                    ui.add_space(8.0);
                    let cell = |ui: &mut egui::Ui, v: &mut f64, speed: f64| {
                        field(ui, egui::DragValue::new(v).speed(speed));
                    };
                    egui::Grid::new("msc3").num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label("");
                        col_head(ui, tr("Left (mm)"));
                        col_head(ui, tr("Right (mm)"));
                        ui.end_row();
                        ui.label(tr("Position P"));
                        cell(ui, &mut st.pos_left, 0.5);
                        cell(ui, &mut st.pos_right, 0.5);
                        ui.end_row();
                        ui.label(tr("Wide l"));
                        cell(ui, &mut st.width_left, 0.1);
                        cell(ui, &mut st.width_right, 0.1);
                        ui.end_row();
                        ui.label(tr("Depth e"));
                        cell(ui, &mut st.depth_left, 0.1);
                        cell(ui, &mut st.depth_right, 0.1);
                        ui.end_row();
                    });
                });
            }));
            let snap = st_clone_sc(&st);
            let mut status = std::mem::take(&mut st.status);
            keep = simple_buttons(ui, app, &mut status, &|t, _| find_foam(t, &snap.foam).and_then(|f| spar_traj(&snap, t, &f)), tr("Spar cut"), "spar");
            st.status = status;
        });
        if open && keep {
            app.dlg.spar_cut = Some(st);
        }
    }

    fn cleaning(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some(mut st) = app.dlg.cleaning.take() else { return };
        let mut open = true;
        let mut keep = true;
        mwin(ctx, tr("Wire Cleaning")).open(&mut open).show(ctx, |ui| {
            sheet(ui);
            group(ui, "", 380.0, |ui| {
                form("mwc").show(ui, |ui| {
                    mrow(ui, tr("Wire height (mm)"), &mut st.height, 1.0, 1);
                    mrow_u(ui, tr("Cleaning time (sec)"), &mut st.time, 0, 100000);
                    mrow_u(ui, tr("Heat (%)"), &mut st.heat, 0, 100);
                });
            });
            let (h, t, heat) = (st.height, st.time, st.heat);
            let mut status = std::mem::take(&mut st.status);
            keep = simple_buttons(
                ui,
                app,
                &mut status,
                &|tbl, _| cleaning_traj(&CleaningState { height: h, time: t, heat, status: Vec::new() }, tbl),
                tr("Wire cleaning"),
                "cleaning",
            );
            st.status = status;
        });
        if open && keep {
            app.dlg.cleaning = Some(st);
        }
    }

    fn test_cut(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some(mut st) = app.dlg.test_cut.take() else { return };
        let mut open = true;
        let mut keep = true;
        let foams = app.settings.table().foams.clone();
        mwin(ctx, tr("Test Cut")).open(&mut open).show(ctx, |ui| {
            sheet(ui);
            const W: f32 = 320.0;
            body(ui, |ui| ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                column(ui, W, |ui| {
                    group(ui, tr("Cut parameters"), W, |ui| {
                        form("mtc0").show(ui, |ui| {
                            ui.label(tr("Foam type"));
                            if foam_combo(ui, "tcfoam", &foams, &mut st.foam) {
                                if let Some(f) = foams.iter().find(|f| f.name == st.foam) {
                                    // speed S and heat of the foam
                                    st.speed = foam_speed(f);
                                    st.heat = f.heat_max;
                                }
                            }
                            ui.end_row();
                            ui.label(tr("Cut speed"));
                            field(ui, egui::DragValue::new(&mut st.speed).speed(0.05).range(0.05..=50.0).suffix(tr(" mm/s")));
                            ui.end_row();
                            ui.label(tr("Heat (%)"));
                            field(ui, egui::DragValue::new(&mut st.heat).range(1..=99));
                            ui.end_row();
                        });
                        ui.add_space(4.0);
                        switch(ui, &mut st.top_first, tr("Start with the top"));
                    });
                    group(ui, tr("Block Dimensions"), W, |ui| {
                        form("mtc4").show(ui, |ui| {
                            mrow(ui, tr("Left width (mm)"), &mut st.left_width, 1.0, 0);
                            mrow(ui, tr("Right width (mm)"), &mut st.right_width, 1.0, 0);
                            mrow(ui, tr("Taper L-R (mm)"), &mut st.taper, 1.0, 0);
                            mrow(ui, tr("Length (mm)"), &mut st.length, 1.0, 1);
                        });
                    });
                });
                column(ui, W, |ui| {
                    group(ui, tr("Block position in X"), W, |ui| {
                        form("mtc1").show(ui, |ui| {
                            mrow(ui, tr("X0 offset (mm)"), &mut st.x0, 1.0, 0);
                        });
                    });
                    group(ui, tr("Block position in Z"), W, |ui| {
                        switch(ui, &mut st.centered, tr("Block centered"));
                        if !st.centered {
                            form("mtc2").show(ui, |ui| {
                                mrow(ui, tr("Left axis offset (mm)"), &mut st.left_offset, 1.0, 0);
                            });
                        }
                    });
                    group(ui, tr("Space between Cuts"), W, |ui| {
                        form("mtc3").show(ui, |ui| {
                            mrow(ui, tr("Height (mm)"), &mut st.height, 1.0, 0);
                            mrow(ui, tr("Spacing (mm)"), &mut st.spacing, 1.0, 0);
                            st.height = st.height.max(1.0);
                            st.spacing = st.spacing.max(1.0);
                            ui.label(tr("Number of cuts"));
                            value(ui, st.cuts().to_string());
                            ui.end_row();
                        });
                    });
                    group(ui, tr("Clearance Height"), W, |ui| {
                        form("mtc5").show(ui, |ui| {
                            mrow(ui, tr("Y dimension (mm)"), &mut st.clearance, 1.0, 1);
                        });
                    });
                });
            }));
            let w = ui.min_rect().width();
            ui.add_space(6.0);
            ui.allocate_ui(egui::vec2(w, 0.0), |ui| {
                ui.add(egui::Label::new(theme::muted(tr("Measure the slices: kerf = spacing - slice thickness. Enter it in Foam management."))).wrap());
            });
            let snap = st_clone_tc(&st);
            let mut status = std::mem::take(&mut st.status);
            keep = simple_buttons(ui, app, &mut status, &|t, _| find_foam(t, &snap.foam).and_then(|f| test_traj(&snap, t, &f)), tr("Test cut"), "testcut");
            st.status = status;
        });
        if open && keep {
            app.dlg.test_cut = Some(st);
        }
    }

    fn preview(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some(mut st) = app.dlg.preview.take() else { return };
        let mut open = true;
        let mut keep = true;
        let total = st.traj.total_time();
        let now = ctx.input(|i| i.time);
        if st.playing && !st.suspended {
            if let Some(l) = st.last {
                st.t = (st.t + (now - l) * st.factor).min(total);
            }
            st.last = Some(now);
            if st.t >= total {
                st.playing = false;
                st.last = None;
            }
            ctx.request_repaint();
        } else {
            st.last = None;
        }
        let table = app.settings.table().clone();
        let title = trd(&format!("{} - virtual cut", st.title));
        mwin_id(ctx, &title, egui::Id::new(("modern", "preview"))).open(&mut open).resizable(true).show(ctx, |ui| {
            sheet(ui);
            let pal = theme::modern();
            const W: f32 = 640.0;
            crate::views::trajectory_view(ui, &st.traj, Some(st.t), egui::vec2(W, 360.0));
            let mut heat = 0;
            let mut acc = 0.0;
            let mut label = String::new();
            for s in &st.traj.segs {
                match s {
                    cut::Seg::Heat(h) => heat = *h,
                    cut::Seg::Comment(c) => label = c.clone(),
                    cut::Seg::Move { t, .. } => {
                        acc += t;
                        if acc >= st.t {
                            break;
                        }
                    }
                    _ => {}
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} / {}", cut::fmt_time(st.t), cut::fmt_time(total))).font(theme::semibold(theme::BODY_SIZE)).color(pal.text));
                theme::chip(ui, trd(&format!("Heat {} %", heat)));
                ui.label(theme::muted(trd(&label)));
            });
            ui.add(egui::ProgressBar::new((st.t / total.max(1e-9)) as f32).desired_width(W).desired_height(6.0).fill(pal.accent));
            if st.suspended {
                ui.label(RichText::new(tr("Cut suspended. What's next?")).color(pal.warning));
            }
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                if !st.playing {
                    if primary(ui, true, tr("▶ Run")).clicked() {
                        if st.t >= total {
                            st.t = 0.0;
                        }
                        st.playing = true;
                        st.suspended = false;
                    }
                } else if !st.suspended {
                    if secondary(ui, true, tr("⏸ Pause")).clicked() {
                        st.suspended = true;
                    }
                } else {
                    if primary(ui, true, tr("Start again")).clicked() {
                        st.suspended = false;
                    }
                    if secondary(ui, true, tr("Stop and return to zero")).clicked() {
                        st.suspended = false;
                        st.playing = false;
                        st.t = 0.0;
                    }
                }
                ui.add_space(6.0);
                ui.label(theme::muted(tr("Simulation speed")));
                egui::ComboBox::from_id_salt("pfac").width(64.0).selected_text(format!("x{}", st.factor)).show_ui(ui, |ui| {
                    for f in [1.0, 2.0, 5.0, 10.0, 50.0, 200.0] {
                        ui.selectable_value(&mut st.factor, f, format!("x{f}"));
                    }
                });
                ui.spacing_mut().slider_width = (W - ui.min_rect().width() - 12.0).max(80.0);
                ui.add(egui::Slider::new(&mut st.t, 0.0..=total.max(0.001)).show_value(false));
            });
            let finished = !st.playing && st.t >= total && total > 0.0;
            if finished || !st.status.is_empty() {
                ui.add_space(6.0);
                let mut info = Vec::new();
                if !st.status.is_empty() {
                    info.push(st.status.clone());
                }
                if finished {
                    info.push(tr("Cut finished.").to_string());
                }
                status_panel(ui, &[], &info, W, false);
            }
            bar(
                ui,
                |ui, right| if !right {
                    switch(ui, &mut st.step_details, tr("Step Details"));
                    ui.add_space(6.0);
                    if secondary(ui, true, tr("Save .cut")).clicked() {
                        if let Some(m) = save_text("cut.cut", tr("Scripts cut (*.cut)"), "cut", &cut::write_cut(&st.traj, &table, st.step_details)) {
                            st.status = m;
                        }
                    }
                    if secondary(ui, true, tr("Save G-code")).clicked() {
                        if let Some(m) = save_text("cut.nc", tr("G-code (*.nc)"), "nc", &cut::write_gcode(&st.traj, &st.gcode)) {
                            st.status = m;
                        }
                    }
                } else {
                    if secondary(ui, true, tr(" Close ")).clicked() {
                        keep = false;
                    }
                },
            );
        });
        if open && keep {
            app.dlg.preview = Some(st);
        }
    }

    fn align(app: &mut HotWingApp, ctx: &egui::Context) {
        let Some(mut st) = app.dlg.align.take() else { return };
        let mut open = true;
        let mut keep = true;
        mwin(ctx, tr("Alignment mode")).open(&mut open).resizable(true).show(ctx, |ui| {
            sheet(ui);
            let pal = theme::modern();
            const W: f32 = 580.0;
            theme::chip(ui, trd(&format!("Root: {} points   Tip: {} points", st.root.len(), st.tip.len())));
            ui.add_space(6.0);
            let (resp, painter) = canvas(ui, egui::vec2(W, 320.0));
            let r = resp.rect;
            let cr = crate::profile::centroid(&st.root);
            let ct = crate::profile::centroid(&st.tip);
            let mut ext: f64 = 1e-6;
            for p in st.root.iter().map(|p| [p[0] - cr[0], p[1] - cr[1]]).chain(st.tip.iter().map(|p| [p[0] - ct[0], p[1] - ct[1]])) {
                ext = ext.max(p[0].abs() * 1.6).max(p[1].abs() * 2.8);
            }
            let s = (r.width() as f64 / 1.7 / ext).min(r.height() as f64 / 2.9 / ext) as f32;
            let m = |p: P, c: P| egui::pos2(r.center().x + (p[0] - c[0]) as f32 * s, r.center().y - (p[1] - c[1]) as f32 * s);
            let rp: Vec<egui::Pos2> = st.root.iter().map(|p| m(*p, cr)).collect();
            let tp: Vec<egui::Pos2> = st.tip.iter().map(|p| m(*p, ct)).collect();
            if st.grid {
                for q in rp.iter().chain(tp.iter()) {
                    painter.line_segment([r.center(), *q], Stroke::new(0.6_f32, pal.canvas_grid));
                }
            }
            painter.add(egui::Shape::line(rp.clone(), Stroke::new(1.4_f32, pal.danger)));
            painter.add(egui::Shape::line(tp.clone(), Stroke::new(1.4_f32, pal.success)));
            if let Some(p) = rp.first() {
                painter.circle(*p, 4.5, pal.canvas, Stroke::new(1.6_f32, theme::accent_ink()));
                painter.text(*p + egui::vec2(6.0, -6.0), Align2::LEFT_BOTTOM, "0", egui::FontId::proportional(11.5), theme::accent_ink());
            }
            if let Some(p) = tp.first() {
                painter.circle(*p, 4.5, pal.canvas, Stroke::new(1.6_f32, theme::accent_ink()));
            }
            if st.zero < rp.len() {
                painter.circle_filled(rp[st.zero], 3.5, pal.canvas_ink);
            }
            ui.add_space(6.0);
            ui.allocate_ui(egui::vec2(W, 0.0), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if ui.button(tr("Close shapes")).clicked() {
                        for c in [&mut st.root, &mut st.tip] {
                            if c.len() > 1 && c.first() != c.last() {
                                let f = c[0];
                                c.push(f);
                            }
                        }
                    }
                    if ui.button(tr("Reverse direction")).clicked() {
                        st.root.reverse();
                        st.tip.reverse();
                    }
                    if ui.button(tr("Segment synchronization")).on_hover_text(tr("Give both sides the same number of points, spread by length")).clicked() {
                        let n = st.root.len().max(st.tip.len()).max(2);
                        st.root = crate::profile::resample_by_length(&st.root, n);
                        st.tip = crate::profile::resample_by_length(&st.tip, n);
                        st.status = trd(&format!("Both sides now have {} points", n));
                    }
                    if ui.button(tr("Radial alignment")).clicked() {
                        let (a, b) = crate::profile::radial_align(&st.root, &st.tip);
                        st.root = a;
                        st.tip = b;
                        st.status = trd(&format!("Both sides now have {} points (counter clockwise)", st.root.len()));
                    }
                    ui.add_space(6.0);
                    switch(ui, &mut st.grid, tr("Radial grid"));
                });
            });
            ui.horizontal(|ui| {
                ui.label(tr("Define point 0 (root point number)"));
                let max = st.root.len().saturating_sub(1);
                field(ui, egui::DragValue::new(&mut st.zero).range(0..=max));
                if ui.button(tr("Define point 0")).clicked() && st.zero < st.root.len() {
                    let k = st.zero;
                    let closed = st.root.len() > 2 && st.root.first() == st.root.last();
                    if closed {
                        st.root.pop();
                    }
                    let kr = k.min(st.root.len().saturating_sub(1));
                    st.root.rotate_left(kr);
                    if closed {
                        let f = st.root[0];
                        st.root.push(f);
                    }
                    if st.tip.len() == st.root.len() || st.tip.len() + 1 == st.root.len() + 1 {
                        let tclosed = st.tip.len() > 2 && st.tip.first() == st.tip.last();
                        if tclosed {
                            st.tip.pop();
                        }
                        let kk = k.min(st.tip.len().saturating_sub(1));
                        st.tip.rotate_left(kk);
                        if tclosed {
                            let f = st.tip[0];
                            st.tip.push(f);
                        }
                    }
                    st.zero = 0;
                }
            });
            if !st.status.is_empty() {
                ui.add_space(4.0);
                status_panel(ui, &[], std::slice::from_ref(&st.status), W, false);
            }
            bar(ui, |ui, right| if right {
                if secondary(ui, true, tr(" Exit alignment mode ")).clicked() {
                    keep = false;
                }
                if primary(ui, true, tr("Save to root/tip")).clicked() {
                    let p = app.project.panel_mut();
                    let rn = p.root.airfoil.name.clone();
                    let tn = p.tip_section().airfoil.name.clone();
                    let mut ra = crate::profile::complex_airfoil(st.root.clone(), &rn, false);
                    ra.file = p.root.airfoil.file.clone();
                    let mut ta = crate::profile::complex_airfoil(st.tip.clone(), &tn, false);
                    ta.file = p.tip_section().airfoil.file.clone();
                    p.root.airfoil = ra;
                    p.diff_root_tip = true;
                    p.tip.airfoil = ta;
                    app.changed();
                    st.status = tr("Saved to the current panel").into();
                }
            });
        });
        if open && keep {
            app.dlg.align = Some(st);
        }
    }

    fn about(app: &mut HotWingApp, ctx: &egui::Context) {
        if !app.dlg.about {
            return;
        }
        let mut open = true;
        let mut done = false;
        mwin(ctx, tr("About HotWing")).open(&mut open).show(ctx, |ui| {
            sheet(ui);
            ui.set_max_width(440.0);
            ui.label(RichText::new(trd(&format!("HotWing - version {}", crate::update::VERSION))).size(19.0).color(theme::modern().text));
            ui.add_space(4.0);
            ui.label(tr("Hot wire foam cutting: wing panels, shapes and blocks."));
            ui.label(tr("Wing designer for 4-axis hot-wire CNC foam cutters."));
            ui.label(tr("Cuts are sent to .cut scripts and 4-axis G-code, and can be watched on the virtual machine."));
            ui.add_space(4.0);
            ui.label(theme::muted(trd(&format!("Settings folder: {}", crate::config::config_dir().to_string_lossy()))).size(theme::SMALL_SIZE + 1.0));
            ui.add_space(8.0);
            ui.label(trd(&format!("Open-source software. Licence: {}", crate::i18n::LICENCE)));
            ui.label(crate::i18n::AUTHOR);
            ui.hyperlink_to(crate::i18n::AUTHOR_SITE, crate::i18n::AUTHOR_URL);
            bar(ui, |ui, right| if right {
                done = primary(ui, true, tr("   OK   ")).clicked();
            });
        });
        if !open || done {
            app.dlg.about = false;
        }
    }
}
