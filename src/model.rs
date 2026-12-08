//! Project data: wing panels, root/tip sections, spars, leading/trailing edge options.

use crate::profile::{interp, Airfoil, P};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum LeCut {
    None,
    Horizontal,
    X,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum TeCut {
    /// prolongation of the upper surface (fiberglass bagging)
    Upper,
    /// prolongation of the mean chord (wood bagging)
    Mean,
    /// prolongation of both upper and lower surfaces
    Both,
    /// horizontal
    Horizontal,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum SparKind {
    LowerSpar,
    UpperSpar,
    LowerSole,
    UpperSole,
    LowerRound,
    UpperRound,
    Rudder,
    Aileron,
}

impl SparKind {
    pub const ALL: [SparKind; 8] = [
        SparKind::LowerSpar,
        SparKind::UpperSpar,
        SparKind::LowerSole,
        SparKind::UpperSole,
        SparKind::LowerRound,
        SparKind::UpperRound,
        SparKind::Rudder,
        SparKind::Aileron,
    ];
    pub fn label(self) -> &'static str {
        match self {
            SparKind::LowerSpar => "Lower surface spar",
            SparKind::UpperSpar => "Upper surface spar",
            SparKind::LowerSole => "Lower surface sole",
            SparKind::UpperSole => "Upper surface sole",
            SparKind::LowerRound => "Lower round spar",
            SparKind::UpperRound => "Upper round spar",
            SparKind::Rudder => "Rudder articulation",
            SparKind::Aileron => "Aileron articulation",
        }
    }
    pub fn upper(self) -> bool {
        matches!(self, SparKind::UpperSpar | SparKind::UpperSole | SparKind::UpperRound | SparKind::Rudder)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Spar {
    pub active: bool,
    pub label: String,
    pub kind: SparKind,
    /// position of the spar middle: % of chord when `in_percent`, else mm from LE (root)
    pub in_percent: bool,
    pub position: f64,
    pub prop_width: bool,
    pub root_width: f64,
    pub tip_width: f64,
    pub prop_thickness: bool,
    pub root_thickness: f64,
    pub tip_thickness: f64,
    /// width at the tip identical to the root (width list of the spar dialog: 0 identical,
    /// 1 proportional, 2 independent)
    #[serde(default)]
    pub same_width: bool,
    /// thickness at the tip identical to the root
    #[serde(default)]
    pub same_thickness: bool,
    /// the tip has its own position (spar record byte +2)
    #[serde(default)]
    pub own_tip_position: bool,
    #[serde(default)]
    pub tip_position: f64,
}

impl Spar {
    /// Width at the tip for the given tip chord / root chord.
    pub fn width_at_tip(&self, ratio: f64) -> f64 {
        if self.prop_width {
            self.root_width * ratio
        } else if self.same_width {
            self.root_width
        } else {
            self.tip_width
        }
    }
    /// Width list of the spar dialog (spar +0xc, three state box 1125, 0x459b60):
    /// 0 tip as root, 1 proportional to the chord, 2 independent.
    pub fn width_mode(&self) -> u8 {
        if self.prop_width {
            1
        } else if self.same_width {
            0
        } else {
            2
        }
    }
    pub fn set_width_mode(&mut self, m: u8) {
        self.prop_width = m == 1;
        self.same_width = m == 0;
    }
    /// Thickness list (spar +0x10, three state box 1128, 0x459d30), same values.
    pub fn thickness_mode(&self) -> u8 {
        if self.prop_thickness {
            1
        } else if self.same_thickness {
            0
        } else {
            2
        }
    }
    pub fn set_thickness_mode(&mut self, m: u8) {
        self.prop_thickness = m == 1;
        self.same_thickness = m == 0;
    }
    /// What the spar dialog does to the tip values of an active spar before it stores them
    /// (0x459b60, 0x459d30): mode 0 copies the root value, mode 1 scales it by tip chord / root
    /// chord. The thickness is left alone for the soles.
    pub fn sync_tip(&mut self, root_chord: f64, tip_chord: f64) {
        if !self.active {
            return;
        }
        match self.width_mode() {
            0 => self.tip_width = self.root_width,
            1 => self.tip_width = self.root_width * tip_chord / root_chord,
            _ => {}
        }
        if !matches!(self.kind, SparKind::LowerSole | SparKind::UpperSole) {
            match self.thickness_mode() {
                0 => self.tip_thickness = self.root_thickness,
                1 => self.tip_thickness = self.root_thickness * tip_chord / root_chord,
                _ => {}
            }
        }
    }
    /// Box "Distance LE-middle spar in %" (1132, 0x459c70): both stored positions are converted.
    pub fn set_in_percent(&mut self, pct: bool, root_chord: f64, tip_chord: f64) {
        if pct == self.in_percent {
            return;
        }
        self.in_percent = pct;
        if pct {
            self.position = self.position * 100.0 / root_chord;
            self.tip_position = self.tip_position * 100.0 / tip_chord;
        } else {
            self.position = self.position * root_chord / 100.0;
            self.tip_position = self.tip_position * tip_chord / 100.0;
        }
    }
    /// Thickness at the tip for the given tip chord / root chord.
    pub fn thickness_at_tip(&self, ratio: f64) -> f64 {
        if self.prop_thickness {
            self.root_thickness * ratio
        } else if self.same_thickness {
            self.root_thickness
        } else {
            self.tip_thickness
        }
    }
}

impl Default for Spar {
    fn default() -> Self {
        Spar {
            active: false,
            label: "Inactive".into(),
            kind: SparKind::LowerSpar,
            in_percent: true,
            position: 50.0,
            prop_width: false,
            root_width: 5.0,
            tip_width: 5.0,
            prop_thickness: false,
            root_thickness: 3.0,
            tip_thickness: 3.0,
            same_width: false,
            same_thickness: false,
            own_tip_position: false,
            tip_position: 50.0,
        }
    }
}

/// Outline of a lightening hole.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum HoleShape {
    Round,
    /// oval with rounded ends, long along the chord
    Slot,
}

impl HoleShape {
    pub const ALL: [HoleShape; 2] = [HoleShape::Round, HoleShape::Slot];
    pub fn label(self) -> &'static str {
        match self {
            HoleShape::Round => "Round",
            HoleShape::Slot => "Slot",
        }
    }
}

/// A lightening hole: a closed cut inside the profile, reached by a slit from one surface.
/// The hole is centred on the mean line (half-way between the two surfaces) at `position`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Hole {
    pub active: bool,
    pub shape: HoleShape,
    /// the slit comes from the upper surface (else from the lower one)
    pub from_upper: bool,
    /// position of the hole centre in % of the chord, the same at root and tip
    pub position: f64,
    /// root diameter (round) or height (slot), mm
    pub root_height: f64,
    /// root length along the chord (slot only), mm
    pub root_length: f64,
    /// tip sizes = root sizes x tip chord / root chord
    pub prop_tip: bool,
    pub tip_height: f64,
    pub tip_length: f64,
    /// minimum wall (mm) to both surfaces, to the other holes and to the spars
    pub wall: f64,
}

