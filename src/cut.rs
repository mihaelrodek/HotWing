//! Cut planning: wire paths for panels and simple shapes, projection on the four axes,
//! timing, speed limits, .cut scripts (with optional step details) and G-code.
//!
//! The panel cut follows the original GMFC PRO 3.0.87 (`GMFC.exe`); the addresses in the
//! comments are the functions of the original the rule was read from.

use crate::config::{Axis, Foam, Table};
use crate::model::{hole_outline, HoleShape, LeCut, Panel, SparKind, TeCut};
use crate::profile::P;

#[derive(Clone, Debug, PartialEq)]
pub enum Seg {
    Comment(String),
    Heat(u32),
    Pause,
    Foam(String),
    Table(String),
    /// time from the previous position (s), then XG YG XD YD (mm)
    Move { t: f64, xg: f64, yg: f64, xd: f64, yd: f64 },
}

#[derive(Clone, Debug, Default)]
pub struct Trajectory {
    pub segs: Vec<Seg>,
}

impl Trajectory {
    pub fn total_time(&self) -> f64 {
        self.segs.iter().map(|s| if let Seg::Move { t, .. } = s { *t } else { 0.0 }).sum()
    }
    /// Positions (xg, yg, xd, yd) along the trajectory, starting at zero.
    pub fn positions(&self) -> Vec<[f64; 4]> {
        let mut v = vec![[0.0; 4]];
        for s in &self.segs {
            if let Seg::Move { xg, yg, xd, yd, .. } = s {
                v.push([*xg, *yg, *xd, *yd]);
            }
        }
        v
    }
    pub fn bounds(&self) -> ([f64; 2], [f64; 2]) {
        let mut lo = [0.0f64, 0.0f64];
        let mut hi = [1.0f64, 1.0f64];
        for p in self.positions() {
            lo[0] = lo[0].min(p[0]).min(p[2]);
            lo[1] = lo[1].min(p[1]).min(p[3]);
            hi[0] = hi[0].max(p[0]).max(p[2]);
            hi[1] = hi[1].max(p[1]).max(p[3]);
        }
        (lo, hi)
    }
}

pub fn fmt_time(s: f64) -> String {
    let s = s.round() as i64;
    if s >= 60 {
        format!("{} min {} {}", s / 60, s % 60, crate::i18n::tr("sec"))
    } else {
        format!("{} {}", s, crate::i18n::tr("sec"))
    }
}

/// Block trimming, radio group 1041 of the panel cut dialog (0x411c90): 0 none, 1 before,
/// 2 while, 3 after, 4 only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trimming {
    None,
    Before,
    While,
    After,
    Only,
    /// value 5 of doc +0xb8: no list entry of the cut dialog gives it, only a project file.
    /// Spar pass 0x43b0b0 alone (0x43f510).
    SparsOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeedChoice {
    /// computed maximum (computed heat) / measured calibration speed (fixed heat)
    Auto,
    User,
}

#[derive(Clone, Debug)]
pub struct CutOptions {
    pub right_wing: bool,
    pub top_first: bool,
    /// "Profile": both surfaces are moved outside by half a kerf
    pub kerf_profile: bool,
    /// "Ref. Lower Surface": the whole profile is lifted by half a kerf (a full kerf with "Profile")
    pub kerf_lower_ref: bool,
    pub trimming: Trimming,
    pub clearance: f64,
    pub centered: bool,
    pub root_axis_offset: f64,
    pub offset_x0: f64,
    pub wedge_y0: f64,
    pub margin_outside: f64,
    pub intermediate: bool,
    pub intermediate_z: f64,
    pub intermediate_root_part: bool,
    pub speed: SpeedChoice,
    pub user_speed: f64,
    pub repeat: usize,
    pub intertwined: bool,
    pub separation: bool,
    /// "Accelerated Positioning"
    pub raise_at_max: bool,
    /// "Cutting with acceleration": the speed limit uses the step time with acceleration
    pub cut_accel: bool,
}

impl Default for CutOptions {
    fn default() -> Self {
        CutOptions {
            right_wing: true,
            top_first: true,
            kerf_profile: true,
            kerf_lower_ref: true,
            trimming: Trimming::None,
            clearance: 70.0,
            centered: true,
            root_axis_offset: 0.0,
            offset_x0: 20.0,
            wedge_y0: 0.0,
            margin_outside: 20.0,
            intermediate: false,
            intermediate_z: 250.0,
            intermediate_root_part: true,
            speed: SpeedChoice::Auto,
            user_speed: 2.0,
            repeat: 1,
            intertwined: false,
            separation: false,
            raise_at_max: true,
            cut_accel: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CutResult {
    pub traj: Trajectory,
    pub errors: Vec<String>,
    pub info: Vec<String>,
    pub speed: f64,
    pub heat: f64,
    pub root_kerf: f64,
    pub tip_kerf: f64,
    pub time: f64,
    pub limit_label: String,
    /// root and tip wire paths of one core (block coordinates) for the panel views
    pub root_path: Vec<P>,
    pub tip_path: Vec<P>,
}

fn dist(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

// ---------------------------------------------------------------- foam rules

/// Half kerf at root speed `v` for a part that moves at `v * ratio` (0x45dfb0).
pub fn half_kerf(foam: &Foam, v: f64, ratio: f64) -> f64 {
    let (k, k2) = (foam.kerf, foam.kerf_half);
    let h = if foam.computed_heat {
        k / 2.0 + (ratio - 1.0) * (k - k2)
    } else {
        let s = foam.vmax.max(1e-9);
        ((v * ratio - s) * 2.0 * (k - k2) / s + k) / 2.0
    };
    h.max(0.0)
}

/// Wire heat in % for root speed `v` (0x45e2c0): the fixed value, or the whole part of the
/// line through (Vmin, Hmin) and (Vmax, Hmax).
pub fn heat_for(foam: &Foam, v: f64) -> f64 {
    if foam.computed_heat {
        foam.heat_at(v).trunc()
    } else {
        foam.heat_max as f64
    }
}

// ---------------------------------------------------------------- move engine

/// How the time of a move is found (third argument of 0x432bf0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveMode {
    /// path length at the first block side / speed
    First,
    /// path length at the second block side / speed
    Second,
    /// longest of the two block sides / speed
    MaxSide,
    /// longest of the two axis paths / speed
    MaxAxis,
    /// free move at the highest axis speed, with the acceleration ramp
    Rapid,
}

const DWELL_MS: f64 = 4000.0; // 0x5176b0
const TE_RUN: f64 = 2.0; // 0x5127c0
const LE_RUN: f64 = 5.0; // 0x514de0

const L_START: &str = "Move to block start"; // 10013
const L_LOWER: &str = "Lower surface cut"; // 10014
const L_UPPER: &str = "Upper surface cut"; // 10015
const L_TE_OUT: &str = "Cut of trailing edge prolongation (output)"; // 10016
const L_TE_IN: &str = "Cut of trailing edge prolongation (input)"; // 10017
const L_RETURN: &str = "Return to the initial position"; // 10018
const L_DOWN: &str = "Down vertical cut"; // 10019
const L_LE_MARGIN: &str = "Move to leading edge margin"; // 10020
const L_LE: &str = "Leading edge cut"; // 10022
const L_LE_SHAPE: &str = "Block shaping at leading edge"; // 10025
const L_UP: &str = "Up vertical cut"; // 10028
const L_TEMPO: &str = "Tempo";

/// Point transform of the current core (0x4391f0).
#[derive(Clone, Copy, Debug, Default)]
struct Tf {
    x0: f64,
    yoff: f64,
    flip: bool,
    thick: f64,
    mirror: bool,
}

/// Builds the records of a cut the way the original does (0x432bf0, 0x435230, 0x435ee0).
pub struct Engine<'a> {
    table: &'a Table,
    /// distance of the block from the left axis and its length along the wire
    zoff: f64,
    span: f64,
    /// root at the second block side (left wing xor reversed table)
    swap: bool,
    v: f64,
    accel: bool,
    measure: bool,
    pub segs: Vec<Seg>,
    cmd: [f64; 4],
    act: [f64; 4],
    pa: P,
    pb: P,
    tf: Tf,
    block_len: f64,
    /// lowest speed limit found by the measuring pass and the label of that move
    pub vmin: f64,
    pub vlabel: String,
    pub errors: Vec<String>,
    rec: bool,
    rec_x: f64,
    root_path: Vec<P>,
    tip_path: Vec<P>,
}

impl<'a> Engine<'a> {
    pub fn new(table: &'a Table, zoff: f64, span: f64, v: f64) -> Self {
        Engine {
            table,
            zoff,
            span,
            swap: false,
            v,
            accel: false,
            measure: false,
            segs: Vec::new(),
            cmd: [0.0; 4],
            act: [0.0; 4],
            pa: [0.0; 2],
            pb: [0.0; 2],
            tf: Tf::default(),
            block_len: 0.0,
            vmin: 100.0, // 0x5127b8, set by 0x436b10
            vlabel: String::new(),
            errors: Vec::new(),
            rec: false,
            rec_x: 0.0,
            root_path: Vec::new(),
            tip_path: Vec::new(),
        }
    }

    fn axis(&self, i: usize) -> &Axis {
        if i % 2 == 0 { &self.table.x } else { &self.table.y }
    }

    /// One move; `a` is the point at the first block side, `b` at the second (0x432bf0).
    pub fn add_move(&mut self, mode: MoveMode, a: P, b: P, label: &str) {
        let e = self.table.wire_distance;
        let mut z = self.zoff;
        if self.table.reverse_layout {
            z = e - z - self.span;
        }
        let span = if self.span.abs() < 1e-12 { 1e-12 } else { self.span };
        let kx = (b[0] - a[0]) / span;
        let ky = (b[1] - a[1]) / span;
        let tgt = [a[0] - kx * z, a[1] - ky * z, a[0] + kx * (e - z), a[1] + ky * (e - z)];
        let (la, lb) = (dist(self.pa, a), dist(self.pb, b));
        let ll = (tgt[0] - self.cmd[0]).hypot(tgt[1] - self.cmd[1]);
        let lr = (tgt[2] - self.cmd[2]).hypot(tgt[3] - self.cmd[3]);
        // whole steps, the rest is carried to the next move (0x435230)
        let mut n = [0i64; 4];
        for i in 0..4 {
            let ax = self.axis(i);
            n[i] = ((tgt[i] - self.act[i]) / ax.thread * ax.steps_per_rev as f64).trunc() as i64;
        }
        let len = match mode {
            MoveMode::First => la,
            MoveMode::Second => lb,
            MoveMode::MaxSide => la.max(lb),
            MoveMode::MaxAxis | MoveMode::Rapid => ll.max(lr),
        };
        if self.measure {
            // shortest time the axes allow for this move, from whole steps
            let mut tmin = 0.0f64;
            for i in 0..4 {
                let ax = self.axis(i);
                let per = if self.accel || mode == MoveMode::Rapid { ax.min_time_acc } else { ax.min_time };
                tmin = tmin.max(n[i].abs() as f64 * per);
            }
            tmin /= 1000.0;
            if tmin > 0.0 && len > 0.0 {
                let v = len / tmin;
                if v < self.vmin {
                    self.vmin = v;
                    self.vlabel = label.to_string();
                }
            }
        }
        let t = if mode == MoveMode::Rapid {
            let mut ms = 0.0f64;
            for i in 0..4 {
                let ax = self.axis(i);
                let k = n[i].abs() as f64;
                let acc = ax.acc_steps as f64;
                let m = if k > 2.0 * acc { acc * ax.min_time + (k - acc + 3.0) * ax.min_time_acc } else { k * ax.min_time };
                ms = ms.max(m);
            }
            ms / 1000.0
        } else {
            len / self.v.max(1e-9)
        };
        if t != 0.0 && !self.measure && self.errors.is_empty() {
            for i in 0..4 {
                if n[i] == 0 {
                    continue;
                }
                let ax = self.axis(i);
                let period = t * 1000.0 / n[i].abs() as f64;
                if period + 0.001 < ax.min_time_acc {
                    // 10010
                    let speed = ax.thread / (ax.steps_per_rev as f64 * (t / n[i].abs() as f64));
                    self.errors.push(format!("Speed above step motor limit on axis : {:.2} mm/s", speed));
                    break;
                }
            }
        }
        for i in 0..4 {
            let ax = self.axis(i);
            self.act[i] += n[i] as f64 * ax.thread / ax.steps_per_rev as f64;
        }
        self.cmd = tgt;
        self.pa = a;
        self.pb = b;
        self.segs.push(Seg::Comment(label.to_string()));
        self.segs.push(Seg::Move { t, xg: tgt[0], yg: tgt[1], xd: tgt[2], yd: tgt[3] });
    }

    /// Wait without moving (0x435ee0).
    pub fn tempo(&mut self, ms: f64) {
        let c = self.cmd;
        self.segs.push(Seg::Comment(L_TEMPO.to_string()));
        self.segs.push(Seg::Move { t: ms / 1000.0, xg: c[0], yg: c[1], xd: c[2], yd: c[3] });
    }

    fn set_tf(&mut self, x0: f64, yoff: f64, flip: bool, thick: f64, mirror: bool) {
        self.tf = Tf { x0, yoff, flip, thick, mirror };
    }

    fn apply(&self, p: P) -> P {
        let mut q = p;
        if self.tf.mirror {
            q[0] = self.block_len - q[0];
        }
        if self.tf.flip {
            q[1] = self.tf.thick - q[1];
        }
        [q[0] + self.tf.x0, q[1] + self.tf.yoff]
    }

    fn go(&mut self, mode: MoveMode, root: P, tip: P, label: &str) {
        if self.rec {
            self.root_path.push([self.rec_x - root[0], root[1]]);
            self.tip_path.push([self.rec_x - tip[0], tip[1]]);
        }
        let (r, t) = (self.apply(root), self.apply(tip));
        if self.swap {
            let m = match mode {
                MoveMode::First => MoveMode::Second,
                MoveMode::Second => MoveMode::First,
                m => m,
            };
            self.add_move(m, t, r, label);
        } else {
            self.add_move(mode, r, t, label);
        }
    }
    /// Profile point: the root moves at the cutting speed (0x439240).
    fn prof(&mut self, root: P, tip: P, label: &str) {
        self.go(MoveMode::First, root, tip, label);
    }
    /// Cut at the cutting speed on the longest side (0x439580).
    fn cut2(&mut self, root: P, tip: P, label: &str) {
        self.go(MoveMode::MaxSide, root, tip, label);
    }
    /// Free move (0x4395e0).
    fn rapid(&mut self, root: P, tip: P, label: &str) {
        self.go(MoveMode::Rapid, root, tip, label);
    }
    /// Vertical trimming cut: down to the table, 4 s dwell, up again (0x441810).
    fn vertical(&mut self, xr: f64, xt: f64, yr: f64, yt: f64) {
        self.cut2([xr, 0.0], [xt, 0.0], L_DOWN);
        self.tempo(DWELL_MS);
        self.cut2([xr, yr], [xt, yt], L_UP);
    }
}

// ---------------------------------------------------------------- panel geometry

fn seg_normal(a: P, b: P, d: f64, upper: bool) -> P {
    let (tx, ty) = (b[0] - a[0], b[1] - a[1]);
    let l = tx.hypot(ty);
    if l == 0.0 {
        return [0.0, 0.0];
    }
    let s = if upper { d } else { -d } / l;
    [ty * s, -tx * s]
}

fn line_cross(a1: P, a2: P, b1: P, b2: P) -> Option<P> {
    let (dax, day) = (a2[0] - a1[0], a2[1] - a1[1]);
    let (dbx, dby) = (b2[0] - b1[0], b2[1] - b1[1]);
    let det = dax * dby - day * dbx;
    if det.abs() < 1e-12 {
        return None;
    }
    let s = ((b1[0] - a1[0]) * dby - (b1[1] - a1[1]) * dbx) / det;
    Some([a1[0] + s * dax, a1[1] + s * day])
}

/// Offset of an inner point: where the two moved neighbour segments meet (0x43d240).
fn miter(prev: P, p: P, next: P, d: f64, upper: bool) -> P {
    let n1 = seg_normal(prev, p, d, upper);
    let n2 = seg_normal(p, next, d, upper);
    if n1 == [0.0, 0.0] {
        return [p[0] + n2[0], p[1] + n2[1]];
    }
    let add = |q: P, n: P| [q[0] + n[0], q[1] + n[1]];
    line_cross(add(prev, n1), add(p, n1), add(p, n2), add(next, n2)).unwrap_or(add(p, n1))
}

/// Move a surface (LE -> TE, x towards the leading edge) outside by `d` (0x43cd20).
/// On a wing panel the leading edge point only moves forward.
fn offset_surface(pts: &[P], d: f64, upper: bool, wing: bool) -> Vec<P> {
    let n = pts.len();
    if d == 0.0 || n < 2 {
        return pts.to_vec();
    }
    let mut out = Vec::with_capacity(n);
    if wing {
        out.push([pts[0][0] + d, pts[0][1]]);
    } else {
        let nn = seg_normal(pts[0], pts[1], d, upper);
        out.push([pts[0][0] + nn[0], pts[0][1] + nn[1]]);
    }
    for i in 1..n - 1 {
        out.push(miter(pts[i - 1], pts[i], pts[i + 1], d, upper));
    }
    let nn = seg_normal(pts[n - 2], pts[n - 1], d, upper);
    out.push([pts[n - 1][0] + nn[0], pts[n - 1][1] + nn[1]]);
    out
}

/// Join the two surfaces at the leading edge: both first points go where the first
/// segments meet (0x43ca30).
fn join_le(low: &mut [P], up: &mut [P]) {
    if low.len() < 2 || up.len() < 2 {
        return;
    }
    let (dl, du) = (low[0][0] - low[1][0], up[0][0] - up[1][0]);
    if dl == 0.0 || du == 0.0 {
        return;
    }
    let sl = (low[0][1] - low[1][1]) / dl;
    let su = (up[0][1] - up[1][1]) / du;
    if sl == su {
        return;
    }
    let bl = low[0][1] - sl * low[0][0];
    let x = (bl - (up[0][1] - su * up[0][0])) / (su - sl);
    let p = [x, sl * x + bl];
    low[0] = p;
    up[0] = p;
}

fn seg_cross(a1: P, a2: P, b1: P, b2: P) -> Option<P> {
    let p = line_cross(a1, a2, b1, b2)?;
    let on = |q1: P, q2: P| {
        p[0] >= q1[0].min(q2[0]) - 1e-9 && p[0] <= q1[0].max(q2[0]) + 1e-9 && p[1] >= q1[1].min(q2[1]) - 1e-9 && p[1] <= q1[1].max(q2[1]) + 1e-9
    };
    if on(a1, a2) && on(b1, b2) { Some(p) } else { None }
}

/// Surfaces moved inside (skin) cross near the leading edge: cut both at the crossing (0x43c450).
fn trim_le(low: &mut Vec<P>, up: &mut Vec<P>) {
    for i in 0..up.len() / 2 {
        for j in 0..low.len() / 2 {
            if i + 1 >= up.len() || j + 1 >= low.len() {
                continue;
            }
            if let Some(p) = seg_cross(low[j + 1], low[j], up[i + 1], up[i]) {
                let cut = |l: &mut Vec<P>, k: usize| {
                    let mut rest: Vec<P> = l[k + 1..].to_vec();
                    if !rest.is_empty() && dist(p, rest[0]) < 0.2 && rest.len() > 1 {
                        rest.remove(0);
                    }
                    let mut v = vec![p];
                    v.extend(rest);
                    *l = v;
                };
                cut(low, j);
                cut(up, i);
                return;
            }
        }
    }
}

/// Number of points kept on (upper, lower): trailing edge points are dropped while the
/// two surfaces are closer than a kerf (0x43c920).
fn te_keep(up: &[P], low: &[P], hk: f64) -> (usize, usize) {
    if up.is_empty() || low.is_empty() {
        return (up.len(), low.len());
    }
    let (mut iu, mut il) = (up.len() - 1, low.len() - 1);
    let inverted = up[up.len() / 2][1] <= low[low.len() / 2][1];
    loop {
        let gap = if inverted { low[il][1] - up[iu][1] } else { up[iu][1] - low[il][1] };
        if !(gap < hk + hk) || iu == 0 || il == 0 {
            break;
        }
        iu -= 1;
        il -= 1;
        if iu == 0 || il == 0 {
            break;
        }
    }
    (iu + 1, il + 1)
}

/// Give the tip surface the points of the root surface: x in proportion, y read on the
/// old tip surface (0x43cb30).
fn resample_tip(tip: &[P], root: &[P]) -> Vec<P> {
    if tip.len() < 2 || root.len() < 2 {
        return tip.to_vec();
    }
    let (x1, x0) = (tip[tip.len() - 1][0], tip[0][0]);
    let (rl, r0) = (root[root.len() - 1][0], root[0][0]);
    let mut out = Vec::with_capacity(root.len());
    let mut j = 0usize;
    for r in root {
        let x = (x0 - x1) * ((r[0] - rl) / (r0 - rl)) + x1;
        while j < tip.len() - 1 && x < tip[j][0] {
            j += 1;
        }
        let y = if x == tip[j][0] || j == 0 {
            tip[j][1]
        } else {
            (x - tip[j - 1][0]) * ((tip[j][1] - tip[j - 1][1]) / (tip[j][0] - tip[j - 1][0])) + tip[j - 1][1]
        };
        out.push([x, y]);
    }
    out
}

/// y of a surface (x falling from LE to TE) at `x`.
fn y_at(s: &[P], x: f64) -> f64 {
    if s.is_empty() {
        return 0.0;
    }
    for i in 1..s.len() {
        if x >= s[i][0] {
            let (a, b) = (s[i - 1], s[i]);
            let dx = b[0] - a[0];
            return if dx == 0.0 { b[1] } else { a[1] + (b[1] - a[1]) * (x - a[0]) / dx };
        }
    }
    s[s.len() - 1][1]
}

fn end_slope(s: &[P]) -> f64 {
    let n = s.len();
    if n < 2 {
        return 0.0;
    }
    let dx = s[n - 1][0] - s[n - 2][0];
    if dx == 0.0 { 0.0 } else { (s[n - 1][1] - s[n - 2][1]) / dx }
}

#[derive(Clone, Debug)]
struct SparC {
    kind: SparKind,
    /// distance from the leading edge (mm, on the root chord)
    pos: f64,
    l: [f64; 2],
    e: [f64; 2],
    /// spar record byte +2: the tip has its own position. Such a spar is left out of the surface
    /// walks (0x43ac30, 0x43b5d0) and is cut by the spar pass 0x43b0b0 only.
    own: bool,
    /// stored values as the spar pass and the round spar read them: positions +0x38 / +0x40
    /// (not converted from percent), tip width +0x18, tip thickness +0x30
    raw_pos: [f64; 2],
    raw_l1: f64,
    raw_e1: f64,
}

/// A lightening hole ready to cut. Index 0 root, 1 tip.
#[derive(Clone, Debug)]
struct HoleC {
    /// number of the hole in the panel list (from 1), for the labels and the messages
    num: usize,
    upper: bool,
    round: bool,
    /// x of the hole centre at the root (cut frame); the tip follows the root point by point
    x0: f64,
    /// (length, height) of the hole, mm
    size: [(f64, f64); 2],
}

impl HoleC {
    /// Wire path half straight length and radius at the side `s`: the wire runs half a kerf
    /// inside the hole outline (the kerf of the tip for the tip / root size ratio, as the round
    /// spar does).
    fn wire(&self, s: usize, hk_of: &dyn Fn(f64) -> f64) -> (f64, f64) {
        let ratio = if self.size[0].1 > 0.0 { self.size[1].1 / self.size[0].1 } else { 1.0 };
        let hk = if s == 0 { hk_of(1.0) } else { hk_of(ratio) };
        let (l, h) = self.size[s];
        (((l - h) / 2.0).max(0.0), h / 2.0 - hk)
    }
}

/// The prepared panel: all in the cut frame of the original, x from the trailing edge side
/// of the block towards the leading edge, y from the table. Index 0 root, 1 tip.
struct Geo {
    up: [Vec<P>; 2],
    low: [Vec<P>; 2],
    xle: [f64; 2],
    hk: [f64; 2],
    /// trailing edge end points of the surface cut first / second (0x4385f0)
    te1: [P; 2],
    te2: [P; 2],
    /// x of the vertical trimming cut behind the trailing edge
    trim_x: [f64; 2],
    /// leading edge margin
    le_m: [f64; 2],
    block_len: f64,
    span: f64,
    spars: Vec<SparC>,
    holes: Vec<HoleC>,
    bad_intermediate: bool,
}

fn geometry(panel: &Panel, opt: &CutOptions, hk_of: &dyn Fn(f64) -> f64) -> Geo {
    let bx = panel.block_x();
    let secs = [&panel.root, panel.tip_section()];
    let wing = panel.wing_panel;
    let mut up: [Vec<P>; 2] = Default::default();
    let mut low: [Vec<P>; 2] = Default::default();
    let mut xle = [0.0; 2];
    let mut chord = [0.0; 2];
    for s in 0..2 {
        let pl = panel.place(s == 1);
        // the dihedral is only drawn: no cut function of the original reads it
        let dy = if s == 1 { panel.dihedral_mm() } else { 0.0 };
        up[s] = pl.upper.iter().map(|p| [bx - p[0], p[1] - dy]).collect();
        low[s] = pl.lower.iter().map(|p| [bx - p[0], p[1] - dy]).collect();
        xle[s] = bx - pl.x_le;
        chord[s] = pl.chord;
    }
    // intermediate section (0x438de0): the cut stops (root part) or starts (tip part) at Z
    let mut span = panel.span;
    let mut bad_intermediate = false;
    // the side replaced by the intermediate section and its interpolation factor
    let mut mid_side: Option<(usize, f64)> = None;
    if opt.intermediate {
        if opt.intermediate_z > 0.0 && opt.intermediate_z < panel.span {
            let f = 1.0 - opt.intermediate_z / panel.span;
            let mid = |r: &[P], t: &[P]| -> Vec<P> {
                r.iter().zip(t.iter()).map(|(a, b)| [(a[0] - b[0]) * f + b[0], (a[1] - b[1]) * f + b[1]]).collect()
            };
            let (mu, ml) = (mid(&up[0], &up[1]), mid(&low[0], &low[1]));
            let (mx, mc) = ((xle[0] - xle[1]) * f + xle[1], (chord[0] - chord[1]) * f + chord[1]);
            let s = if opt.intermediate_root_part { 1 } else { 0 };
            up[s] = mu;
            low[s] = ml;
            xle[s] = mx;
            chord[s] = mc;
            span = if opt.intermediate_root_part { opt.intermediate_z } else { panel.span - opt.intermediate_z };
            mid_side = Some((s, f));
        } else {
            bad_intermediate = true;
        }
    }
    // kerf (0x43dec0): "Ref. Lower Surface" lifts the profile, "Profile" moves the surfaces outside
    let hk = [hk_of(1.0), hk_of(chord[1] / chord[0].max(1e-9))];
    let mut d = [0.0; 2];
    for s in 0..2 {
        let lift = if opt.kerf_lower_ref { if opt.kerf_profile { hk[s] + hk[s] } else { hk[s] } } else { 0.0 };
        for p in up[s].iter_mut().chain(low[s].iter_mut()) {
            p[1] += lift;
        }
        let skin = if panel.skin { secs[s].skin } else { 0.0 };
        d[s] = if opt.kerf_profile { hk[s] } else { 0.0 } - skin;
        if wing {
            low[s] = offset_surface(&low[s], d[s], false, true);
        }
        up[s] = offset_surface(&up[s], d[s], true, wing);
    }
    if wing {
        let tip_all = [up[1].clone(), low[1].clone()];
        for s in 0..2 {
            let (l, u) = (&mut low[s], &mut up[s]);
            if d[s] >= 0.0 {
                join_le(l, u);
            } else {
                trim_le(l, u);
            }
            let (nu, nl) = te_keep(u, l, hk[s]);
            u.truncate(nu);
            l.truncate(nl);
        }
        if panel.diff_root_tip {
            up[1] = resample_tip(&up[1], &up[0]);
            low[1] = resample_tip(&low[1], &low[0]);
        } else {
            // the tip keeps the point count of the root
            let fit = |cur: &[P], all: &[P], n: usize| -> Vec<P> {
                let mut v: Vec<P> = cur.to_vec();
                if d[1] >= 0.0 {
                    for p in all.iter().skip(v.len()) {
                        v.push(*p);
                    }
                }
                v.truncate(n);
                v
            };
            up[1] = fit(&up[1], &tip_all[0], up[0].len());
            low[1] = fit(&low[1], &tip_all[1], low[0].len());
        }
    }
    for (a, b) in [(0, 1)] {
        // root and tip are paired by point number
        let pad = |t: &mut Vec<P>, n: usize| {
            while !t.is_empty() && t.len() < n {
                t.push(t[t.len() - 1]);
            }
        };
        let (nu, nl) = (up[a].len(), low[a].len());
        pad(&mut up[b], nu);
        pad(&mut low[b], nl);
    }
    // trailing edge end points (0x4385f0)
    let mut te1 = [[0.0; 2]; 2];
    let mut te2 = [[0.0; 2]; 2];
    let te_m = [secs[0].te_margin, secs[1].te_margin];
    for s in 0..2 {
        let (pu, pl) = (*up[s].last().unwrap_or(&[0.0; 2]), *low[s].last().unwrap_or(&[0.0; 2]));
        let x_out = xle[s] - chord[s] - te_m[s];
        let (su, sl) = match panel.te_cut {
            TeCut::Horizontal => (0.0, 0.0),
            TeCut::Mean => {
                let xte = pu[0];
                let mean = |x: f64| (y_at(&up[s], x) + y_at(&low[s], x)) / 2.0;
                let m = ((pu[1] + pl[1]) / 2.0 - mean(xte + 0.1)) / -0.1;
                (m, m)
            }
            TeCut::Both => (end_slope(&up[s]), end_slope(&low[s])),
            TeCut::Upper => (end_slope(&up[s]), end_slope(&up[s])),
        };
        let mut ou = [x_out, pu[1] - (pu[0] - x_out) * su];
        let mut ol = [x_out, pl[1] - (pl[0] - x_out) * sl];
        if te_m[0] <= 0.0 && d[0] > 0.0 && d[1] > 0.0 && wing {
            ou = pu;
            ol = pl;
        }
        (te1[s], te2[s]) = if opt.top_first { (ou, ol) } else { (ol, ou) };
    }
    let mut trim_x = [0.0; 2];
    let mut le_m = [0.0; 2];
    for s in 0..2 {
        trim_x[s] = te2[s][0] - if te_m[0] <= 0.0 { te_m[s] } else { hk[s] };
        let m = secs[s].le_margin;
        le_m[s] = if m >= 0.0 { m } else { m + if panel.skin { secs[s].skin } else { 0.0 } };
    }
    // spars
    let ratio = chord[1] / chord[0].max(1e-9);
    let spars: Vec<SparC> = if wing {
        panel
            .spars
            .iter()
            .filter(|s| s.active)
            .map(|s| SparC {
                kind: s.kind,
                pos: if s.in_percent { s.position * chord[0] / 100.0 } else { s.position },
                l: [s.root_width, s.width_at_tip(ratio)],
                e: [s.root_thickness, s.thickness_at_tip(ratio)],
                own: s.own_tip_position,
                raw_pos: [s.position, s.tip_position],
                raw_l1: s.tip_width,
                raw_e1: s.tip_thickness,
            })
            .collect()
    } else {
        Vec::new()
    };
    // soles: the surface is moved inside over the sole width (0x43d670, 0x43da60)
    for sp in spars.iter().filter(|s| matches!(s.kind, SparKind::LowerSole | SparKind::UpperSole)) {
        let upper = sp.kind == SparKind::UpperSole;
        let (lr, lt) = if upper {
            let (a, b) = up.split_at_mut(1);
            (&mut a[0], &mut b[0])
        } else {
            let (a, b) = low.split_at_mut(1);
            (&mut a[0], &mut b[0])
        };
        let n = lr.len().min(lt.len());
        let Some(first) = (0..n).find(|&i| lr[i][0] < xle[0] - sp.pos) else { continue };
        let (mut i0, mut acc) = (first, 0.0);
        while acc < sp.l[0] / 2.0 && i0 > 0 {
            i0 -= 1;
            acc += dist(lr[i0], lr[i0 + 1]);
        }
        if i0 == 0 {
            i0 = 1;
        }
        let (mut i1, mut acc) = (first, 0.0);
        while acc < sp.l[0] / 2.0 && i1 < n {
            i1 += 1;
            if i1 < n {
                acc += dist(lr[i1], lr[i1 - 1]);
            }
        }
        if i1 >= n {
            i1 = n - 1;
        }
        if i0 >= i1 {
            continue;
        }
        for l in [lr, lt] {
            let orig = l.clone();
            let mut v: Vec<P> = orig[..=i0].to_vec();
            for i in i0..i1 {
                v.push(miter(orig[i - 1], orig[i], orig[i + 1], -sp.e[0], upper));
            }
            v.extend_from_slice(&orig[i1 - 1..]);
            *l = v;
        }
    }
    // lightening holes: the active ones that fit (the others are reported by `plan_panel`)
    let mut holes = Vec::new();
    if wing && panel.holes.iter().any(|h| h.active) {
        let bad: Vec<usize> = panel.hole_problems().iter().map(|p| p.0).collect();
        let r = panel.ratio();
        for (i, h) in panel.holes.iter().enumerate() {
            if !h.active || bad.contains(&i) {
                continue;
            }
            let mut size = [h.size(false, r), h.size(true, r)];
            if let Some((s, f)) = mid_side {
                let (a, b) = (size[0], size[1]);
                size[s] = ((a.0 - b.0) * f + b.0, (a.1 - b.1) * f + b.1);
            }
            holes.push(HoleC { num: i + 1, upper: h.from_upper, round: h.shape == HoleShape::Round, x0: xle[0] - h.position / 100.0 * chord[0], size });
        }
    }
    Geo { up, low, xle, hk, te1, te2, trim_x, le_m, block_len: bx, span, spars, holes, bad_intermediate }
}

// ---------------------------------------------------------------- panel cut

struct Cutter<'a, 'b> {
    eng: &'b mut Engine<'a>,
    g: &'b Geo,
    hk_of: &'b dyn Fn(f64) -> f64,
}

impl Cutter<'_, '_> {
    fn lists(&self, lower: bool) -> (&[P], &[P]) {
        if lower { (&self.g.low[0], &self.g.low[1]) } else { (&self.g.up[0], &self.g.up[1]) }
    }

    fn surface_spars(&self, lower: bool, falling: bool) -> Vec<SparC> {
        let mut v: Vec<SparC> = self
            .g
            .spars
            .iter()
            .filter(|s| {
                if lower {
                    matches!(s.kind, SparKind::LowerSpar | SparKind::LowerRound | SparKind::Aileron)
                } else {
                    matches!(s.kind, SparKind::UpperSpar | SparKind::UpperRound)
                }
            })
            .cloned()
            .collect();
        v.sort_by(|a, b| a.pos.partial_cmp(&b.pos).unwrap_or(std::cmp::Ordering::Equal));
        if falling {
            v.reverse();
        }
        v
    }

    fn spar(&mut self, sp: &SparC, pr: P, pt: P, dir: f64) {
        match sp.kind {
            SparKind::LowerSpar | SparKind::UpperSpar => self.rect_spar(sp, pr, pt, dir),
            SparKind::LowerRound | SparKind::UpperRound => self.round_spar(sp, pr, pt, dir),
            SparKind::Aileron => self.aileron(sp, pr, pt, dir),
            _ => {}
        }
    }

    /// Rectangular spar slot (0x439cb0).
    fn rect_spar(&mut self, sp: &SparC, pr: P, pt: P, dir: f64) {
        let hk = self.hk_of;
        let h5 = hk(1.0);
        let hw = if sp.l[0] == 0.0 { 0.0 } else { hk(sp.l[1] / sp.l[0]) };
        let h6 = hk(1.0);
        let h7 = if sp.e[0] == 0.0 { 0.0 } else { hk(sp.e[1] / sp.e[0]) };
        let d = [h6 / 2.0 * dir, h7 / 2.0 * dir];
        let depth = [(sp.e[0] - h5) * dir, (sp.e[1] - hw) * dir];
        let w = [(sp.l[0] - 2.0 * h6).max(0.0), (sp.l[1] - 2.0 * h7).max(0.0)];
        let path = |p: P, s: usize| -> [P; 8] {
            let (x, y, h) = (p[0], p[1], w[s] / 2.0);
            [[x, y], [x, y - d[s]], [x - h, y - d[s]], [x - h, y - depth[s]], [x + h, y - depth[s]], [x + h, y - d[s]], [x, y - d[s]], [x, y]]
        };
        let (a, b) = (path(pr, 0), path(pt, 1));
        for i in 0..8 {
            self.eng.prof(a[i], b[i], "Longeron ");
        }
    }

    /// Round spar: a circle of the spar width below the surface (0x439640).
    fn round_spar(&mut self, sp: &SparC, pr: P, pt: P, dir: f64) {
        let hk = self.hk_of;
        // the tip kerf ratio and the tip depth use the stored tip width and thickness (+0x18, +0x30)
        let r = [sp.l[0] / 2.0 - hk(1.0), sp.l[1] / 2.0 - if sp.l[0] == 0.0 { 0.0 } else { hk(sp.raw_l1 / sp.l[0]) }];
        let c = [pr[1] - (sp.e[0] + r[0]) * dir, pt[1] - (sp.raw_e1 + r[1]) * dir];
        for a in (0..=360).step_by(15) {
            let (s, co) = (a as f64).to_radians().sin_cos();
            let label = if a == 0 { "Start saignee" } else { "Circle saignee" };
            self.eng.prof([pr[0] + s * r[0], c[0] + co * r[0] * dir], [pt[0] + s * r[1], c[1] + co * r[1] * dir], label);
        }
        self.eng.rapid(pr, pt, "Sortie saignee");
    }

    /// Aileron articulation: a wedge cut from the surface (0x43a240).
    fn aileron(&mut self, sp: &SparC, pr: P, pt: P, dir: f64) {
        let h = (self.hk_of)(1.0);
        let pts = |p: P, s: usize| -> [P; 4] {
            let w = (sp.l[s] - 2.0 * h).max(0.0);
            [p, [p[0], p[1] - (sp.e[s] - h) * dir], [p[0] - w, p[1] - h / 2.0 * dir], p]
        };
        let (a, b) = (pts(pr, 0), pts(pt, 1));
        for i in 0..4 {
            self.eng.prof(a[i], b[i], "ArtAil ");
        }
    }

    /// Rudder articulation: a circle behind the leading edge (0x439980).
    fn rudder(&mut self, sp: &SparC, pr: P, pt: P) {
        let h = (self.hk_of)(1.0);
        let r = [sp.l[0] / 2.0 - h, sp.l[1] / 2.0 - h];
        for a in (0..=360).step_by(15) {
            let (s, co) = (a as f64).to_radians().sin_cos();
            let label = if a == 0 { "Entree saignee" } else { "Rond articulation" };
            self.eng.prof([pr[0] - sp.e[0] + co * r[0], pr[1] + s * r[0]], [pt[0] - sp.e[1] + co * r[1], pt[1] + s * r[1]], label);
        }
        self.eng.prof(pr, pt, "Rond articulation");
    }

    /// The holes reached from this surface whose root centre lies on the root segment from
    /// point `a` to point `b`, in the order the wire meets them; they are marked as done.
    fn holes_on(&self, lower: bool, a: usize, b: usize, done: &mut [bool]) -> Vec<usize> {
        let r = self.lists(lower).0;
        let (xa, xb) = (r[a][0], r[b][0]);
        let (lo, hi) = (xa.min(xb), xa.max(xb));
        let mut v: Vec<usize> =
            (0..self.g.holes.len()).filter(|&i| !done[i] && self.g.holes[i].upper == !lower && self.g.holes[i].x0 >= lo && self.g.holes[i].x0 <= hi).collect();
        v.sort_by(|&i, &j| (self.g.holes[i].x0 - xa).abs().partial_cmp(&(self.g.holes[j].x0 - xa).abs()).unwrap_or(std::cmp::Ordering::Equal));
        for &i in &v {
            done[i] = true;
        }
        v
    }

    /// Lightening hole between the surface points `a` and `b`: the wire leaves the surface at
    /// the hole position along a straight slit to the hole, goes once around it and comes back
    /// along the slit. The tip point is taken at the same place of the tip segment, so root
    /// and tip get the same number of points.
    fn hole(&mut self, h: &HoleC, lower: bool, a: usize, b: usize) {
        let g = self.g;
        let ((h0, r0), (h1, r1)) = (h.wire(0, self.hk_of), h.wire(1, self.hk_of));
        if r0 <= 0.0 || r1 <= 0.0 {
            // smaller than the kerf: reported by `plan_panel`
            return;
        }
        let (r, t) = if lower { (&g.low[0], &g.low[1]) } else { (&g.up[0], &g.up[1]) };
        let span = r[b][0] - r[a][0];
        let u = if span.abs() < 1e-12 { 0.0 } else { ((h.x0 - r[a][0]) / span).clamp(0.0, 1.0) };
        let lerp = |p: P, q: P| -> P { [p[0] + (q[0] - p[0]) * u, p[1] + (q[1] - p[1]) * u] };
        let (sr, st) = (lerp(r[a], r[b]), lerp(t[a], t[b]));
        let dir = if lower { -1.0 } else { 1.0 };
        let around = |s: usize, p: P, half: f64, rad: f64| -> Vec<P> {
            let c = [p[0], (y_at(&g.up[s], p[0]) + y_at(&g.low[s], p[0])) / 2.0];
            hole_outline(c, half, rad, h.round, dir)
        };
        let (lr, lt) = (around(0, sr, h0, r0), around(1, st, h1, r1));
        let label = format!("Lightening hole {}", h.num);
        self.eng.prof(sr, st, &label);
        for i in 0..lr.len().min(lt.len()) {
            self.eng.prof(lr[i], lt[i], &label);
        }
        self.eng.prof(sr, st, &label);
    }

    /// Cut the holes of this surface that lie between the points `a` and `b`.
    fn holes_between(&mut self, lower: bool, a: usize, b: usize, done: &mut [bool]) {
        for i in self.holes_on(lower, a, b, done) {
            let h = self.g.holes[i].clone();
            self.hole(&h, lower, a, b);
        }
    }

    /// A hole of this surface that the walk did not meet (outside the cut surface points).
    fn holes_missed(&mut self, lower: bool, done: &[bool]) {
        for (i, h) in self.g.holes.iter().enumerate() {
            let e = format!("Lightening hole {}: {}", h.num, "outside the cut surface");
            if h.upper == !lower && !done[i] && !self.eng.errors.contains(&e) {
                self.eng.errors.push(e);
            }
        }
    }

    /// Surface cut first, from the trailing edge to the leading edge (0x43ac30).
    fn first_surface(&mut self, lower: bool) {
        let (r, t) = self.lists(lower);
        let (r, t) = (r.to_vec(), t.to_vec());
        let spars = self.surface_spars(lower, true);
        let dir = if lower { -1.0 } else { 1.0 };
        let name = if lower { L_LOWER } else { L_UPPER };
        let n = r.len();
        let mut si = 0;
        let mut done = vec![false; self.g.holes.len()];
        for idx in (0..n).rev() {
            if !done.is_empty() && idx + 1 < n {
                self.holes_between(lower, idx + 1, idx, &mut done);
            }
            match spars.get(si) {
                // a spar with its own tip position is never cut here and the list does not move
                // past it: the spars behind it on this surface are not cut either (0x43acd6)
                Some(sp) if !sp.own && r[idx][0] > self.g.xle[0] - sp.pos => {
                    // the slot is cut at the point passed last; this point is left out
                    let k = (idx + 1).min(n - 1);
                    self.spar(sp, r[k], t[k], dir);
                    si += 1;
                }
                _ => {
                    let label = if idx == n - 1 { L_TE_IN.to_string() } else { format!("{name}, point {idx}") };
                    self.eng.prof(r[idx], t[idx], &label);
                }
            }
        }
        if !done.is_empty() {
            self.holes_missed(lower, &done);
        }
    }

    /// Surface cut second, from the leading edge to the trailing edge (0x43b5d0).
    fn second_surface(&mut self, lower: bool) {
        let (r, t) = self.lists(lower);
        let (r, t) = (r.to_vec(), t.to_vec());
        let spars = self.surface_spars(lower, false);
        let dir = if lower { -1.0 } else { 1.0 };
        let name = if lower { L_LOWER } else { L_UPPER };
        let n = r.len();
        let mut si = 0;
        let mut done = vec![false; self.g.holes.len()];
        for idx in 0..n {
            if !done.is_empty() && idx > 0 {
                self.holes_between(lower, idx - 1, idx, &mut done);
            }
            self.eng.prof(r[idx], t[idx], &format!("{name}, point {idx}"));
            if let Some(sp) = spars.get(si) {
                // same rule for a spar with its own tip position (0x43b6ee)
                if !sp.own && r[idx][0] < self.g.xle[0] - sp.pos {
                    let k = if sp.kind == SparKind::Aileron { (idx + 1).min(n - 1) } else { idx };
                    self.spar(sp, r[k], t[k], dir);
                    si += 1;
                }
            }
        }
        if !done.is_empty() {
            self.holes_missed(lower, &done);
        }
    }

    /// Spar pass (0x43b0b0, block trimming value 5): the upper spars (types 2 and 6) that have
    /// their own tip position, each cut from above the block. `yc` = foam thickness + 5.
    fn spars_only(&mut self, yc: f64) {
        let (r, t) = self.lists(false);
        let (r, t) = (r.to_vec(), t.to_vec());
        if r.is_empty() || t.is_empty() {
            return;
        }
        // 0x43b050: from the last root index down to the first point at or before the position.
        // The original does not test the result -1; index 0 is used here.
        let find = |l: &[P], x: f64| -> usize {
            let mut i = (r.len() - 1).min(l.len() - 1) as isize;
            while i >= 0 && l[i as usize][0] < x {
                i -= 1;
            }
            i.max(0) as usize
        };
        for sp in self.surface_spars(false, true) {
            if !sp.own {
                continue;
            }
            // positions as stored (+0x38, +0x40): the percent flag is not applied here
            let (pr, pt) = (r[find(&r, self.g.xle[0] - sp.raw_pos[0])], t[find(&t, self.g.xle[1] - sp.raw_pos[1])]);
            self.eng.rapid([pr[0], yc], [pt[0], yc], "Lg H");
            // the side whose slot bottom is higher is raised by the difference
            let (a, b) = (pr[1] - sp.e[0], pt[1] - sp.raw_e1);
            if b > a {
                self.eng.rapid([pr[0], yc], [pt[0], yc + b - a], "Lg H");
            } else {
                self.eng.rapid([pr[0], yc + a - b], [pt[0], yc], "Lg H");
            }
            match sp.kind {
                SparKind::UpperSpar => self.rect_spar(&sp, pr, pt, 1.0),
                SparKind::UpperRound => self.round_spar(&sp, pr, pt, 1.0),
                _ => {}
            }
            self.eng.rapid([pr[0], yc], [pt[0], yc], "Lg V");
        }
    }

    /// Cut in the leading edge margin (0x43b9d0).
    fn le_cut(&mut self, panel: &Panel, top_first: bool) {
        let g = self.g;
        let (lr, lt) = (g.up[0][0], g.up[1][0]);
        let secs = [&panel.root, panel.tip_section()];
        match panel.le_cut {
            LeCut::None => {}
            LeCut::Horizontal => {
                self.eng.prof([lr[0] + secs[0].le_margin, lr[1]], [lt[0] + secs[1].le_margin, lt[1]], L_LE);
                self.eng.prof(lr, lt, L_LE);
            }
            LeCut::X => {
                // upper leg: height h1 and angle alpha, lower leg: h2 and beta, both end at l
                let pts = |p: P, x: &crate::model::XLe| -> [P; 5] {
                    let (ta, tb) = (x.alpha.to_radians().tan(), x.beta.to_radians().tan());
                    [[p[0] + x.h1 * ta, p[1] + x.h1], [p[0] + x.length, p[1] + x.h1], [p[0] + x.length, p[1] - x.h2], [p[0] + x.h2 * tb, p[1] - x.h2], p]
                };
                let (mut a, mut b) = (pts(lr, &secs[0].xle), pts(lt, &secs[1].xle));
                if top_first {
                    a[..4].reverse();
                    b[..4].reverse();
                }
                for i in 0..5 {
                    self.eng.cut2(a[i], b[i], L_LE);
                }
            }
        }
    }
}

/// The whole panel cut (0x43dec0).
fn run_panel(eng: &mut Engine, g: &Geo, panel: &Panel, opt: &CutOptions, hk_of: &dyn Fn(f64) -> f64) {
    let thick = panel.foam_thickness;
    let n = opt.repeat.max(1) * if opt.intertwined { 2 } else { 1 };
    let (x0, y0) = (opt.offset_x0, opt.wedge_y0);
    let top = (n - 1) as f64 * thick;
    let yc = top + opt.clearance;
    let wing = panel.wing_panel;
    let (le_r, le_t) = (g.up[0][0], g.up[1][0]);
    let (lx_r, lx_t) = (le_r[0] + g.le_m[0], le_t[0] + g.le_m[1]);
    let (tx_r, tx_t) = (g.trim_x[0], g.trim_x[1]);
    let heat_ms = eng.table.heat_time * 1000.0;
    eng.block_len = g.block_len;
    eng.rec_x = g.block_len;
    eng.set_tf(0.0, y0, false, 0.0, false);
    eng.tempo(heat_ms);
    let finish = |eng: &mut Engine| {
        eng.set_tf(0.0, 0.0, false, 0.0, false);
        eng.rapid([0.0, 0.0], [0.0, 0.0], L_RETURN);
    };
    match opt.trimming {
        Trimming::SparsOnly => {
            // 0x43f510: above the block, the spar pass, "Exit", back to zero
            let y = thick + LE_RUN;
            eng.rapid([0.0, y], [0.0, y], L_START);
            eng.set_tf(x0, y0, false, 0.0, false);
            Cutter { eng: &mut *eng, g, hk_of }.spars_only(y);
            eng.set_tf(0.0, y0, false, 0.0, false);
            eng.rapid([0.0, y], [0.0, y], "Exit");
            finish(eng);
            return;
        }
        Trimming::Before | Trimming::Only => {
            eng.rapid([0.0, yc], [0.0, yc], L_START);
            eng.set_tf(x0, y0, false, 0.0, false);
            eng.rapid([lx_r, yc], [lx_t, yc], L_START);
            eng.vertical(lx_r, lx_t, yc, yc);
            eng.rapid([tx_r, yc], [tx_t, yc], L_START);
            if opt.trimming == Trimming::Only {
                eng.vertical(tx_r, tx_t, LE_RUN, LE_RUN);
                eng.set_tf(0.0, y0, false, 0.0, false);
                eng.rapid([0.0, LE_RUN], [0.0, LE_RUN], "Sortie BF");
                finish(eng);
                return;
            }
            eng.vertical(tx_r, tx_t, top + g.te2[0][1], top + g.te2[1][1]);
        }
        _ => {
            if opt.raise_at_max {
                // straight to the block, the margin outside it; the height of the upper cores is not added
                eng.rapid([x0 + g.te1[0][0] - opt.margin_outside, g.te1[0][1]], [x0 + g.te1[1][0] - opt.margin_outside, g.te1[1][1]], L_START);
            } else {
                eng.rapid([0.0, g.te1[0][1] + top], [0.0, g.te1[1][1] + top], L_START);
            }
        }
    }
    let mut exit_y = [0.0; 2];
    let mut mirror = false;
    for k in 0..n {
        // the top core is cut first; with intertwined cores every other one is upside down
        let flip = wing && opt.intertwined && k % 2 == 0 && k != n - 1;
        let mut separate = opt.separation;
        mirror = false;
        if opt.separation {
            if opt.intertwined {
                mirror = (k & 3) / 2 != 0;
                separate = (k + 1) & 1 != 0;
            } else {
                mirror = k & 1 != 0;
            }
        }
        let yoff = (n - 1 - k) as f64 * thick + y0;
        eng.set_tf(x0, yoff, flip, thick, mirror);
        eng.rec = k == n - 1;
        let (in_r, in_t, out_r, out_t) = if flip { (g.te2[0], g.te2[1], g.te1[0], g.te1[1]) } else { (g.te1[0], g.te1[1], g.te2[0], g.te2[1]) };
        if k != 0 && separate {
            // block separation: through the whole block along the top of this core
            let y = if flip { 0.0 } else { thick };
            eng.cut2([g.block_len - g.te1[0][0] + TE_RUN, y], [g.block_len - g.te1[1][0] + TE_RUN, y], L_START);
            eng.cut2([g.te1[0][0] - TE_RUN, y], [g.te1[1][0] - TE_RUN, y], L_START);
        }
        eng.cut2([in_r[0] - TE_RUN, in_r[1]], [in_t[0] - TE_RUN, in_t[1]], L_START);
        eng.prof(in_r, in_t, L_START);
        let lower_first = !opt.top_first ^ flip;
        if !wing {
            // complex shape (0x43a800): one outline, upper list reversed then lower list, cut with
            // mode 2 moves; top first walks it forward, bottom first backward
            let join = |s: usize| -> Vec<P> { g.up[s].iter().rev().chain(g.low[s].iter()).cloned().collect() };
            let (r, t) = (join(0), join(1));
            let n = r.len().min(t.len());
            let order: Vec<usize> = if opt.top_first { (0..n).collect() } else { (0..n).rev().collect() };
            for i in order {
                eng.cut2(r[i], t[i], &format!("Cut complex shape, point {i}")); // 10081
            }
        } else {
            let mut c = Cutter { eng: &mut *eng, g, hk_of };
            c.first_surface(lower_first);
            {
                let secs = [&panel.root, panel.tip_section()];
                if (secs[0].le_margin > 0.0 || secs[1].le_margin > 0.0) && (opt.trimming != Trimming::While || panel.le_cut == LeCut::X) {
                    c.le_cut(panel, opt.top_first);
                }
                if opt.trimming == Trimming::While && ((g.le_m[0] <= 0.0 && g.le_m[1] <= 0.0) || (panel.le_cut == LeCut::Horizontal && k == 0)) {
                    // block shaping at the leading edge: out, over the block, down to the table, dwell, back
                    let e = &mut *c.eng;
                    e.prof([lx_r + LE_RUN, le_r[1]], [lx_t + LE_RUN, le_t[1]], L_LE_SHAPE);
                    e.set_tf(x0, yoff, false, thick, mirror);
                    e.prof([lx_r, LE_RUN + thick], [lx_t, LE_RUN + thick], L_LE_SHAPE);
                    e.set_tf(x0, y0, false, thick, mirror);
                    e.prof([lx_r, 0.0], [lx_t, 0.0], L_LE_SHAPE);
                    e.tempo(DWELL_MS);
                    e.set_tf(x0, yoff, flip, thick, mirror);
                    e.prof([lx_r + LE_RUN, le_r[1]], [lx_t + LE_RUN, le_t[1]], L_LE_SHAPE);
                    e.prof(le_r, le_t, L_LE_SHAPE);
                }
                let rudders: Vec<SparC> = g.spars.iter().filter(|s| s.kind == SparKind::Rudder).cloned().collect();
                for sp in &rudders {
                    c.rudder(sp, le_r, le_t);
                }
            }
            c.second_surface(!lower_first);
        }
        exit_y = [out_r[1], out_t[1]];
        if opt.trimming == Trimming::While && k == 0 {
            eng.prof([tx_r, exit_y[0]], [tx_t, exit_y[1]], L_LE_SHAPE);
            eng.set_tf(x0, y0, false, 0.0, false);
            eng.vertical(tx_r, tx_t, n as f64 * thick, n as f64 * thick);
            eng.set_tf(x0, yoff, flip, thick, mirror);
            eng.prof([tx_r, exit_y[0]], [tx_t, exit_y[1]], L_UP);
        }
        eng.prof(out_r, out_t, L_TE_OUT);
        eng.prof([out_r[0] - TE_RUN, out_r[1]], [out_t[0] - TE_RUN, out_t[1]], L_TE_OUT);
        if flip {
            exit_y = [thick - g.te1[0][1], thick - g.te1[1][1]];
        }
    }
    eng.rec = false;
    if opt.trimming == Trimming::After {
        eng.set_tf(x0, y0, false, 0.0, false);
        eng.prof([tx_r, g.te2[0][1]], [tx_t, g.te2[1][1]], L_RETURN);
        eng.set_tf(0.0, y0, false, 0.0, false);
        // 0x441b00: trailing edge side, then leading edge side, then back above zero
        eng.vertical(x0 + tx_r, x0 + tx_t, yc, yc);
        eng.rapid([lx_r + x0, yc], [lx_t + x0, yc], L_LE_MARGIN);
        eng.vertical(lx_r + x0, lx_t + x0, yc, yc);
        eng.rapid([0.0, yc], [0.0, yc], L_RETURN);
        eng.rapid([0.0, 0.0], [0.0, 0.0], L_RETURN);
    } else {
        eng.set_tf(0.0, y0, false, 0.0, false);
        if mirror {
            eng.prof([x0 + g.block_len - g.te1[0][0] + TE_RUN, yc], [x0 + g.block_len - g.te1[1][0] + TE_RUN, yc], L_RETURN);
            eng.cut2([0.0, yc], [0.0, yc], L_RETURN);
        } else if opt.raise_at_max {
            let x = (x0 + g.te1[1][0]).min(x0 + g.te1[0][0]) - opt.margin_outside;
            eng.cut2([x, exit_y[0]], [x, exit_y[1]], L_RETURN);
        } else {
            eng.cut2([0.0, exit_y[0]], [0.0, exit_y[1]], L_RETURN);
        }
    }
    finish(eng);
}

/// Plan the cut of a panel.
pub fn plan_panel(panel: &Panel, table: &Table, foam: Option<&Foam>, opt: &CutOptions) -> CutResult {
    let mut res = CutResult::default();
    let e = table.wire_distance;
    let pass = |v: f64, measure: bool| -> (Engine, Geo) {
        let hk_of = |ratio: f64| foam.map(|f| half_kerf(f, v, ratio)).unwrap_or(0.0);
        let g = geometry(panel, opt, &hk_of);
        let left = if opt.centered { (e - g.span) / 2.0 } else { opt.root_axis_offset };
        // a left wing is placed from the right axis (0x43dec0)
        let zoff = if opt.right_wing { left } else { e - g.span - left };
        let mut eng = Engine::new(table, zoff, g.span, v);
        eng.swap = !opt.right_wing ^ table.reverse_layout;
        eng.accel = opt.cut_accel;
        eng.measure = measure;
        run_panel(&mut eng, &g, panel, opt, &hk_of);
        (eng, g)
    };
    let Some(foam) = foam else {
        res.errors.push("Invalid foam type, select a new foam".into()); // 10085
        let (eng, _) = pass(1.0, true);
        res.root_path = eng.root_path;
        res.tip_path = eng.tip_path;
        return res;
    };
    let mut limit = String::new();
    let v = if opt.speed == SpeedChoice::User {
        opt.user_speed
    } else if !foam.computed_heat {
        foam.vmax
    } else {
        // highest speed the step motors allow (0x436b10, 0x436b60), then the heat limit (0x45dec0)
        let (m, _) = pass(foam.vmax.max(0.01), true);
        let mut v = m.vmin;
        limit = m.vlabel;
        let slope = (foam.heat_max as f64 - foam.heat_min as f64) / (foam.vmax - foam.vmin);
        if slope.is_finite() && slope != 0.0 && foam.heat_min as f64 + (v - foam.vmin) * slope >= 100.0 {
            v = (99.9 - foam.heat_min as f64) / slope + foam.vmin;
            limit = "Speed limit due to wire heat".into(); // 10062
        }
        (v * 100.0).trunc() / 100.0
    };
    let (eng, g) = pass(v, false);
    if g.bad_intermediate {
        res.errors.push("Invalid intermediate section cut".into()); // 10087
    }
    if g.span > e {
        res.errors.push(format!("Block size greater than  XD-XG size: {:.0}", e)); // 10007
    } else if eng.zoff + g.span > e || eng.zoff < 0.0 {
        res.errors.push(format!("Right block position greater than XD-XG size: {:.0}", e)); // 10008
    }
    res.errors.extend(eng.errors.iter().cloned());
    // lightening holes that do not fit are not cut and stop the cut
    for (i, why) in panel.hole_problems() {
        res.errors.push(format!("Lightening hole {}: {}", i + 1, why));
    }
    if !g.holes.is_empty() {
        let hk_of = |ratio: f64| half_kerf(foam, v, ratio);
        for h in &g.holes {
            if h.wire(0, &hk_of).1 <= 0.0 || h.wire(1, &hk_of).1 <= 0.0 {
                res.errors.push(format!("Lightening hole {}: {}", h.num, "smaller than the kerf"));
            }
        }
    }
    let heat = heat_for(foam, v);
    if foam.computed_heat && !(0.0..=99.0).contains(&heat) {
        res.errors.push(format!("Invalid power coefficient {:.0}", heat)); // 10027
    }
    if matches!(opt.trimming, Trimming::Before | Trimming::After) && opt.clearance <= panel.foam_thickness {
        res.info.push("Warning: clearance height lower than foam".into()); // 10036
    }
    let mut segs = vec![Seg::Foam(foam.name.clone()), Seg::Table(table.name.clone()), Seg::Heat(heat.clamp(0.0, 100.0) as u32)];
    segs.extend(head_record(heat.clamp(0.0, 100.0) as u32));
    segs.extend(eng.segs);
    segs.push(Seg::Heat(0));
    let traj = Trajectory { segs };
    check_limits(&traj, table, &mut res.errors);
    res.time = traj.total_time();
    res.traj = traj;
    res.speed = v;
    res.heat = heat;
    res.root_kerf = 2.0 * g.hk[0];
    res.tip_kerf = 2.0 * g.hk[1];
    res.limit_label = limit;
    res.root_path = eng.root_path;
    res.tip_path = eng.tip_path;
    res.info.push(format!("Cut speed {:.2} mm/s", v));
    res.info.push(format!("Total time {}", fmt_time(res.time)));
    res.info.push(format!("Heat {:.0} % ({})", heat, if foam.computed_heat { "computed" } else { "fixed" }));
    res.info.push(format!("Kerf root {:.2} mm, tip {:.2} mm", res.root_kerf, res.tip_kerf));
    if !res.limit_label.is_empty() {
        res.info.push(format!("Speed limit: {}", res.limit_label));
    }
    res
}

pub fn check_limits(traj: &Trajectory, table: &Table, errors: &mut Vec<String>) {
    let (xmin, xmax) = (-table.zero_x, table.x_travel - table.zero_x);
    let (ymin, ymax) = (-table.zero_y, table.y_travel - table.zero_y);
    for p in traj.positions() {
        for (i, name) in [(0, "XG"), (2, "XD")] {
            if p[i] < xmin - 1e-6 || p[i] > xmax + 1e-6 {
                errors.push(format!("{} axis limit overflow : {:.1} mm", name, p[i]));
                return;
            }
        }
        for (i, name) in [(1, "YG"), (3, "YD")] {
            if p[i] < ymin - 1e-6 || p[i] > ymax + 1e-6 {
                errors.push(format!("{} axis limit overflow : {:.1} mm", name, p[i]));
                return;
            }
        }
    }
}

// ---------------------------------------------------------------- simple shapes

/// One step of a simple cut.
#[derive(Clone, Debug)]
pub enum Step {
    /// cutting move (mode 2) to the left and right axis positions
    Cut(P, P, String),
    /// free move (mode 4)
    Rapid(P, P, String),
    /// stop until the user goes on; the wire is warmed up again after it
    Pause,
    /// wait (s)
    Wait(f64),
}

/// A cut given as steps in machine coordinates, the way the dialog cuts of the original
/// call 0x432bf0 directly with zero block offset.
pub fn steps_traj(table: &Table, foam: &Foam, speed: f64, heat: Option<u32>, steps: &[Step]) -> Trajectory {
    let h = heat.unwrap_or_else(|| heat_for(foam, speed).clamp(0.0, 100.0) as u32);
    let mut eng = Engine::new(table, 0.0, table.wire_distance, speed);
    eng.tempo(table.heat_time * 1000.0);
    for s in steps {
        match s {
            Step::Cut(l, r, label) => eng.add_move(MoveMode::MaxSide, *l, *r, label),
            Step::Rapid(l, r, label) => eng.add_move(MoveMode::Rapid, *l, *r, label),
            Step::Pause => {
                eng.segs.push(Seg::Pause);
                eng.tempo(table.heat_time * 1000.0);
            }
            Step::Wait(t) => eng.tempo(t * 1000.0),
        }
    }
    let mut segs = vec![Seg::Foam(foam.name.clone()), Seg::Table(table.name.clone()), Seg::Heat(h)];
    segs.extend(head_record(h));
    segs.extend(eng.segs);
    segs.push(Seg::Heat(0));
    Trajectory { segs }
}

/// A dialog cut on a block, the way block shaping (0x4419d0), the test cut (0x441dd0), the
/// spar cut (0x430820) and the wire cleaning (0x41a210) build their records: the points of a
/// step are the wire positions at the two block sides, `zoff` from the left axis and `span`
/// apart (0x432bf0). The first record waits `tempo_ms`. `wrapped`: the moves go through
/// 0x4393b0, which exchanges the two sides on a reversed table.
#[allow(clippy::too_many_arguments)]
pub fn block_traj(
    table: &Table,
    foam: Option<&str>,
    heat: u32,
    speed: f64,
    zoff: f64,
    span: f64,
    tempo_ms: f64,
    wrapped: bool,
    steps: &[Step],
) -> Result<Trajectory, String> {
    let e = table.wire_distance;
    if span > e {
        return Err(format!("Block size greater than  XD-XG size: {:.0}", e)); // 10007
    }
    if zoff + span > e {
        return Err(format!("Right block position greater than XD-XG size: {:.0}", e)); // 10008
    }
    let mut eng = Engine::new(table, zoff, span, speed);
    eng.swap = wrapped && table.reverse_layout;
    eng.tempo(tempo_ms);
    for s in steps {
        match s {
            Step::Cut(a, b, label) => eng.go(MoveMode::MaxSide, *a, *b, label),
            Step::Rapid(a, b, label) => eng.go(MoveMode::Rapid, *a, *b, label),
            Step::Pause => {
                eng.segs.push(Seg::Pause);
                eng.tempo(tempo_ms);
            }
            Step::Wait(t) => eng.tempo(t * 1000.0),
        }
    }
    if let Some(err) = eng.errors.first() {
        return Err(err.clone());
    }
    let mut segs = Vec::new();
    if let Some(f) = foam {
        segs.push(Seg::Foam(f.to_string()));
    }
    segs.push(Seg::Table(table.name.clone()));
    segs.push(Seg::Heat(heat));
    segs.extend(head_record(heat));
    segs.extend(eng.segs);
    segs.push(Seg::Heat(0));
    Ok(Trajectory { segs })
}

// ---------------------------------------------------------------- .cut files

const L_HEAD: &str = "Chauffe"; // 0x431f50

/// First record of every cut: the wire heat, labelled "Chauffe" (0x431f50, 0x436be0, 0x436c80).
fn head_record(heat: u32) -> [Seg; 2] {
    [Seg::Comment(L_HEAD.to_string()), Seg::Heat(heat)]
}

/// One record of the original's list (0x90 next, 0x78 type, 0x7c label).
struct Rec<'a> {
    label: Option<&'a str>,
    kind: RecKind,
}

enum RecKind {
    /// header line or a record without steps, written as it is
    Line(String),
    /// type 0 (move) or 3 (tempo): time, target and whole steps of the four axes
    Move { tempo: bool, t: f64, to: [f64; 4], n: [i64; 4] },
}

/// Write a cut the way "Cut to file" does (0x401000): the header `F:` `N:` `Hw:` (0x401506),
/// then every record with its label (0x432250). Before that the original drops a move
/// without a whole step on any axis that follows a kept record (first loop of 0x434600).
/// No heat record is added at the end. With step details each move is followed by the step
/// periods (ms) of XG YG XD YD and by its step stream.
pub fn write_cut(traj: &Trajectory, table: &Table, step_details: bool) -> String {
    let step = [table.x.step(), table.y.step(), table.x.step(), table.y.step()];
    let mut pos = [0.0f64; 4];
    let mut now = [0i64; 4];
    let mut recs: Vec<Rec> = Vec::new();
    let mut label: Option<&str> = None;
    let last = traj.segs.len().saturating_sub(1);
    for (k, seg) in traj.segs.iter().enumerate() {
        let line = match seg {
            Seg::Comment(c) => {
                if let Some(l) = label.take() {
                    recs.push(Rec { label: Some(l), kind: RecKind::Line(String::new()) });
                }
                label = Some(c);
                continue;
            }
            Seg::Move { t, xg, yg, xd, yd } => {
                let to = [*xg, *yg, *xd, *yd];
                // whole steps only, the rest stays for the next move (0x435230)
                let mut n = [0i64; 4];
                for i in 0..4 {
                    n[i] = ((to[i] - now[i] as f64 * step[i]) / step[i]).trunc() as i64;
                    now[i] += n[i];
                }
                let tempo = to == pos && label.map_or(true, |l| l == L_TEMPO);
                pos = to;
                recs.push(Rec { label: label.take(), kind: RecKind::Move { tempo, t: *t, to, n } });
                continue;
            }
            // the trajectories end with the heat off; the original writes no such record
            Seg::Heat(0) if k == last && label.is_none() => continue,
            Seg::Heat(h) => format!("Hw:{}\n", h),
            Seg::Pause => "P:\n".to_string(),
            Seg::Foam(f) => format!("F:{}\n", f),
            Seg::Table(n) => format!("N:{}\n", n),
        };
        recs.push(Rec { label: label.take(), kind: RecKind::Line(line) });
    }
    if let Some(l) = label.take() {
        recs.push(Rec { label: Some(l), kind: RecKind::Line(String::new()) });
    }
    // 0x434600: the record after the current one goes when it is a move without steps; the
    // walk then steps on without looking at the record that took its place
    let is_rec = |r: &Rec| r.label.is_some() || matches!(r.kind, RecKind::Move { .. });
    let mut i = recs.iter().position(is_rec).unwrap_or(recs.len());
    while i + 1 < recs.len() {
        if matches!(recs[i + 1].kind, RecKind::Move { tempo: false, n: [0, 0, 0, 0], .. }) {
            recs.remove(i + 1);
        }
        if i + 1 < recs.len() {
            i += 1;
        }
    }
    let timer = table.timer_us / 1000.0; // 0x55db88, ms
    let mut s = String::new();
    for r in &recs {
        if let Some(l) = r.label {
            s += &format!("// {}\n", l);
        }
        match &r.kind {
            RecKind::Line(l) => s += l,
            RecKind::Move { tempo, t, to, n } => {
                s += &format!("T:{:.6} XG:{:.6} YG:{:.6} XD:{:.6} YD:{:.6}\n", t, to[0], to[1], to[2], to[3]);
                if !step_details {
                    continue;
                }
                let stream = if *tempo {
                    // the periods of a tempo record are not set by the original
                    s += "// VXG:0.000000 VYG:0.000000 VXD:0.000000 VYD:0.000000\n";
                    tempo_stream(t * 1000.0, timer, table.x.min_time_acc)
                } else {
                    // 0x435840 without a ramp: period = time / steps, the lowest step time when the time is zero
                    let per = |i: usize| -> f64 {
                        let ax = if i % 2 == 0 { &table.x } else { &table.y };
                        if n[i] == 0 {
                            0.0
                        } else if *t == 0.0 {
                            ax.min_time
                        } else {
                            t * 1000.0 / n[i].abs() as f64
                        }
                    };
                    s += &format!("// VXG:{:.6} VYG:{:.6} VXD:{:.6} VYD:{:.6}\n", per(0), per(1), per(2), per(3));
                    // bit pairs 0x40e780: Y axis 3 / 2, X axis 0xc / 8
                    let ax = |i: usize, plus: u8, minus: u8| axis_stream(n[i], per(i), timer, if n[i] > 0 { plus } else { minus });
                    let left = merge_streams(&ax(0, 0xc, 8), &ax(1, 3, 2), 0);
                    let right = merge_streams(&ax(2, 0xc, 8), &ax(3, 3, 2), 0);
                    merge_streams(&left, &right, 4)
                };
                s += &stream_lines(&stream);
            }
        }
    }
    s
}

/// Steps of one axis in one record (0x435840 at a constant period, 0x432100): the ideal
/// time grows by one period per step, a step waits the whole timer periods that fit between
/// it and the time already waited. Both times start at zero in every record (0x40e760).
/// A wait above 127 periods is cut in records of 127 without a step.
fn axis_stream(n: i64, period: f64, timer: f64, bits: u8) -> Vec<(u8, u8)> {
    let mut out = Vec::new();
    let (mut ideal, mut real) = (0.0f64, 0.0f64);
    for _ in 0..n.abs() {
        wait_record(&mut out, &mut ideal, &mut real, period, timer, bits);
    }
    out
}

fn wait_record(out: &mut Vec<(u8, u8)>, ideal: &mut f64, real: &mut f64, dt: f64, timer: f64, bits: u8) -> f64 {
    *ideal += dt;
    let mut ticks = ((*ideal - *real) / timer).trunc().max(0.0) as u64;
    let waited = ticks as f64 * timer;
    *real += waited;
    while ticks > 0x7f {
        out.push((0x7f, 0));
        ticks -= 0x7f;
    }
    out.push((ticks as u8, bits));
    waited
}

/// Wait record (0x435ee0): pieces of trunc(126 * timer) whole milliseconds, each one a wait
/// without a step; a last piece shorter than the lowest step time of the X axis gives none.
fn tempo_stream(ms: f64, timer: f64, min_time: f64) -> Vec<(u8, u8)> {
    let mut out = Vec::new();
    let chunk = (126.0 * timer).trunc(); // 0x517370
    if chunk < 1.0 {
        return out;
    }
    let (mut ideal, mut real) = (0.0f64, 0.0f64);
    let mut left = ms;
    while left > 0.0 {
        let dt = if chunk > left { left } else { chunk };
        left = if chunk > left { 0.0 } else { left - chunk };
        let mark = out.len();
        let waited = wait_record(&mut out, &mut ideal, &mut real, dt, timer, 0);
        if min_time > waited {
            out.truncate(mark);
        }
    }
    out
}

/// Two step streams put together on their waits (0x432670). The bits of `b` are moved up by
/// `shift`.
fn merge_streams(a: &[(u8, u8)], b: &[(u8, u8)], shift: u32) -> Vec<(u8, u8)> {
    let mut out = Vec::with_capacity(a.len() + b.len());
    let (mut i, mut j) = (0, 0);
    let mut wa = a.first().map_or(0, |r| r.0);
    let mut wb = b.first().map_or(0, |r| r.0);
    while i < a.len() && j < b.len() {
        if wa == wb {
            out.push((wa, a[i].1 | b[j].1 << shift));
            i += 1;
            j += 1;
            if j < b.len() {
                wb = b[j].0;
            }
            if i < a.len() {
                wa = a[i].0;
            }
        } else if wb < wa {
            out.push((wb, b[j].1 << shift));
            wa -= wb;
            j += 1;
            if j < b.len() {
                wb = b[j].0;
            }
        } else {
            out.push((wa, a[i].1));
            wb -= wa;
            i += 1;
            if i < a.len() {
                wa = a[i].0;
            }
        }
    }
    if i < a.len() {
        out.push((wa, a[i].1));
        out.extend_from_slice(&a[i + 1..]);
    }
    if j < b.len() {
        out.push((wb, b[j].1 << shift));
        out.extend(b[j + 1..].iter().map(|r| (r.0, r.1 << shift)));
    }
    out
}

/// Step detail lines of 0x432250: the timer periods to wait, then the steps in the order
/// YG XG YD XD. The packer of repeated records (0x436290, "Rep: p%d, r%d") returns at once
/// in this version, so no such line is ever written.
fn stream_lines(stream: &[(u8, u8)]) -> String {
    let mut s = String::new();
    for (wait, bits) in stream {
        s += &wait.to_string();
        for (sh, name) in [(0, "YG"), (2, "XG"), (4, "YD"), (6, "XD")] {
            match (bits >> sh) & 3 {
                2 => s += &format!(" -{name}"),
                3 => s += &format!(" +{name}"),
                _ => {}
            }
        }
        s.push('\n');
    }
    s
}

/// Read a .cut script without a file name and without the list of tables.
pub fn parse_cut(text: &str) -> Result<Trajectory, String> {
    parse_cut_script(text, "", None)
}

/// `%lf` of sscanf: blanks, then the longest number; the rest of the text is returned.
fn scan_f64(s: &str) -> Option<(f64, &str)> {
    let s = s.trim_start();
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let d0 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    let mut digits = i - d0;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let f0 = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        digits += i - f0;
    }
    if digits == 0 {
        return None;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut k = i + 1;
        if k < b.len() && (b[k] == b'+' || b[k] == b'-') {
            k += 1;
        }
        if k < b.len() && b[k].is_ascii_digit() {
            while k < b.len() && b[k].is_ascii_digit() {
                k += 1;
            }
            i = k;
        }
    }
    s[..i].parse::<f64>().ok().map(|v| (v, &s[i..]))
}