impl Default for Hole {
    fn default() -> Self {
        Hole {
            active: true,
            shape: HoleShape::Round,
            from_upper: false,
            position: 35.0,
            root_height: 10.0,
            root_length: 20.0,
            prop_tip: true,
            tip_height: 10.0,
            tip_length: 20.0,
            wall: 3.0,
        }
    }
}

impl Hole {
    /// (length along the chord, height) in mm at the root or the tip for the given tip chord /
    /// root chord. A round hole, and a slot shorter than it is high, is as long as it is high.
    pub fn size(&self, tip: bool, ratio: f64) -> (f64, f64) {
        let (l, h) = if !tip {
            (self.root_length, self.root_height)
        } else if self.prop_tip {
            (self.root_length * ratio, self.root_height * ratio)
        } else {
            (self.tip_length, self.tip_height)
        };
        match self.shape {
            HoleShape::Round => (h, h),
            HoleShape::Slot => (l.max(h), h),
        }
    }
}

/// A hole placed in one section: the centre, half the straight part (0 for a round hole), the
/// radius of the ends and the point of the surface the slit starts from.
#[derive(Clone, Copy, Debug)]
pub struct HoleGeo {
    pub center: P,
    pub half: f64,
    pub r: f64,
    pub slit: P,
}

impl HoleGeo {
    /// The straight centre line of the hole (one point for a round hole).
    pub fn core(&self) -> (P, P) {
        ([self.center[0] - self.half, self.center[1]], [self.center[0] + self.half, self.center[1]])
    }
}

/// Closed outline of a hole with the centre `c`, half straight length `half` and end radius
/// `r`. It starts and ends at the top (`dir` = 1) or the bottom (`dir` = -1) of the hole, in
/// the middle. A round hole always has 37 points, a slot 40.
pub fn hole_outline(c: P, half: f64, r: f64, round: bool, dir: f64) -> Vec<P> {
    let at = |cx: f64, deg: f64| -> P {
        let (s, co) = deg.to_radians().sin_cos();
        [cx + r * s, c[1] + dir * r * co]
    };
    if round {
        (0..=36).map(|k| at(c[0], k as f64 * 10.0)).collect()
    } else {
        let mut v = vec![[c[0], c[1] + dir * r]];
        v.extend((0..=18).map(|k| at(c[0] + half, k as f64 * 10.0)));
        v.extend((18..=36).map(|k| at(c[0] - half, k as f64 * 10.0)));
        v.push([c[0], c[1] + dir * r]);
        v
    }
}

fn pt_seg(p: P, a: P, b: P) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 <= 1e-18 { 0.0 } else { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}

/// Shortest distance between two segments.
pub fn seg_seg(a1: P, a2: P, b1: P, b2: P) -> f64 {
    let cross = |o: P, p: P, q: P| (p[0] - o[0]) * (q[1] - o[1]) - (p[1] - o[1]) * (q[0] - o[0]);
    let (d1, d2) = (cross(b1, b2, a1), cross(b1, b2, a2));
    let (d3, d4) = (cross(a1, a2, b1), cross(a1, a2, b2));
    if d1 * d2 < 0.0 && d3 * d4 < 0.0 {
        return 0.0;
    }
    pt_seg(a1, b1, b2).min(pt_seg(a2, b1, b2)).min(pt_seg(b1, a1, a2)).min(pt_seg(b2, a1, a2))
}