/// `T:%lf XG:%lf YG:%lf XD:%lf YD:%lf` (0x41f8e0): all five values or nothing.
fn scan_move(line: &str) -> Option<[f64; 5]> {
    let mut v = [0.0; 5];
    let mut rest = line;
    for (i, key) in ["T:", "XG:", "YG:", "XD:", "YD:"].iter().enumerate() {
        if i > 0 {
            rest = rest.trim_start();
        }
        rest = rest.strip_prefix(key)?;
        let (x, r) = scan_f64(rest)?;
        v[i] = x;
        rest = r;
    }
    Some(v)
}

/// Read a .cut script the way "Script Execution" does (0x41f210). Lines that start with
/// `//` are skipped. `Hw:` gives a heat record, `F:` the foam, `N:` the table, which must be
/// one of `tables` (10082), `P:` a pause. Any other line must be a move
/// `T: XG: YG: XD: YD:`, so the step lines of a file written with step details and empty
/// lines are read errors (10035 followed by 10034). The first move line only sets the
/// position; a later one that does not change the position is a wait ("Tempo"), the others
/// are moves labelled with the file and the line (10034).
pub fn parse_cut_script(text: &str, file: &str, tables: Option<&[String]>) -> Result<Trajectory, String> {
    let mut segs = Vec::new();
    let mut heat: i64 = 0;
    let mut pos: Option<[f64; 4]> = None;
    for (ln, line) in text.lines().enumerate() {
        let place = format!("Script file {}, line {}", file, ln + 1); // 10034
        if line.starts_with("//") {
            continue;
        }
        if let Some(h) = line.strip_prefix("Hw:") {
            // sscanf %d; a line without a number keeps the value before it
            let h = h.trim_start();
            let end = h.char_indices().find(|(i, c)| !(c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+')))).map_or(h.len(), |(i, _)| i);
            if let Ok(v) = h[..end].parse::<i64>() {
                heat = v;
            }
            if !(0..100).contains(&heat) {
                return Err(format!("Invalid power coefficient {}", heat)); // 10027, 0x45e1c0
            }
            segs.push(Seg::Heat(heat as u32));
        } else if let Some(f) = line.strip_prefix("F:") {
            segs.push(Seg::Foam(f.to_string()));
        } else if let Some(n) = line.strip_prefix("N:") {
            if let Some(t) = tables {
                if !t.iter().any(|x| x == n) {
                    return Err(format!("Table \"{}\" does not exist", n)); // 10082
                }
            }
            segs.push(Seg::Table(n.to_string()));
        } else if line.starts_with("P:") {
            segs.push(Seg::Pause);
        } else {
            let Some(v) = scan_move(line) else {
                return Err(format!("Read error\n{}", place)); // 10035
            };
            let to = [v[1], v[2], v[3], v[4]];
            match pos {
                // 0x436ef0: the first line is where the wire is
                None => {
                    if to != [0.0; 4] {
                        segs.push(Seg::Move { t: 0.0, xg: to[0], yg: to[1], xd: to[2], yd: to[3] });
                    }
                }
                Some(p) => {
                    // 0x4342d0
                    segs.push(Seg::Comment(if p == to { L_TEMPO.to_string() } else { place }));
                    segs.push(Seg::Move { t: v[0], xg: to[0], yg: to[1], xd: to[2], yd: to[3] });
                }
            }
            pos = Some(to);
        }
    }
    Ok(Trajectory { segs })
}

#[derive(Clone, Debug)]
pub struct GcodeOptions {
    pub letters: [char; 4],
    pub heat_scale: f64,
}

impl Default for GcodeOptions {
    fn default() -> Self {
        GcodeOptions { letters: ['X', 'Y', 'U', 'V'], heat_scale: 1.0 }
    }
}

/// 4-axis hot-wire G-code. Uses inverse time feed (G93) so every move takes exactly the
/// time of the .cut script, which keeps the root/tip synchronisation.
pub fn write_gcode(traj: &Trajectory, o: &GcodeOptions) -> String {
    let l = o.letters;
    let mut s = String::from("; HotWing hot wire cut\n; axes: left X/Y = ");
    s += &format!("{}{} , right X/Y = {}{}\nG21 ; mm\nG90 ; absolute\nG93 ; inverse time feed\n", l[0], l[1], l[2], l[3]);
    let mut pos = [0.0f64; 4];
    for seg in &traj.segs {
        match seg {
            Seg::Comment(c) => s += &format!("; {}\n", c.replace(['(', ')'], "")),
            Seg::Foam(f) => s += &format!("; foam: {}\n", f),
            Seg::Table(n) => s += &format!("; table: {}\n", n),
            Seg::Heat(h) => {
                if *h == 0 {
                    s += "M5 ; wire heat off\n";
                } else {
                    s += &format!("M3 S{:.0} ; wire heat {}%\n", *h as f64 * o.heat_scale, h);
                }
            }
            Seg::Pause => s += "M0 ; pause\n",
            Seg::Move { t, xg, yg, xd, yd } => {
                let np = [*xg, *yg, *xd, *yd];
                let moved = (0..4).any(|i| (np[i] - pos[i]).abs() > 1e-6);
                if !moved {
                    if *t > 1e-6 {
                        s += &format!("G4 P{:.3}\n", t);
                    }
                } else {
                    let f = 60.0 / t.max(1e-3);
                    s += &format!(
                        "G1 {}{:.4} {}{:.4} {}{:.4} {}{:.4} F{:.4}\n",
                        l[0], xg, l[1], yg, l[2], xd, l[3], yd, f
                    );
                }
                pos = np;
            }
        }
    }
    s += "M5\nG94\nM30\n";
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn plan_default_panel() {
        let p = Panel::default();
        let t = Table::default();
        let f = crate::config::Foam::named("x");
        let r = plan_panel(&p, &t, Some(&f), &CutOptions::default());
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert!(r.speed > 0.1);
        assert!(r.time > 0.0);
        // the reader of the original does not take the step lines (0x41f210)
        assert!(parse_cut(&write_cut(&r.traj, &t, true)).is_err());
        let back = parse_cut(&write_cut(&r.traj, &t, false)).unwrap();
        assert!(back.positions().len() > 10 && back.positions().len() <= r.traj.positions().len());
        let g = write_gcode(&r.traj, &GcodeOptions::default());
        assert!(g.contains("G93"));
    }
    #[test]
    fn spars_and_x_le() {
        let mut p = Panel::default();
        p.root.le_margin = 10.0;
        p.root.te_margin = 10.0;
        p.le_cut = LeCut::X;
        p.spars[0].active = true;
        p.spars[1].active = true;
        p.spars[1].kind = SparKind::UpperRound;
        p.spars[1].position = 30.0;
        p.sync();
        let t = Table::default();
        let f = crate::config::Foam::named("x");
        let r = plan_panel(&p, &t, Some(&f), &CutOptions::default());
        assert!(r.errors.is_empty(), "{:?}", r.errors);
        assert_eq!(r.root_path.len(), r.tip_path.len());
    }
}