/// Smallest distance between the outline of a placed hole and the profile outline (both
/// surfaces and the trailing edge between them). Negative or zero when they touch.
pub fn hole_clearance(ps: &PlacedSection, g: &HoleGeo) -> f64 {
    let (a, b) = g.core();
    let mut d = f64::MAX;
    for s in [&ps.cut_upper, &ps.cut_lower] {
        for w in s.windows(2) {
            d = d.min(seg_seg(w[0], w[1], a, b));
        }
    }
    if let (Some(u), Some(l)) = (ps.cut_upper.last(), ps.cut_lower.last()) {
        d = d.min(seg_seg(*u, *l, a, b));
    }
    d - g.r
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct XLe {
    pub alpha: f64,
    pub beta: f64,
    pub length: f64,
    pub h1: f64,
    pub h2: f64,
}

impl Default for XLe {
    fn default() -> Self {
        // heights 5 mm and angles 45 degrees: section constructor of the original (0x452440, 0x514de0, 0x512b40)
        XLe { alpha: 45.0, beta: 45.0, length: 10.0, h1: 5.0, h2: 5.0 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Section {
    pub airfoil: Airfoil,
    pub chord: f64,
    pub le_margin: f64,
    pub te_margin: f64,
    pub washout: f64,
    pub basic_height: f64,
    /// percent
    pub camber: f64,
    /// percent
    pub thickness: f64,
    pub skin: f64,
    pub xle: XLe,
}

impl Section {
    pub fn new(airfoil: Airfoil) -> Self {
        let (c, t) = airfoil.camber_thickness();
        Section {
            airfoil,
            chord: 150.0,
            le_margin: 0.0,
            te_margin: 0.0,
            washout: 0.0,
            basic_height: 25.0,
            camber: c * 100.0,
            thickness: t * 100.0,
            skin: 0.0,
            xle: XLe::default(),
        }
    }

    pub fn set_airfoil(&mut self, a: Airfoil) {
        let (c, t) = a.camber_thickness();
        self.airfoil = a;
        self.camber = c * 100.0;
        self.thickness = t * 100.0;
    }

    /// Normalised airfoil after camber / thickness changes (and smoothing).
    pub fn shaped(&self, smooth: bool) -> Airfoil {
        let (c, t) = self.airfoil.camber_thickness();
        let base = if smooth { self.airfoil.smoothed() } else { self.airfoil.clone() };
        if (c * 100.0 - self.camber).abs() < 1e-4 && (t * 100.0 - self.thickness).abs() < 1e-4 {
            base
        } else {
            base.with_camber_thickness(self.camber / 100.0, self.thickness / 100.0)
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Panel {
    pub foam_thickness: f64,
    pub span: f64,
    pub sweep: f64,
    pub wing_panel: bool,
    pub diff_root_tip: bool,
    pub skin: bool,
    pub dihedral_in_degree: bool,
    pub dihedral: f64,
    pub x_centered: bool,
    pub root: Section,
    pub tip: Section,
    pub le_cut: LeCut,
    pub te_cut: TeCut,
    pub smooth: bool,
    pub spars: Vec<Spar>,
    /// lightening holes; not written when there are none, so older files and files without
    /// holes stay as they were
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Hole>,
}

impl Default for Panel {
    fn default() -> Self {
        let s = Section::new(crate::profile::default_profile());
        Panel {
            foam_thickness: 50.0,
            span: 300.0,
            sweep: 0.0,
            wing_panel: true,
            diff_root_tip: false,
            skin: false,
            dihedral_in_degree: false,
            dihedral: 0.0,
            x_centered: false,
            root: s.clone(),
            tip: s,
            le_cut: LeCut::None,
            te_cut: TeCut::Mean, // panel +0x3a4 = 1 in the constructor (0x45255e)
            smooth: false,
            spars: (0..10).map(|_| Spar::default()).collect(),
            holes: Vec::new(),
        }
    }
}

/// Geometry of one section placed in its foam block (mm, block coordinates:
/// x from block front edge (leading edge side), y from the table).
#[derive(Clone, Debug, Default)]
pub struct PlacedSection {
    pub upper: Vec<P>,
    pub lower: Vec<P>,
    pub mean: Vec<P>,
    pub cut_upper: Vec<P>,
    pub cut_lower: Vec<P>,
    pub le: P,
    pub te: P,
    pub block_x: f64,
    pub block_y: f64,
    pub x_le: f64,
    pub chord: f64,
}

impl Panel {
    pub fn tip_section(&self) -> &Section {
        if self.diff_root_tip { &self.tip } else { &self.root }
    }

    /// Keep tip values in sync when root and tip are the same.
    pub fn sync(&mut self) {
        if !self.diff_root_tip {
            self.tip = self.root.clone();
        }
        if self.spars.len() < 10 {
            self.spars.resize(10, Spar::default());
        }
    }

    pub fn ratio(&self) -> f64 {
        self.tip_section().chord / self.root.chord.max(1e-9)
    }

    /// Tip LE offset (sweep) in x; with X centered, root and tip share their centre.
    pub fn tip_offset(&self) -> f64 {
        if self.x_centered {
            (self.root.chord - self.tip_section().chord) / 2.0
        } else {
            self.sweep
        }
    }

    /// Tip height offset due to dihedral (mm).
    pub fn dihedral_mm(&self) -> f64 {
        if self.dihedral_in_degree {
            self.span * self.dihedral.to_radians().tan()
        } else {
            self.dihedral
        }
    }

    /// Block front (wing coordinates, root LE = 0) and block length X.
    pub fn block_span_x(&self) -> (f64, f64) {
        let t = self.tip_section();
        let off = self.tip_offset();
        let front = (-self.root.le_margin).min(off - t.le_margin);
        let end = (self.root.chord + self.root.te_margin).max(off + t.chord + t.te_margin);
        (front, end - front)
    }

    pub fn block_x(&self) -> f64 {
        self.block_span_x().1
    }

    /// Place root (tip=false) or tip section in block coordinates.
    pub fn place(&self, tip: bool) -> PlacedSection {
        let s = if tip { self.tip_section() } else { &self.root };
        let off = if tip { self.tip_offset() } else { 0.0 };
        let (front, _) = self.block_span_x();
        let x_le = off - front;
        let y0 = s.basic_height + if tip { self.dihedral_mm() } else { 0.0 };
        let af = s.shaped(self.smooth);
        let c = s.chord;
        // washout turns the profile about its leading edge by -washout (0x44f720)
        let w = -s.washout.to_radians();
        let tf = |p: &P| -> P {
            let x = p[0] * c;
            let y = p[1] * c;
            let rx = x * w.cos() - y * w.sin();
            let ry = x * w.sin() + y * w.cos();
            [x_le + rx, y0 + ry]
        };
        let upper: Vec<P> = af.upper.iter().map(tf).collect();
        let lower: Vec<P> = af.lower.iter().map(tf).collect();
        let mean: Vec<P> = af.mean_line().iter().map(tf).collect();
        let skin = if self.skin { s.skin } else { 0.0 };
        let cut_upper = offset_polyline(&upper, -skin);
        let cut_lower = offset_polyline(&lower, skin);
        let le = upper.first().cloned().unwrap_or([x_le, y0]);
        let te = [
            0.5 * (upper.last().map(|p| p[0]).unwrap_or(0.0) + lower.last().map(|p| p[0]).unwrap_or(0.0)),
            0.5 * (upper.last().map(|p| p[1]).unwrap_or(0.0) + lower.last().map(|p| p[1]).unwrap_or(0.0)),
        ];
        PlacedSection {
            upper,
            lower,
            mean,
            cut_upper,
            cut_lower,
            le,
            te,
            block_x: self.block_x(),
            block_y: self.foam_thickness,
            x_le,
            chord: c,
        }
    }

    /// Area of the panel in dm².
    pub fn area_dm2(&self) -> f64 {
        0.5 * (self.root.chord + self.tip_section().chord) * self.span / 10000.0
    }

    /// A hole placed in the root (tip=false) or tip section `ps` (from `place`): centred on the
    /// mean line at its position, the slit point on the surface it is reached from.
    pub fn hole_geo(&self, ps: &PlacedSection, h: &Hole, tip: bool) -> HoleGeo {
        let (len, ht) = h.size(tip, self.ratio());
        let x = ps.x_le + h.position / 100.0 * ps.chord;
        let (yu, yl) = (interp(&ps.cut_upper, x), interp(&ps.cut_lower, x));
        HoleGeo { center: [x, (yu + yl) / 2.0], half: ((len - ht) / 2.0).max(0.0), r: ht / 2.0, slit: [x, if h.from_upper { yu } else { yl }] }
    }

    /// Why an active hole cannot be cut, for every such hole: (index in `holes`, English reason).
    /// Checked at the root and at the tip: the position, the size, the wall to both surfaces,
    /// to the other active holes and to the active spars.
    pub fn hole_problems(&self) -> Vec<(usize, &'static str)> {
        let mut out = Vec::new();
        if self.holes.iter().all(|h| !h.active) {
            return out;
        }
        if !self.wing_panel {
            for (i, h) in self.holes.iter().enumerate() {
                if h.active {
                    out.push((i, "holes are only cut in a wing panel"));
                }
            }
            return out;
        }
        let ps = [self.place(false), self.place(true)];
        let ratio = self.ratio();
        let geo: Vec<[HoleGeo; 2]> = self.holes.iter().map(|h| [self.hole_geo(&ps[0], h, false), self.hole_geo(&ps[1], h, true)]).collect();
        for (i, h) in self.holes.iter().enumerate() {
            if !h.active {
                continue;
            }
            let why = (|| {
                if !(h.position > 0.0 && h.position < 100.0) {
                    return Some("position outside the chord");
                }
                for s in 0..2 {
                    let (l, ht) = h.size(s == 1, ratio);
                    if !(ht > 0.0 && l > 0.0) {
                        return Some("size must be above zero");
                    }
                }
                for s in 0..2 {
                    let g = &geo[i][s];
                    let x = g.center[0];
                    if interp(&ps[s].cut_upper, x) <= interp(&ps[s].cut_lower, x) || hole_clearance(&ps[s], g) < h.wall - 1e-9 {
                        return Some("closer to a surface than the minimum wall");
                    }
                }
                for (j, o) in self.holes.iter().enumerate() {
                    if j == i || !o.active {
                        continue;
                    }
                    for s in 0..2 {
                        let (a, b) = (&geo[i][s], &geo[j][s]);
                        let ((a1, a2), (b1, b2)) = (a.core(), b.core());
                        if seg_seg(a1, a2, b1, b2) - a.r - b.r < h.wall.max(o.wall) - 1e-9 {
                            return Some("closer to another hole than the minimum wall");
                        }
                    }
                }
                for s in 0..2 {
                    if self.hole_hits_spar(&ps[s], h, &geo[i][s], s == 1) {
                        return Some("overlaps a spar");
                    }
                }
                None
            })();
            if let Some(w) = why {
                out.push((i, w));
            }
        }
        out
    }

    /// The hole (with its wall) reaches into the slot of an active spar, or its slit goes
    /// through one.
    fn hole_hits_spar(&self, ps: &PlacedSection, h: &Hole, g: &HoleGeo, tip: bool) -> bool {
        let ratio = self.ratio();
        let (hx0, hx1) = (g.center[0] - g.half - g.r - h.wall, g.center[0] + g.half + g.r + h.wall);
        for sp in self.spars.iter().filter(|s| s.active) {
            let (w, e) = if tip { (sp.width_at_tip(ratio), sp.thickness_at_tip(ratio)) } else { (sp.root_width, sp.root_thickness) };
            let pct = if sp.in_percent { sp.position } else { sp.position / self.root.chord.max(1e-9) * 100.0 };
            let xs = ps.x_le + pct / 100.0 * ps.chord;
            let (x0, x1) = match sp.kind {
                SparKind::Rudder => (ps.x_le + e - w / 2.0, ps.x_le + e + w / 2.0),
                SparKind::Aileron => (xs, xs + w),
                _ => (xs - w / 2.0, xs + w / 2.0),
            };
            if hx1 < x0 || hx0 > x1 {
                continue;
            }
            if sp.kind == SparKind::Rudder {
                return true;
            }
            let upper = sp.kind.upper();
            let depth = match sp.kind {
                SparKind::LowerRound | SparKind::UpperRound => e + w,
                _ => e,
            };
            let hit = if upper {
                g.center[1] + g.r + h.wall > interp(&ps.cut_upper, xs) - depth
            } else {
                g.center[1] - g.r - h.wall < interp(&ps.cut_lower, xs) + depth
            };
            let slit = upper == h.from_upper && g.center[0] >= x0 && g.center[0] <= x1;
            if hit || slit {
                return true;
            }
        }
        false
    }
}

/// Offset a polyline (ordered LE -> TE) by `d` along its left normal. For the upper surface
/// (LE->TE, going right) the left normal points up; a negative value moves inside.
pub fn offset_polyline(p: &[P], d: f64) -> Vec<P> {
    if d.abs() < 1e-12 || p.len() < 2 {
        return p.to_vec();
    }
    let n = p.len();
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let a = if i == 0 { p[0] } else { p[i - 1] };
        let b = if i + 1 == n { p[n - 1] } else { p[i + 1] };
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let l = (dx * dx + dy * dy).sqrt().max(1e-12);
        out.push([p[i][0] - dy / l * d, p[i][1] + dx / l * d]);
    }
    out
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Project {
    pub panels: Vec<Panel>,
    pub current: usize,
    pub comments: String,
    #[serde(default)]
    pub foam: String,
}

impl Default for Project {
    fn default() -> Self {
        Project { panels: vec![Panel::default()], current: 0, comments: String::new(), foam: String::new() }
    }
}

impl Project {
    pub fn panel(&self) -> &Panel {
        &self.panels[self.current.min(self.panels.len() - 1)]
    }
    pub fn panel_mut(&mut self) -> &mut Panel {
        let i = self.current.min(self.panels.len() - 1);
        &mut self.panels[i]
    }

    /// Panel n+1's root takes the tip characteristics of panel n (alignment).
    pub fn align(&mut self) {
        for i in 1..self.panels.len() {
            let prev_tip = self.panels[i - 1].tip_section().clone();
            let p = &mut self.panels[i];
            let xle = p.root.xle.clone();
            p.root = prev_tip;
            p.root.xle = xle;
            if !p.diff_root_tip {
                p.diff_root_tip = true;
            }
        }
    }

    /// Align panel basic heights so that upper / lower / middle line up.
    pub fn align_surfaces(&mut self, mode: u8) {
        for p in self.panels.iter_mut() {
            let hmax = p.foam_thickness;
            for tip in [false, true] {
                let s = if tip { &mut p.tip } else { &mut p.root };
                let af = s.shaped(false);
                let (top, bot) = extremes(&af);
                let c = s.chord;
                s.basic_height = match mode {
                    0 => hmax - top * c,                   // upper surface at block top
                    1 => -bot * c,                         // lower surface on the table
                    _ => hmax / 2.0 - (top + bot) / 2.0 * c, // centred
                };
                s.basic_height = (s.basic_height * 1000.0).round() / 1000.0;
            }
            if !p.diff_root_tip {
                p.tip = p.root.clone();
            }
        }
    }

    pub fn split_current(&mut self, percent: f64) {
        let i = self.current;
        let p = self.panels[i].clone();
        let f = (percent / 100.0).clamp(0.01, 0.99);
        let mut a = p.clone();
        let mut b = p.clone();
        let lerp = |x: f64, y: f64| x + (y - x) * f;
        let t = p.tip_section().clone();
        let mut mid = p.root.clone();
        mid.chord = lerp(p.root.chord, t.chord);
        mid.le_margin = lerp(p.root.le_margin, t.le_margin);
        mid.te_margin = lerp(p.root.te_margin, t.te_margin);
        mid.washout = lerp(p.root.washout, t.washout);
        mid.basic_height = lerp(p.root.basic_height, t.basic_height);
        mid.camber = lerp(p.root.camber, t.camber);
        mid.thickness = lerp(p.root.thickness, t.thickness);
        if f > 0.5 {
            mid.airfoil = t.airfoil.clone();
        }
        a.span = p.span * f;
        a.sweep = p.sweep * f;
        a.dihedral = if p.dihedral_in_degree { p.dihedral } else { p.dihedral * f };
        a.diff_root_tip = true;
        a.tip = mid.clone();
        b.span = p.span * (1.0 - f);
        b.sweep = p.sweep * (1.0 - f);
        b.dihedral = if p.dihedral_in_degree { p.dihedral } else { p.dihedral * (1.0 - f) };
        b.diff_root_tip = true;
        b.root = mid;
        b.tip = t;
        self.panels[i] = a;
        self.panels.insert(i + 1, b);
    }

    pub fn total_span(&self) -> f64 {
        self.panels.iter().map(|p| p.span).sum()
    }
    pub fn total_area(&self) -> f64 {
        self.panels.iter().map(|p| p.area_dm2()).sum()
    }
}

pub fn extremes(af: &Airfoil) -> (f64, f64) {
    let top = af.upper.iter().map(|p| p[1]).fold(f64::MIN, f64::max);
    let bot = af.lower.iter().map(|p| p[1]).fold(f64::MAX, f64::min);
    (top, bot)
}

/// Values of the dialog "Ellipsoidal wing design" (dialog 244, DDX 0x424e40): half-span
/// (1033, +0x310), root chord (1178, +0x300), tip chord (1179, +0x308) and symmetry in % (1180,
/// +0x318). The ellipse is two quarter ellipses on the same span axis: the front one with the
/// half axis `symmetry` % of the root chord, the rear one with the rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ellipse {
    pub half_span: f64,
    pub root_chord: f64,
    pub tip_chord: f64,
    pub symmetry: f64,
}

/// Result of the panel calculation 0x4257e0. Index 1 is the panel at the tip; the arrays have
/// the 12 places of the original ones.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EllipseCalc {
    /// number of panels with a length above 0 (+0x1f8, shown in 1182)
    pub n: usize,
    /// panel length (+0x78)
    pub l: [f64; 12],
    /// chord at the root side of the panel (+0xd8); `a[0]` = tip chord
    pub a: [f64; 12],
    /// chord at the tip side of the panel (+0x138)
    pub b: [f64; 12],
    /// sweep back (+0x198)
    pub s: [f64; 12],
    /// front edge: distance of the outer panel end from the wing centre and its height (+0x440, +0x4a0)
    pub z: [f64; 12],
    pub y: [f64; 12],
    /// front edge: point where the panel edge touches the ellipse (+0x5c0, +0x620)
    pub p: [f64; 12],
    pub q: [f64; 12],
    /// the same for the rear edge (+0x740, +0x7a0, +0x680, +0x6e0)
    pub zr: [f64; 12],
    pub yr: [f64; 12],
    pub pr: [f64; 12],
    pub qr: [f64; 12],
}

impl Ellipse {
    /// Size of the panel table (+0x8c0, set in 0x4254a0).
    pub const MAX_PANELS: usize = 10;

    /// Values of the dialog when it opens (0x467040): the current panel gives half-span, root and
    /// tip chord; the symmetry comes from its sweep.
    pub fn from_panel(p: &Panel) -> Ellipse {
        let (root, tip) = (p.root.chord, p.tip_section().chord);
        let mut sym = 0.0;
        if p.sweep > 0.0 && p.sweep < root - tip {
            sym = p.sweep / (root - tip) * 100.0;
        }
        if p.sweep <= 0.0 {
            sym = 0.0;
        }
        if root - tip <= p.sweep {
            sym = 100.0;
        }
        Ellipse { half_span: p.span, root_chord: root, tip_chord: tip, symmetry: sym }
    }

    /// Test at the head of 0x4257e0; nothing is calculated when it fails.
    pub fn valid(&self) -> bool {
        (1.0..=20000.0).contains(&self.half_span)
            && (1.0..=5000.0).contains(&self.tip_chord)
            && (1.0..=5000.0).contains(&self.root_chord)
            && (0.0..=100.0).contains(&self.symmetry)
    }

    fn front(&self) -> f64 {
        self.symmetry * self.root_chord / 100.0
    }
    fn rear(&self) -> f64 {
        (100.0 - self.symmetry) * self.root_chord / 100.0
    }

    /// Field "Length/Av. cord" (1181, +0x250).
    pub fn length_ratio(&self) -> f64 {
        2.546 * self.half_span / self.root_chord
    }

    /// Surface of the half ellipse in dm2 (1184, 0x4281d0).
    pub fn ellipse_area_dm2(&self) -> f64 {
        let q = |a: f64| 3.1415926535 * self.half_span * a / 4.0;
        (q(self.front()) + q(self.rear())) / 10000.0
    }

    /// Height of the front panel edge `j` at the distance `x` from the centre (0x426030).
    pub fn front_at(&self, c: &EllipseCalc, j: usize, x: f64) -> f64 {
        if c.q[j] == 0.0 || self.symmetry <= 0.0 {
            return 0.0;
        }
        let (a, b) = (self.front(), self.half_span);
        (1.0 - x * c.p[j] / (b * b)) * (a * a / c.q[j])
    }
    /// Height of the rear panel edge `j` at `x`, negative behind the axis (0x4260e0).
    pub fn rear_at(&self, c: &EllipseCalc, j: usize, x: f64) -> f64 {
        if c.qr[j] == 0.0 || self.symmetry >= 100.0 {
            return 0.0;
        }
        let (a, b) = (self.rear(), self.half_span);
        (1.0 - x * c.pr[j] / (b * b)) * (a * a / c.qr[j])
    }

    /// Tangent from the outer end of panel `i` to the front quarter ellipse (0x426190).
    fn touch_front(&self, c: &mut EllipseCalc, i: usize) {
        let (a, b, z, y) = (self.front(), self.half_span, c.z[i], c.y[i]);
        if a * z == 0.0 {
            c.p[i] = 0.0;
            c.q[i] = 0.0;
            return;
        }
        let k = -1.0 - (y * y * (b * b)) / (a * a * z * z);
        let m = b * b * 2.0 * y / (z * z);
        let n = (1.0 - b * b / (z * z)) * (a * a);
        let d = m * m - 4.0 * k * n;
        if d >= 0.0 {
            c.q[i] = (-m - d.sqrt()) / (2.0 * k);
        }
        c.p[i] = (1.0 - y * c.q[i] / (a * a)) * (b * b / z);
    }
    /// The same for the rear quarter ellipse (0x4263e0).
    fn touch_rear(&self, c: &mut EllipseCalc, i: usize) {
        let (a, b, z, y) = (self.rear(), self.half_span, c.zr[i], c.yr[i]);
        if a == 0.0 || z == 0.0 {
            c.pr[i] = 0.0;
            c.qr[i] = 0.0;
            return;
        }
        let k = -1.0 - (y * y * (b * b)) / (z * z * (a * a));
        let m = b * b * 2.0 * y / (z * z);
        let n = (1.0 - b * b / (z * z)) * (a * a);
        let d = m * m - 4.0 * k * n;
        if d >= 0.0 {
            c.qr[i] = -(m - d.sqrt()) / (2.0 * k);
        }
        c.pr[i] = (1.0 - y * c.qr[i] / (a * a)) * (b * b / z);
    }

    /// Length of panel `i` (0x4267d0 with 0x426650).
    fn length(&self, c: &EllipseCalc, i: usize) -> f64 {
        let (a1, a2, b) = (self.front(), self.rear(), self.half_span);
        // 0x426650: up to where the higher of the two edges reaches the root chord
        let xf = if c.p[i] == 0.0 || a1 - c.q[i] <= 0.05 { 0.0 } else { (1.0 - c.q[i] / a1) * (b * b / c.p[i]) };
        let xr = if c.pr[i] == 0.0 || a2 + c.qr[i] <= 0.05 { 0.0 } else { (1.0 + c.qr[i] / a2) * (b * b / c.pr[i]) };
        let mut reach = b - if xf <= xr { xr } else { xf };
        for k in (2..=i).rev() {
            reach -= c.l[k - 1];
        }
        // twice the distance to the point of contact, at most what is left of the half-span
        let twice = |touch: f64| -> f64 {
            let mut v = (b - touch) * 2.0;
            let mut left = b;
            for k in (2..=i).rev() {
                v -= 2.0 * c.l[k - 1];
                left -= c.l[k - 1];
            }
            if left <= v { left } else { v }
        };
        let front = if self.symmetry <= 0.0 { 0.0 } else { twice(c.p[i]) };
        // The rear value `twice(c.pr[i])` (0 at 100 %) replaces the front one at 0x426952 when the
        // dialog member +0x418 is below +0x420 and the symmetry is below 100. No code of the
        // program writes these two members, so the front value is used here.
        let mut len = reach;
        if front < len {
            len = front;
        }
        if len < 0.0 { 0.0 } else { len }
    }

    /// The panel calculation (0x4257e0). `c` keeps the values of the call before, as the dialog
    /// object does: a point of contact that cannot be solved keeps its old height.
    pub fn compute(&self, c: &mut EllipseCalc) {
        let b = self.half_span;
        for i in 1..=Self::MAX_PANELS {
            // 0x425e90, 0x425f60: outer end of the panel on the edge of the panel before
            let mut z = b;
            for k in (2..=i).rev() {
                z -= c.l[k - 1];
            }
            c.z[i] = z;
            c.zr[i] = z;
            if i == 1 {
                c.y[1] = self.symmetry * self.tip_chord / 100.0;
                c.yr[1] = -((100.0 - self.symmetry) * self.tip_chord / 100.0);
            } else {
                c.y[i] = self.front_at(c, i - 1, z);
                c.yr[i] = self.rear_at(c, i - 1, z);
            }
            self.touch_front(c, i);
            self.touch_rear(c, i);
            c.l[i] = self.length(c, i);
        }
        let n = (1..=Self::MAX_PANELS).filter(|&i| c.l[i] > 0.0).count();
        c.n = n;
        // chords 0x426f90
        c.a[0] = self.tip_chord;
        c.a[n] = self.front_at(c, n, 0.0) - self.rear_at(c, n, 0.0);
        for k in 1..=n {
            if k < n {
                c.a[k] = c.y[k + 1] - c.yr[k + 1];
            }
            c.b[k] = c.a[k - 1];
        }
        // sweep 0x427690, 0x427760
        for k in 1..=n {
            let mut x = b;
            for j in (2..=k).rev() {
                x -= c.l[j];
            }
            let v = self.front_at(c, k, x) - self.front_at(c, k, x + c.l[k]);
            c.s[k] = if v < 0.0 { 0.0 } else { v };
        }
    }
}

impl EllipseCalc {
    /// Panel of the table column `t` (1 = "T1" at the root): root chord, tip chord, length, sweep
    /// (0x4269d0); zeros for a column without panel.
    pub fn column(&self, t: usize) -> [f64; 4] {
        if t == 0 || t > self.n {
            return [0.0; 4];
        }
        let i = self.n + 1 - t;
        [self.a[i], self.b[i], self.l[i], self.s[i]]
    }
    /// Column "Half-wing": sum of the lengths and of the sweeps (0x428130).
    pub fn totals(&self) -> (f64, f64) {
        let mut t = (0.0, 0.0);
        for i in 1..=Ellipse::MAX_PANELS {
            if self.l[i] > 0.0 {
                t.0 += self.l[i];
                t.1 += self.s[i];
            }
        }
        t
    }
    /// Surface of the panels of the half wing in dm2 (1185, 0x428290).
    pub fn panels_area_dm2(&self) -> f64 {
        let mut v = 0.0;
        for i in 1..=Ellipse::MAX_PANELS {
            if self.l[i] > 0.0 {
                v += (self.a[i] + self.b[i]) * self.l[i] / 2.0;
            }
        }
        v / 10000.0
    }
}

impl Project {
    /// OK of the ellipse dialog (0x467040): one copy of the current panel per calculated panel is
    /// put behind it, from the root to the tip; then the current panel is deleted (0x4666d0) and
    /// the panels and margins are aligned (0x466b60).
    pub fn apply_ellipse(&mut self, c: &EllipseCalc) {
        let orig = self.current.min(self.panels.len() - 1);
        let mut cur = orig;
        for k in 0..c.n {
            let i = c.n - k;
            let mut p = self.panels[cur].clone();
            p.wing_panel = true;
            p.span = c.l[i].trunc();
            p.root.chord = c.a[i];
            p.diff_root_tip = !(c.s[i] == 0.0 && c.b[i] == c.a[i]);
            p.sweep = c.s[i];
            p.tip.chord = c.b[i];
            if !p.diff_root_tip {
                // 0x463010: the tip section follows the root
                p.tip = p.root.clone();
            }
            self.panels.insert(cur + 1, p);
            cur += 1;
        }
        // 0x4666d0: not when it is the only panel
        if self.panels.len() != 1 {
            self.panels.remove(orig);
            self.current = orig.saturating_sub(1);
        }
        // 0x466b60 (a panel with the same root and tip keeps its tip section equal to the root)
        for p in self.panels.iter_mut() {
            p.sync();
        }
        for i in 1..self.panels.len() {
            self.panels[i].root = self.panels[i - 1].tip.clone();
        }
        for i in 0..self.panels.len() {
            let p = &mut self.panels[i];
            let k = p.tip.chord / p.root.chord;
            p.tip.le_margin = if p.root.le_margin <= 0.0 { p.root.le_margin } else { p.root.le_margin * k };
            p.tip.te_margin = if p.root.te_margin <= 0.0 { p.root.te_margin } else { p.root.te_margin * k };
            if i != 0 {
                let (le, te) = (self.panels[i - 1].tip.le_margin, self.panels[i - 1].tip.te_margin);
                self.panels[i].root.le_margin = le;
                self.panels[i].root.te_margin = te;
            }
        }
    }
}

/// y of the upper (or lower) surface at block x for a placed section.
pub fn surface_y(s: &[P], x: f64) -> f64 {
    interp(s, x)
}
