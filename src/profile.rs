//! Airfoil profiles: loading (.dat, .cor, .dxf), analysis (camber, thickness),
//! modification and smoothing.

use serde::{Deserialize, Serialize};

pub type P = [f64; 2];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Airfoil {
    pub name: String,
    /// Upper surface, leading edge (x=0) to trailing edge (x=1).
    pub upper: Vec<P>,
    /// Lower surface, leading edge to trailing edge.
    pub lower: Vec<P>,
    /// Complex shape mode: the raw sequence of points (one curve), normalised like the surfaces.
    #[serde(default)]
    pub curve: Vec<P>,
    /// Original file path (for information only).
    #[serde(default)]
    pub file: String,
}

impl Default for Airfoil {
    fn default() -> Self {
        default_profile()
    }
}

/// The built-in "NoName" profile: 3.528 % camber, 11.724 % thickness (values of the original's
/// default profile). Shape is a NACA-style section (estimated).
pub fn default_profile() -> Airfoil {
    naca4(0.03528, 0.4, 0.11724, "NoName")
}

pub fn naca4(m: f64, p: f64, t: f64, name: &str) -> Airfoil {
    let n = 40;
    let mut upper = Vec::new();
    let mut lower = Vec::new();
    for i in 0..=n {
        let beta = std::f64::consts::PI * i as f64 / n as f64;
        let x = 0.5 * (1.0 - beta.cos());
        let yt = 5.0 * t
            * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3)
                - 0.1036 * x.powi(4));
        let yc = if m == 0.0 {
            0.0
        } else if x < p {
            m / (p * p) * (2.0 * p * x - x * x)
        } else {
            m / ((1.0 - p) * (1.0 - p)) * ((1.0 - 2.0 * p) + 2.0 * p * x - x * x)
        };
        upper.push([x, yc + yt]);
        lower.push([x, yc - yt]);
    }
    let curve = closed_curve(&upper, &lower);
    Airfoil { name: name.to_string(), upper, lower, curve, file: String::new() }
}

/// Counter-clockwise curve: TE upper -> LE -> TE lower (the .cor order).
pub fn closed_curve(upper: &[P], lower: &[P]) -> Vec<P> {
    let mut c: Vec<P> = upper.iter().rev().cloned().collect();
    c.extend(lower.iter().skip(1).cloned());
    c
}

/// `sscanf("%f")` on the start of `s`: skips white space, takes the longest number, gives the
/// value in single precision (as the original stores it) and the rest of the text.
fn scan_float(s: &str) -> Option<(f64, &str)> {
    let t = s.trim_start_matches(|c: char| c == ' ' || ('\t'..='\r').contains(&c));
    let b = t.as_bytes();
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
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        let e0 = j;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        if j > e0 {
            i = j;
        }
    }
    let v: f64 = t[..i].parse().ok()?;
    Some((v as f32 as f64, &t[i..]))
}

/// Order the points of a coordinate file into one curve, trailing edge (upper surface) ->
/// leading edge -> trailing edge (lower surface), as the original does (0x40c210).
/// The first point decides:
/// - x not 0 and below 2: the points are already in that order (.cor / Selig layout);
/// - x 2 or more: the first pair gives the two point counts; the first block is reversed and
///   the second block follows from its second point;
/// - x = 0: two blocks that each start at x = 0; the second block starts at the next point
///   with x = 0. Same joining.
fn order_points(pts: &[P]) -> Vec<P> {
    let join = |a: &[P], b: &[P]| {
        let mut c: Vec<P> = a.iter().rev().cloned().collect();
        c.extend(b.iter().skip(1).cloned());
        c
    };
    let x0 = pts[0][0];
    if x0 != 0.0 && x0 < 2.0 {
        return pts.to_vec();
    }
    if x0 >= 2.0 {
        let n1 = x0 as usize;
        let n2 = pts[0][1].max(0.0) as usize;
        if 1 + n1 + n2 <= pts.len() {
            return join(&pts[1..1 + n1], &pts[1 + n1..1 + n1 + n2]);
        }
        // counts that do not fit: the original would read past its list; keep the file order
        return pts.to_vec();
    }
    let mut i = 1;
    while i < pts.len() && pts[i][0] != 0.0 {
        i += 1;
    }
    let mut j = 1;
    while i + j < pts.len() && pts[i + j][0] != 0.0 {
        j += 1;
    }
    let end = (i + j).min(pts.len());
    join(&pts[..i], &pts[i.min(end)..end])
}

/// Index of the leading edge in an ordered curve: the lowest x (0x40c4f0). Of two points with
/// the same lowest x the later one wins when its |y| is smaller than the y of the first.
fn leading_edge_index(c: &[P]) -> usize {
    let mut minx = 100.0;
    let mut miny = 0.0;
    let mut idx = 0;
    for (i, p) in c.iter().enumerate() {
        if p[0] < minx {
            minx = p[0];
            miny = p[1];
            idx = i;
        } else if p[0] == minx && p[1].abs() < miny {
            idx = i;
        }
    }
    idx
}

/// Load a .dat or .cor file with the rules of the original reader (0x40d590):
/// - lines of at most 127 characters, control characters at the end removed, empty lines skipped;
/// - a line read by `sscanf("%f %f")` is a point; any other line is the profile name (the
///   last such line wins); without a name line the name is the file name;
/// - fewer than 3 points: "Invalid .dat file" (message 10086);
/// - order of the points: see `order_points`; the leading edge is the point of lowest x.
pub fn load_coordinates(text: &str, file_name: &str) -> Result<Airfoil, String> {
    let mut name = String::new();
    let mut pts: Vec<P> = Vec::new();
    for raw in text.split('\n') {
        // CStdioFile::ReadString with a 127 character buffer: longer lines come in pieces
        let chars: Vec<char> = raw.chars().collect();
        for piece in chars.chunks(126) {
            let line: String = piece.iter().collect();
            let l = line.trim_end_matches(|c: char| (c as u32) < 0x20);
            if l.is_empty() {
                continue;
            }
            match scan_float(l).and_then(|(x, rest)| scan_float(rest).map(|(y, _)| [x, y])) {
                Some(p) => pts.push(p),
                None => name = l.to_string(),
            }
        }
    }
    if pts.len() <= 2 {
        return Err("Invalid .dat file".into());
    }
    if name.is_empty() {
        name = std::path::Path::new(file_name)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "NoName".into());
    }
    let curve = order_points(&pts);
    let le = leading_edge_index(&curve);
    let mut upper: Vec<P> = curve[..=le].to_vec();
    upper.reverse();
    let lower: Vec<P> = curve[le..].to_vec();
    if upper.len() < 2 || lower.len() < 2 {
        // the original has no check here; a profile with one surface cannot be used
        return Err("Invalid .dat file".into());
    }
    let mut a = Airfoil { name, upper, lower, curve, file: file_name.to_string() };
    a.normalise();
    Ok(a)
}

/// Read an HPGL plot file (.plt) as the original does (0x4571a0). Result in mm
/// (1 plotter unit = 0.025 mm), one curve. The caller refuses fewer than 3 points.
/// - commands are two letters; `;` and control characters before a command are skipped;
/// - `PU x,y`: pen up, the point is not kept;
/// - `PD x,y`: pen down, the point is kept unless it repeats the last point;
/// - `PA x,y`: the point is kept when the pen is down;
/// - only the first pair of a command is read;
/// - `PE`: values in base 32 (digits from `?`, last digit from `_`), each value halved,
///   taken as x then y; `;` ends the command (0x457750);
/// - `IN`, `IP`, `RO`, `SP`, `FT` and unknown commands: no effect.
pub fn load_hpgl(data: &[u8]) -> Vec<P> {
    const UNIT: f64 = 0.025;
    let mut out: Vec<P> = Vec::new();
    let mut pen_up = true;
    let mut at = 0usize;
    // fscanf("%d"): white space, sign, digits
    fn int(d: &[u8], at: &mut usize) -> Option<i32> {
        let mut i = *at;
        while i < d.len() && (d[i] == b' ' || (9..=13).contains(&d[i])) {
            i += 1;
        }
        let s = i;
        if i < d.len() && (d[i] == b'+' || d[i] == b'-') {
            i += 1;
        }
        let d0 = i;
        while i < d.len() && d[i].is_ascii_digit() {
            i += 1;
        }
        if i == d0 {
            return None;
        }
        *at = i;
        std::str::from_utf8(&d[s..i]).ok()?.parse::<i64>().ok().map(|v| v as i32)
    }
    fn pair(d: &[u8], at: &mut usize) -> Option<P> {
        let x = int(d, at)?;
        *at += 1; // the separator
        let y = int(d, at)?;
        Some([x as f64 * UNIT, y as f64 * UNIT])
    }
    // text mode of the C library: Ctrl-Z ends the file
    let data = match data.iter().position(|&c| c == 0x1a) {
        Some(i) => &data[..i],
        None => data,
    };
    loop {
        // `char` is signed in the original: bytes from 0x80 are skipped too, 0xFF reads as EOF
        while at < data.len() && data[at] != 0xff && (data[at] == b';' || data[at] < 0x20 || data[at] >= 0x80) {
            at += 1;
        }
        if at + 1 >= data.len() || data[at] == 0xff || data[at + 1] == 0 {
            break;
        }
        let cmd = [data[at], data[at + 1]];
        at += 2;
        match &cmd {
            b"PE" => {
                let mut x_next = true;
                let mut x = 0.0;
                while at < data.len() {
                    let c = data[at];
                    at += 1;
                    match c {
                        b';' => break,
                        b'7' | b':' | b'<' | b'=' | b'>' => continue,
                        _ => {}
                    }
                    let mut c = c as i8 as i32;
                    let mut mult: i32 = 1;
                    let mut val: i32 = 0;
                    let mut eof = false;
                    while c < 0x5f {
                        val = val.wrapping_add((c - 0x3f).wrapping_mul(mult));
                        if at >= data.len() {
                            eof = true;
                            break;
                        }
                        c = data[at] as i8 as i32;
                        at += 1;
                        mult = mult.wrapping_shl(5);
                    }
                    if eof {
                        break;
                    }
                    val = val.wrapping_add((c - 0x5f).wrapping_mul(mult)) / 2;
                    if x_next {
                        x = val as f64 * UNIT;
                        x_next = false;
                    } else {
                        out.push([x, val as f64 * UNIT]);
                        x_next = true;
                    }
                }
            }
            b"IP" => {
                for _ in 0..4 {
                    if int(data, &mut at).is_none() {
                        break;
                    }
                    if at < data.len() && data[at] == b',' {
                        at += 1;
                    }
                }
            }
            b"RO" | b"SP" | b"FT" => {
                let _ = int(data, &mut at);
            }
            b"PU" => {
                if pair(data, &mut at).is_some() {
                    pen_up = true;
                }
            }
            b"PD" => {
                if let Some(p) = pair(data, &mut at) {
                    if out.last().map(|q| *q != p).unwrap_or(true) {
                        out.push(p);
                    }
                    pen_up = false;
                }
            }
            b"PA" => {
                if !pen_up {
                    if let Some(p) = pair(data, &mut at) {
                        out.push(p);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn bounds_x(p: &[P]) -> (f64, f64) {
    let mut a = f64::MAX;
    let mut b = f64::MIN;
    for q in p {
        a = a.min(q[0]);
        b = b.max(q[0]);
    }
    (a, b)
}

impl Airfoil {
    /// Bring x into 0..1, sort each surface LE -> TE, make the upper surface the higher one.
    pub fn normalise(&mut self) {
        let mut all = self.upper.clone();
        all.extend(self.lower.iter().cloned());
        let (minx, maxx) = bounds_x(&all);
        let c = (maxx - minx).max(1e-9);
        let f = |p: &P| [(p[0] - minx) / c, p[1] / c];
        self.upper = self.upper.iter().map(f).collect();
        self.lower = self.lower.iter().map(f).collect();
        self.curve = self.curve.iter().map(f).collect();
        if self.upper.first().map(|p| p[0]).unwrap_or(0.0) > self.upper.last().map(|p| p[0]).unwrap_or(1.0) {
            self.upper.reverse();
        }
        if self.lower.first().map(|p| p[0]).unwrap_or(0.0) > self.lower.last().map(|p| p[0]).unwrap_or(1.0) {
            self.lower.reverse();
        }
        let mu: f64 = self.upper.iter().map(|p| p[1]).sum::<f64>() / self.upper.len().max(1) as f64;
        let ml: f64 = self.lower.iter().map(|p| p[1]).sum::<f64>() / self.lower.len().max(1) as f64;
        if ml > mu {
            std::mem::swap(&mut self.upper, &mut self.lower);
        }
        if self.curve.len() < 3 {
            self.curve = closed_curve(&self.upper, &self.lower);
        }
    }

    /// Union of the x stations of both surfaces.
    pub fn stations(&self) -> Vec<f64> {
        let mut xs: Vec<f64> = self.upper.iter().chain(self.lower.iter()).map(|p| p[0]).collect();
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        xs.dedup_by(|a, b| (*a - *b).abs() < 1e-7);
        xs
    }

    /// Complex shape (no wing panel): one curve, no upper and lower surface. `curve` holds the
    /// points of the profile object as the original keeps and stores them, `upper` the point
    /// list of the section (0x44ea40 with 0) and `lower` is empty.
    pub fn is_complex(&self) -> bool {
        self.lower.is_empty() && !self.upper.is_empty()
    }

    /// The curve that is drawn and cut, in cutting order "top first": for a complex shape the
    /// section list walked from its last point to its first (0x43a800), else `curve`.
    pub fn outline(&self) -> Vec<P> {
        if self.is_complex() {
            self.upper.iter().rev().cloned().collect()
        } else {
            self.curve.clone()
        }
    }

    /// (max camber, max thickness) as fractions of the chord.
    pub fn camber_thickness(&self) -> (f64, f64) {
        if self.is_complex() {
            return (0.0, 0.0);
        }
        let mut cmb: f64 = 0.0;
        let mut thk: f64 = 0.0;
        for x in self.stations() {
            let yu = interp(&self.upper, x);
            let yl = interp(&self.lower, x);
            let m = 0.5 * (yu + yl);
            if m.abs() > cmb.abs() {
                cmb = m;
            }
            thk = thk.max(yu - yl);
        }
        (cmb, thk)
    }

    /// New profile with given camber and thickness (fractions). Mean line and thickness
    /// distribution are scaled separately.
    pub fn with_camber_thickness(&self, cmb: f64, thk: f64) -> Airfoil {
        let (c0, t0) = self.camber_thickness();
        let tf = if t0.abs() > 1e-9 { thk / t0 } else { 1.0 };
        let mean = |x: f64| 0.5 * (interp(&self.upper, x) + interp(&self.lower, x));
        let half = |x: f64| 0.5 * (interp(&self.upper, x) - interp(&self.lower, x));
        let new_mean = |x: f64| {
            if c0.abs() > 1e-6 {
                mean(x) * cmb / c0
            } else {
                // flat mean line: add a parabolic camber with the requested maximum at 40 %
                let p = 0.4;
                let yc = if x < p {
                    (2.0 * p * x - x * x) / (p * p)
                } else {
                    ((1.0 - 2.0 * p) + 2.0 * p * x - x * x) / ((1.0 - p) * (1.0 - p))
                };
                mean(x) + cmb * yc
            }
        };
        let upper = self.upper.iter().map(|p| [p[0], new_mean(p[0]) + half(p[0]) * tf]).collect();
        let lower = self.lower.iter().map(|p| [p[0], new_mean(p[0]) - half(p[0]) * tf]).collect();
        let mut a = Airfoil { name: self.name.clone(), upper, lower, curve: Vec::new(), file: self.file.clone() };
        a.curve = closed_curve(&a.upper, &a.lower);
        a
    }

    /// Smoothed copy (Catmull-Rom through the points, 3 sub-points per segment).
    pub fn smoothed(&self) -> Airfoil {
        let mut a = self.clone();
        a.upper = catmull(&self.upper, 3);
        a.lower = catmull(&self.lower, 3);
        a.curve = closed_curve(&a.upper, &a.lower);
        a
    }

    pub fn mean_line(&self) -> Vec<P> {
        self.stations()
            .into_iter()
            .map(|x| [x, 0.5 * (interp(&self.upper, x) + interp(&self.lower, x))])
            .collect()
    }

    pub fn to_dat(&self) -> String {
        let mut s = format!("{}\n", self.name);
        for p in &self.upper {
            s += &format!("{:.7} {:.7}\n", p[0], p[1]);
        }
        for p in &self.lower {
            s += &format!("{:.7} {:.7}\n", p[0], p[1]);
        }
        s
    }
}

pub fn catmull(p: &[P], sub: usize) -> Vec<P> {
    if p.len() < 3 {
        return p.to_vec();
    }
    let mut out = Vec::new();
    for i in 0..p.len() - 1 {
        let p0 = if i == 0 { p[0] } else { p[i - 1] };
        let p1 = p[i];
        let p2 = p[i + 1];
        let p3 = if i + 2 < p.len() { p[i + 2] } else { p[i + 1] };
        for k in 0..sub {
            let t = k as f64 / sub as f64;
            let t2 = t * t;
            let t3 = t2 * t;
            let f = |a: f64, b: f64, c: f64, d: f64| {
                0.5 * ((2.0 * b) + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2
                    + (-a + 3.0 * b - 3.0 * c + d) * t3)
            };
            out.push([f(p0[0], p1[0], p2[0], p3[0]), f(p0[1], p1[1], p2[1], p3[1])]);
        }
    }
    out.push(*p.last().unwrap());
    out
}

/// Linear interpolation of y at x along a surface sorted by x.
pub fn interp(s: &[P], x: f64) -> f64 {
    if s.is_empty() {
        return 0.0;
    }
    if x <= s[0][0] {
        return s[0][1];
    }
    for w in s.windows(2) {
        let (a, b) = (w[0], w[1]);
        if x <= b[0] {
            let d = b[0] - a[0];
            if d.abs() < 1e-12 {
                return b[1];
            }
            return a[1] + (b[1] - a[1]) * (x - a[0]) / d;
        }
    }
    s.last().unwrap()[1]
}

// ------------------------------------------------------------------ DXF (0x444bc0, 0x443c30)

/// Lines of a text file as `fgets` gives them (line end removed).
struct DxfLines<'a> {
    it: std::str::Lines<'a>,
}

impl<'a> DxfLines<'a> {
    fn new(text: &'a str) -> Self {
        DxfLines { it: text.lines() }
    }
    fn next(&mut self) -> Option<&'a str> {
        self.it.next()
    }
}

/// `sscanf("%d")`: None when the line does not start with a number (the variable keeps its value).
fn scan_int(s: &str) -> Option<i32> {
    let t = s.trim_start_matches(|c: char| c == ' ' || ('\t'..='\r').contains(&c));
    let b = t.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let d0 = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i == d0 {
        return None;
    }
    t[..i].parse::<i64>().ok().map(|v| v as i32)
}

/// `sscanf("%s")`: the first word of the line.
fn scan_word(s: &str) -> Option<&str> {
    s.split_ascii_whitespace().next()
}

/// `sscanf("%f")` into a `float` that keeps its value when the line has no number.
fn scan_f32(s: &str, v: &mut f32) {
    if let Some((x, _)) = scan_float(s) {
        *v = x as f32;
    }
}

/// The start of a DXF file up to the first entity (same code in 0x444bc0 and 0x443c30): pairs
/// of lines up to the first group code 0 or the value SECTION, then pairs up to the value
/// ENTITIES, then one pair more. Returns the value of that pair (the first entity name);
/// None when the file ends before.
fn dxf_to_entities(l: &mut DxfLines) -> Option<String> {
    let mut code = 0;
    let mut name = String::new();
    let pair = |l: &mut DxfLines, code: &mut i32, name: &mut String| -> bool {
        if let Some(c) = l.next().and_then(scan_int) {
            *code = c;
        }
        match l.next() {
            Some(v) => {
                if let Some(w) = scan_word(v) {
                    *name = w.to_string();
                }
                true
            }
            None => false,
        }
    };
    loop {
        if !pair(l, &mut code, &mut name) {
            return None;
        }
        if code == 0 || name.starts_with("SECTION") {
            break;
        }
    }
    loop {
        if !pair(l, &mut code, &mut name) {
            return None;
        }
        if name.starts_with("ENTITIES") {
            break;
        }
    }
    pair(l, &mut code, &mut name);
    Some(name)
}

/// Element of the list that the DXF reader builds (classes DxfDte 0x447df0 and DxfCircle
/// 0x448020): its start point and the points that follow it.
struct DxfElem {
    start: P,
    /// points 1.. of the element (0x447c10 / 0x448140): the end of a line; the points of an arc
    rest: Vec<P>,
}

/// State of the DXF reader 0x444bc0 that its vertex reader 0x4454d0 shares.
#[derive(Default)]
struct DxfRead {
    /// points counted while reading; decides "more than 2 points"
    arr: Vec<P>,
    elems: Vec<DxfElem>,
    /// a bulge (group 42) waits for the next point
    bulge: bool,
    /// half of the arc angle of that bulge: 2 * atan(bulge)
    angle: f64,
    /// a previous point is known for a line element
    have_prev: bool,
    px: f32,
    py: f32,
}

/// The points 1.. of an arc element from (x1, y1) to (x2, y2) (0x444860, 0x448020, 0x448140);
/// `a` = 2 * atan(bulge). The element has m = 4 * trunc(radius * a) points (one for each
/// 0.5 mm of arc, rounded down to a multiple of 4), its first point is the start. Fewer than
/// 2 points: no point at all, the arc is then a straight line to the next element.
fn dxf_arc_points(x1: f32, y1: f32, x2: f32, y2: f32, a: f64) -> Vec<P> {
    const PI10: f64 = 3.1415926535; // constant at 0x517980
    let dx = (x1 as f64 - x2 as f64) / 2.0;
    let dy = (y1 as f64 - y2 as f64) / 2.0;
    let d = (dy * dy + dx * dx).sqrt();
    let r = d / a.sin();
    let m = ((r * a) as i32).wrapping_shl(2);
    if d == 0.0 || m < 2 {
        return Vec::new();
    }
    let ang = (dy / d).acos();
    let (phi0, s) = if x1 <= x2 { (ang - a, -1.0) } else { ((PI10 - ang) - a, 1.0) };
    let cx = -s * phi0.cos() * r + x1 as f64;
    let cy = -s * phi0.sin() * r + y1 as f64;
    (1..m)
        .map(|k| {
            let phi = (k as f64 * a + k as f64 * a) / (m - 1) as f64 + phi0;
            [phi.cos() * r * s + cx, phi.sin() * r * s + cy]
        })
        .collect()
}

/// Points of the arc of a polyline bulge between `p` and `q`, without `p`; the last point is
/// the computed end of the arc. See `dxf_arc_points` for the number of points.
pub fn bulge_points(p: P, q: P, bulge: f64) -> Vec<P> {
    let a = (bulge as f32 as f64).atan() * 2.0;
    dxf_arc_points(p[0] as f32, p[1] as f32, q[0] as f32, q[1] as f32, a)
}

impl DxfRead {
    fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32) {
        self.elems.push(DxfElem { start: [x1 as f64, y1 as f64], rest: vec![[x2 as f64, y2 as f64]] });
    }

    /// 0x444860: the arc counts m - 1 points while reading and adds an arc element.
    fn arc(&mut self, x1: f32, y1: f32, x2: f32, y2: f32) {
        let rest = dxf_arc_points(x1, y1, x2, y2, self.angle);
        // while reading m - 1 points are counted too (0x444860; their values are not used)
        self.arr.extend(rest.iter().cloned());
        self.elems.push(DxfElem { start: [x1 as f64, y1 as f64], rest });
    }

    /// The group codes of one LINE, VERTEX or LWPOLYLINE up to the next group code 0 (0x4454d0).
    /// False when the file ended.
    fn vertex(&mut self, l: &mut DxfLines) -> bool {
        let (mut x, mut y) = (0.0f32, 0.0f32);
        let mut seen = false;
        let mut code = -1;
        loop {
            let Some(line) = l.next() else { return false };
            if let Some(c) = scan_int(line) {
                code = c;
            }
            match code {
                0 => {
                    if seen {
                        self.px = x;
                        self.py = y;
                        self.have_prev = true;
                    }
                    return true;
                }
                10 => {
                    if seen {
                        self.px = x;
                        self.py = y;
                        self.have_prev = true;
                    }
                    seen = true;
                    let Some(v) = l.next() else { return false };
                    scan_f32(v, &mut x);
                }
                11 => {
                    let Some(v) = l.next() else { return false };
                    scan_f32(v, &mut self.px);
                }
                20 => {
                    let Some(v) = l.next() else { return false };
                    scan_f32(v, &mut y);
                    if self.bulge {
                        self.bulge = false;
                        self.have_prev = false;
                        self.arc(self.px, self.py, x, y);
                    } else if self.have_prev {
                        self.have_prev = false;
                        self.line(self.px, self.py, x, y);
                    }
                    self.arr.push([x as f64, y as f64]);
                }
                21 => {
                    let Some(v) = l.next() else { return false };
                    scan_f32(v, &mut self.py);
                    self.line(x, y, self.px, self.py);
                }
                42 => {
                    self.bulge = true;
                    let Some(v) = l.next() else { return false };
                    let mut b = 0.0f32;
                    scan_f32(v, &mut b);
                    self.angle = (b as f64).atan() * 2.0;
                }
                70 => {
                    // closed flag of a LWPOLYLINE: stored by the original, never used
                    if l.next().is_none() {
                        return false;
                    }
                }
                1002 => loop {
                    let Some(v) = l.next() else { return false };
                    if v.starts_with('}') {
                        break;
                    }
                },
                _ => {
                    if l.next().is_none() {
                        return false;
                    }
                }
            }
        }
    }

    /// The entities of the file (main loop of 0x444bc0).
    fn entities(&mut self, l: &mut DxfLines, mut name: String) {
        let mut closed = false;
        loop {
            self.have_prev = false;
            if name.starts_with("LINE") {
                self.bulge = false;
                if !self.vertex(l) {
                    return;
                }
            }
            if name.starts_with("LWPOLYLINE") || name.starts_with("POLYLINE") {
                let first = self.arr.len();
                if name.starts_with("POLYLINE") {
                    let mut code = -1;
                    let mut flag = 0;
                    loop {
                        let Some(line) = l.next() else { return };
                        if let Some(c) = scan_int(line) {
                            code = c;
                        }
                        if code == 0 {
                            break;
                        }
                        let Some(v) = l.next() else { return };
                        if code == 70 {
                            if let Some(f) = scan_int(v) {
                                flag = f;
                            }
                            closed = flag == 1;
                        }
                    }
                }
                let mut lw = false;
                loop {
                    let line = loop {
                        let Some(line) = l.next() else { return };
                        if ["VERTEX", "SEQEND", "AcDbPolyline", "AcDbSpline"].iter().any(|k| line.starts_with(k)) {
                            break line;
                        }
                    };
                    if line.starts_with("AcDbPolyline") {
                        lw = true;
                        break;
                    }
                    if line.starts_with("VERTEX") && !self.vertex(l) {
                        return;
                    }
                    if line.starts_with("SEQEND") {
                        break;
                    }
                }
                if lw {
                    // up to the group code 90 (number of vertices), its value, then the vertices
                    let mut code = -1;
                    loop {
                        let Some(line) = l.next() else { return };
                        if let Some(c) = scan_int(line) {
                            code = c;
                        }
                        if code == 90 {
                            break;
                        }
                    }
                    if l.next().is_none() || !self.vertex(l) {
                        return;
                    }
                } else {
                    let mut code = -1;
                    loop {
                        let Some(line) = l.next() else { return };
                        if let Some(c) = scan_int(line) {
                            code = c;
                        }
                        if code == 0 {
                            break;
                        }
                        if l.next().is_none() {
                            return;
                        }
                    }
                }
                if closed {
                    closed = false;
                    // closed POLYLINE (flag 70 = 1): a line back to its first point; with a
                    // bulge on the last vertex an arc element as well
                    if let Some(f) = self.arr.get(first).cloned() {
                        let (fx, fy) = (f[0] as f32, f[1] as f32);
                        self.line(self.px, self.py, fx, fy);
                        if self.bulge {
                            self.arc(self.px, self.py, fx, fy);
                        }
                        self.arr.push(f);
                    }
                }
            }
            // the original loops for ever on a file without ENDSEC; here the end of file ends it
            let Some(line) = l.next() else { return };
            if let Some(w) = scan_word(line) {
                name = w.to_string();
            }
            if name.starts_with("ENDSEC") {
                return;
            }
        }
    }

    /// The point list made from the elements after reading (0x4479d0, 0x447a20): the start of
    /// an element when it is not the last point, then its other points.
    fn points(&self) -> Vec<P> {
        if self.elems.is_empty() {
            return self.arr.clone();
        }
        let mut out: Vec<P> = Vec::new();
        for e in &self.elems {
            if out.last() != Some(&e.start) {
                out.push(e.start);
            }
            out.extend(e.rest.iter().cloned());
        }
        out
    }
}

/// Read a 2D DXF as the original does (0x444bc0). Returns the points in drawing units (mm).
/// - the file is read line by line; entities LINE, POLYLINE (VERTEX ... SEQEND) and LWPOLYLINE
///   (from its `AcDbPolyline` marker; group 90 must come before the vertices) are used;
/// - co-ordinates are read in single precision;
/// - a bulge (group 42, also 0) makes an arc element between its vertex and the next one, see
///   `dxf_arc_points`; an arc of fewer than 2 points adds nothing;
/// - flag 70 = 1 of a POLYLINE closes it; the flag of a LWPOLYLINE is not used;
/// - the file is refused (message 10090) unless more than 2 points were counted while reading
///   (vertices, LINE starts, arc points).
pub fn load_dxf(text: &str) -> Result<Vec<P>, String> {
    let mut l = DxfLines::new(text);
    let mut rd = DxfRead::default();
    if let Some(name) = dxf_to_entities(&mut l) {
        rd.entities(&mut l, name);
    }
    if rd.arr.len() <= 2 {
        return Err("Invalid Dxf file. HotWing only recognizes Dxf files containing a single polyline file.".into());
    }
    Ok(rd.points())
}

/// Result of the "Dxf 3D file" reader.
pub struct Dxf3d {
    /// outline at the first Z (corner 1 of each face), drawing units
    pub root: Vec<P>,
    /// outline at the second Z (corner 4 of each face)
    pub tip: Vec<P>,
    /// Z of corner 4 minus Z of corner 1 of the first face
    pub span: f64,
    /// number of faces counted (plus 1 when the outline was closed); the import needs more than 2
    pub count: i32,
}

/// True when the text holds a 3DFACE entity (a line that starts with that name).
pub fn dxf_has_3dface(text: &str) -> bool {
    text.lines().any(|l| l.split_ascii_whitespace().next().map(|w| w.starts_with("3DFACE")).unwrap_or(false))
}

/// Read a DXF made of 3DFACE entities, a ruled surface between two outlines (0x443c30).
/// Each face gives one point of both outlines: corner 1 (groups 10, 20) goes to the first,
/// corner 4 (13, 23) to the second. Z of corner 1 (30) and of corner 4 (33) must stay the same
/// to 0.01 for all faces: another Z at corner 1 starts the count again at 0, another Z at
/// corner 4 makes this face number 0. Corners 2 and 3 are kept for the first face only: when
/// they are equal to the last points of the outlines, the first points are added again at the
/// end (closed outline).
pub fn load_dxf_3d(text: &str) -> Dxf3d {
    let mut l = DxfLines::new(text);
    let mut a: Vec<P> = Vec::new();
    let mut b: Vec<P> = Vec::new();
    let mut span = 0.0;
    let mut n: i32 = 0;
    let (mut x10, mut y20, mut x13, mut y23) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let (mut x11, mut y21, mut x12, mut y22) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let (mut z0, mut zt) = (0.0f32, 0.0f32);
    let cent = |z: f32| ((z as f64 * 100.0) as f32 as f64).floor();
    let set = |v: &mut Vec<P>, n: i32, p: P| {
        v.resize(n.max(0) as usize + 1, [0.0, 0.0]);
        v[n.max(0) as usize] = p;
    };
    if let Some(mut name) = dxf_to_entities(&mut l) {
        'file: loop {
            if name.starts_with("3DFACE") {
                let mut code = -1;
                loop {
                    let Some(line) = l.next() else { break 'file };
                    if let Some(c) = scan_int(line) {
                        code = c;
                    }
                    if code == 0 {
                        break;
                    }
                    let Some(v) = l.next() else { break 'file };
                    match code {
                        10 => scan_f32(v, &mut x10),
                        11 if n == 0 => scan_f32(v, &mut x11),
                        12 if n == 0 => scan_f32(v, &mut x12),
                        13 => scan_f32(v, &mut x13),
                        20 => {
                            scan_f32(v, &mut y20);
                            set(&mut a, n, [x10 as f64, y20 as f64]);
                        }
                        21 if n == 0 => scan_f32(v, &mut y21),
                        22 if n == 0 => scan_f32(v, &mut y22),
                        23 => {
                            scan_f32(v, &mut y23);
                            set(&mut b, n, [x13 as f64, y23 as f64]);
                        }
                        30 => {
                            let mut z = 0.0f32;
                            scan_f32(v, &mut z);
                            if n == 0 {
                                z0 = z;
                            } else if cent(z) != cent(z0) {
                                n = 0;
                            }
                        }
                        33 => {
                            let mut z = 0.0f32;
                            scan_f32(v, &mut z);
                            if n == 0 {
                                zt = z;
                                span = zt as f64 - z0 as f64;
                            } else if cent(z) != cent(zt) {
                                n = -1;
                            }
                            n += 1;
                        }
                        _ => {}
                    }
                }
            }
            let Some(line) = l.next() else { break };
            if let Some(w) = scan_word(line) {
                name = w.to_string();
            }
            if name.starts_with("ENDSEC") {
                break;
            }
        }
    }
    if n != 0 {
        let k = n as usize - 1;
        if let (Some(pa), Some(pb)) = (a.get(k).cloned(), b.get(k).cloned()) {
            if x11 as f64 == pa[0] && y21 as f64 == pa[1] && x12 as f64 == pb[0] && y22 as f64 == pb[1] {
                let (fa, fb) = (a[0], b[0]);
                set(&mut a, n, fa);
                set(&mut b, n, fb);
                n += 1;
            }
        }
    }
    Dxf3d { root: a, tip: b, span, count: n }
}

/// The DXF file of "Export / Root profile" and "Export / Tip profile" (0x4445f0): one
/// POLYLINE on layer "export". `upper` and `lower` are the two point lists of the section
/// (fractions of the chord, leading edge first), written in mm. A wing panel gives the upper
/// list from its last point to its first, then the whole lower list. Without wing panel only
/// the upper list is written that way, then its last point once more (handle ffffffff).
pub fn dxf_polyline(upper: &[P], lower: &[P], chord: f64, wing: bool) -> String {
    let mut s = String::from("  0\nSECTION\n  2\nENTITIES\n  0\nPOLYLINE\n  8\nexport\n 66\n 1\n  0\n");
    let mut vertex = |s: &mut String, handle: u32, p: &P| {
        s.push_str(&format!("VERTEX\n  5\n  {:x}\n  8\nexport\n", handle));
        s.push_str(&format!(" 10\n{:.6}\n", p[0] * chord));
        s.push_str(&format!(" 20\n{:.6}\n", p[1] * chord));
        s.push_str(" 30\n0.0\n  0\n");
    };
    let mut handle = 0u32;
    for p in upper.iter().rev() {
        vertex(&mut s, handle, p);
        handle += 1;
    }
    if wing {
        for p in lower {
            vertex(&mut s, handle, p);
            handle += 1;
        }
    } else if let Some(p) = upper.last() {
        // the original reads the list without a size check; an empty list is skipped here
        vertex(&mut s, 0xffff_ffff, p);
    }
    s.push_str("SEQEND\n 0\nENDSEC\n 0\nEOF\n");
    s
}

/// A shape read from a DXF or HPGL file by the profile loader (0x40d590).
pub struct ImportedShape {
    /// the points, scaled by `normalise_shape`
    pub points: Vec<P>,
    /// width of the drawing (mm): the chord the import gives to the section (0x44d810)
    pub chord: f64,
}

/// Read a `.plt` (HPGL) or `.dxf` file as the profile loader of the original does (0x40d590,
/// 0x40dbf0, 0x40dba0): read the points, scale them (0x40dc40), refuse fewer than 3 points
/// (message 10090 for DXF; 10104 for HPGL, which has no text in the string table).
pub fn import_shape(bytes: &[u8], plt: bool) -> Result<ImportedShape, String> {
    let mut points = if plt {
        let v = load_hpgl(bytes);
        if v.len() <= 2 {
            return Err("Invalid .dat file".into());
        }
        v
    } else {
        load_dxf(&String::from_utf8_lossy(bytes))?
    };
    let (chord, _, _, _) = normalise_shape(&mut points);
    Ok(ImportedShape { points, chord })
}

/// Scale a point list as the original does after reading a DXF or HPGL file (0x40dc40):
/// x = (x - lowest x) / width, y = (y - y of the first point with the lowest x) / width.
/// Returns (width, height, lowest x, lowest y) of the points before scaling; a width of 0
/// leaves the points as they are.
pub fn normalise_shape(pts: &mut [P]) -> (f64, f64, f64, f64) {
    let (mut maxx, mut maxy, mut minx, mut miny) = (f64::MIN, f64::MIN, f64::MAX, f64::MAX);
    let mut y_at_minx = 0.0;
    for p in pts.iter() {
        maxx = maxx.max(p[0]);
        maxy = maxy.max(p[1]);
        miny = miny.min(p[1]);
        if p[0] < minx {
            minx = p[0];
            y_at_minx = p[1];
        }
    }
    let width = maxx - minx;
    if width != 0.0 {
        for p in pts.iter_mut() {
            p[0] = (p[0] - minx) / width;
            p[1] = (p[1] - y_at_minx) / width;
        }
    }
    (width, maxy - miny, minx, miny)
}

/// Point list of a section without wing panel, from the points of its profile (0x44ea40 with
/// 0): the order is reversed, the lowest y becomes 0, a point equal to its neighbour is
/// removed; `closed` (section +0x1c0) puts a copy of the last point in front.
pub fn section_points(profile: &[P], closed: bool) -> Vec<P> {
    let mut v: Vec<P> = profile.iter().rev().cloned().collect();
    let miny = v.iter().fold(f64::MAX, |a, p| if p[1] <= a { p[1] } else { a });
    for p in v.iter_mut() {
        p[1] -= miny;
    }
    v.dedup();
    if closed {
        if let Some(l) = v.last().cloned() {
            v.insert(0, l);
        }
    }
    v
}

/// Complex shape from the scaled points of a profile (see `Airfoil::is_complex`).
pub fn complex_airfoil(profile: Vec<P>, name: &str, closed: bool) -> Airfoil {
    Airfoil { name: name.into(), upper: section_points(&profile, closed), lower: Vec::new(), curve: profile, file: String::new() }
}

/// Profile from the points of a DXF / HPGL file (drawing units), as the profile loader of the
/// original builds it (0x40d590 then 0x44ea40): the points are scaled by `normalise_shape`;
/// `wing` = true splits them at the point of lowest x into upper and lower surface (0x40c4f0),
/// `wing` = false gives a complex shape (see `Airfoil::is_complex`). The chord of the section
/// is not set here (the drawing width, `normalise_shape`).
pub fn airfoil_from_curve(pts: &[P], name: &str, wing: bool) -> Airfoil {
    let mut curve = pts.to_vec();
    normalise_shape(&mut curve);
    if !wing {
        return complex_airfoil(curve, name, false);
    }
    let le = leading_edge_index(&curve);
    let mut upper: Vec<P> = curve[..=le.min(curve.len().saturating_sub(1))].to_vec();
    upper.reverse();
    let lower: Vec<P> = curve[le.min(curve.len())..].to_vec();
    let mut af = Airfoil { name: name.into(), upper, lower, curve, file: String::new() };
    if af.upper.len() >= 2 && af.lower.len() >= 2 {
        af.normalise();
    }
    af
}

/// Signed area (positive = counter clockwise).
pub fn signed_area(c: &[P]) -> f64 {
    let mut a = 0.0;
    for i in 0..c.len() {
        let p = c[i];
        let q = c[(i + 1) % c.len()];
        a += p[0] * q[1] - q[0] * p[1];
    }
    a / 2.0
}

pub fn centroid(c: &[P]) -> P {
    let n = c.len().max(1) as f64;
    [c.iter().map(|p| p[0]).sum::<f64>() / n, c.iter().map(|p| p[1]).sum::<f64>() / n]
}

/// Radial alignment: resample two shapes so both have points at the same angles around
/// their own centres (union of both point angles). Output is counter clockwise.
pub fn radial_align(a: &[P], b: &[P]) -> (Vec<P>, Vec<P>) {
    let prep = |s: &[P]| -> (P, Vec<P>) {
        let mut v = s.to_vec();
        if signed_area(&v) < 0.0 {
            v.reverse();
        }
        (centroid(&v), v)
    };
    let (ca, va) = prep(a);
    let (cb, vb) = prep(b);
    let ang = |c: P, p: &P| {
        let t = (p[1] - c[1]).atan2(p[0] - c[0]);
        if t < 0.0 { t + std::f64::consts::TAU } else { t }
    };
    let mut angles: Vec<f64> = va.iter().map(|p| ang(ca, p)).chain(vb.iter().map(|p| ang(cb, p))).collect();
    angles.sort_by(|x, y| x.partial_cmp(y).unwrap());
    angles.dedup_by(|x, y| (*x - *y).abs() < 1e-6);
    let sample = |c: P, v: &[P], t: f64| -> P {
        // intersect the ray from c at angle t with the closed polyline, take the farthest hit
        let d = [t.cos(), t.sin()];
        let mut best: Option<(f64, P)> = None;
        for i in 0..v.len() {
            let p = v[i];
            let q = v[(i + 1) % v.len()];
            let e = [q[0] - p[0], q[1] - p[1]];
            let den = d[0] * e[1] - d[1] * e[0];
            if den.abs() < 1e-12 {
                continue;
            }
            let w = [p[0] - c[0], p[1] - c[1]];
            let s = (w[0] * e[1] - w[1] * e[0]) / den;
            let u = (w[0] * d[1] - w[1] * d[0]) / den;
            if s >= 0.0 && (-1e-9..=1.0 + 1e-9).contains(&u) {
                let hit = [c[0] + d[0] * s, c[1] + d[1] * s];
                if best.map(|b| s > b.0).unwrap_or(true) {
                    best = Some((s, hit));
                }
            }
        }
        best.map(|b| b.1).unwrap_or(c)
    };
    let ra = angles.iter().map(|&t| sample(ca, &va, t)).collect();
    let rb = angles.iter().map(|&t| sample(cb, &vb, t)).collect();
    (ra, rb)
}

/// Resample a polyline to n points evenly spaced by length.
pub fn resample_by_length(p: &[P], n: usize) -> Vec<P> {
    if p.len() < 2 || n < 2 {
        return p.to_vec();
    }
    let mut cum = vec![0.0];
    for w in p.windows(2) {
        let d = ((w[1][0] - w[0][0]).powi(2) + (w[1][1] - w[0][1]).powi(2)).sqrt();
        cum.push(cum.last().unwrap() + d);
    }
    let total = *cum.last().unwrap();
    let mut out = Vec::with_capacity(n);
    let mut j = 0;
    for i in 0..n {
        let s = total * i as f64 / (n - 1) as f64;
        while j + 1 < cum.len() - 1 && cum[j + 1] < s {
            j += 1;
        }
        let seg = (cum[j + 1] - cum[j]).max(1e-12);
        let t = ((s - cum[j]) / seg).clamp(0.0, 1.0);
        out.push([p[j][0] + (p[j + 1][0] - p[j][0]) * t, p[j][1] + (p[j + 1][1] - p[j][1]) * t]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn default_values() {
        let a = default_profile();
        let (c, t) = a.camber_thickness();
        assert!((c * 100.0 - 3.528).abs() < 0.01, "{c}");
        assert!((t * 100.0 - 11.724).abs() < 0.05, "{t}");
    }
    #[test]
    fn cor_and_dat() {
        let cor = "CLARK\n1 0.0006\n0.5 0.08\n0 0\n0.5 -0.03\n1 -0.0006\n";
        let a = load_coordinates(cor, "x.cor").unwrap();
        assert_eq!(a.upper.len(), 3);
        assert!(a.upper[1][1] > 0.0);
        let dat = "FX\n0 0\n0.5 0.08\n1 0\n0 0\n0.5 -0.03\n1 0\n";
        let b = load_coordinates(dat, "x.dat").unwrap();
        assert_eq!(b.lower.len(), 3);
        assert!(b.lower[1][1] < 0.0);
    }
    #[test]
    fn reader_rules_of_the_original() {
        // name = last line that is not a point; three points are enough, two are not
        let a = load_coordinates("first\n1 0\n0 0\n1 -0.1\nlast\n", "x.dat").unwrap();
        assert_eq!(a.name, "last");
        assert!(load_coordinates("n\n1 0\n0 0\n", "x.dat").is_err());
        // a comma is not a separator for sscanf("%f %f")
        assert!(load_coordinates("n\n1,0\n0,0\n1,-0.1\n", "x.dat").is_err());
        // first pair = point counts
        let b = load_coordinates("L\n3. 3.\n0 0\n0.5 0.08\n1 0\n0 0\n0.5 -0.03\n1 0\n", "x.dat").unwrap();
        assert_eq!((b.upper.len(), b.lower.len()), (3, 3));
        assert!(b.upper[1][1] > 0.0 && b.lower[1][1] < 0.0);
    }
    #[test]
    fn hpgl_points() {
        let p = load_hpgl(b"IN;SP1;PU0,0;PD400,0;PD400,0;PA400,200;PU0,0;PA9,9;PD0,200;");
        assert_eq!(p, vec![[10.0, 0.0], [10.0, 5.0], [0.0, 5.0]]);
        // PE: 'A'-'?' = 2, '`'-'_' = 1 -> (2 + 32) / 2 = 17 units; then '_' = 0
        assert_eq!(load_hpgl(b"PEA`_;"), vec![[17.0 * 0.025, 0.0]]);
    }
}

// ---------------------------------------------------------------------------------------------
// NACA 4- and 5-digit sections from their digits
// ---------------------------------------------------------------------------------------------

/// Camber line constants of the NACA 5-digit series for a design lift coefficient of 0.3
/// (Jacobs and Pinkerton, NACA Report 537, 1936): `(r, k1, k2/k1)`.
/// Standard camber line (third digit 0), index = position digit 1..=5.
const NACA5_STANDARD: [(f64, f64); 5] = [
    (0.0580, 361.4),
    (0.1260, 51.64),
    (0.2025, 15.957),
    (0.2900, 6.643),
    (0.3910, 3.230),
];
/// Reflexed camber line (third digit 1), index = position digit 2..=5.
const NACA5_REFLEXED: [(f64, f64, f64); 4] = [
    (0.1300, 51.99, 0.000764),
    (0.2170, 15.793, 0.006770),
    (0.3180, 6.520, 0.030300),
    (0.4410, 3.191, 0.135500),
];

/// NACA 5-digit section "LPQXX": design lift coefficient `L * 0.15`, position of maximum
/// camber `P / 20` of the chord (as the camber line is defined), Q = 0 standard or 1 reflexed
/// camber line, XX = thickness in % of the chord.
pub fn naca5(l: u32, p: u32, q: u32, xx: u32, name: &str) -> Result<Airfoil, String> {
    if !(1..=9).contains(&l) {
        return Err("The first digit (design lift) must be 1 to 9".into());
    }
    if !(1..=5).contains(&p) {
        return Err("The second digit (camber position) must be 1 to 5".into());
    }
    if q > 1 {
        return Err("The third digit must be 0 (standard) or 1 (reflexed)".into());
    }
    if q == 1 && p < 2 {
        return Err("No reflexed camber line exists for the second digit 1".into());
    }
    if !(1..=40).contains(&xx) {
        return Err("The thickness must be 01 to 40 %".into());
    }
    let t = xx as f64 / 100.0;
    // k1 is tabulated for CL = 0.3 (L = 2) and scales with the design lift
    let scale = l as f64 / 2.0;
    let n = 40;
    let mut upper = Vec::new();
    let mut lower = Vec::new();
    for i in 0..=n {
        let beta = std::f64::consts::PI * i as f64 / n as f64;
        let x = 0.5 * (1.0 - beta.cos());
        let yt = 5.0 * t
            * (0.2969 * x.sqrt() - 0.1260 * x - 0.3516 * x * x + 0.2843 * x.powi(3)
                - 0.1036 * x.powi(4));
        let yc = if q == 0 {
            let (r, k1) = NACA5_STANDARD[p as usize - 1];
            let k1 = k1 * scale;
            if x < r {
                k1 / 6.0 * (x.powi(3) - 3.0 * r * x * x + r * r * (3.0 - r) * x)
            } else {
                k1 * r.powi(3) / 6.0 * (1.0 - x)
            }
        } else {
            let (r, k1, k21) = NACA5_REFLEXED[p as usize - 2];
            let k1 = k1 * scale;
            let common = -k21 * (1.0 - r).powi(3) * x - r.powi(3) * x + r.powi(3);
            if x < r {
                k1 / 6.0 * ((x - r).powi(3) + common)
            } else {
                k1 / 6.0 * (k21 * (x - r).powi(3) + common)
            }
        };
        upper.push([x, yc + yt]);
        lower.push([x, yc - yt]);
    }
    let curve = closed_curve(&upper, &lower);
    Ok(Airfoil { name: name.to_string(), upper, lower, curve, file: String::new() })
}

/// Profile from NACA digits: 4 digits ("2412", "0009") or 5 digits ("23012", "23112").
/// The error text is English; the caller translates it.
pub fn naca_from_digits(digits: &str) -> Result<Airfoil, String> {
    let d = digits.trim();
    if !d.chars().all(|c| c.is_ascii_digit()) || d.is_empty() {
        return Err("Only digits 0 to 9 are allowed".into());
    }
    let v: Vec<u32> = d.chars().map(|c| c as u32 - '0' as u32).collect();
    let name = format!("NACA {d}");
    match v.len() {
        4 => {
            let xx = v[2] * 10 + v[3];
            if xx == 0 {
                return Err("The thickness must be 01 to 99 %".into());
            }
            if (v[0] == 0) != (v[1] == 0) {
                return Err("Camber and its position must both be 0 or both not 0".into());
            }
            Ok(naca4(v[0] as f64 / 100.0, v[1] as f64 / 10.0, xx as f64 / 100.0, &name))
        }
        5 => naca5(v[0], v[1], v[2], v[3] * 10 + v[4], &name),
        _ => Err("Enter 4 or 5 digits".into()),
    }
}

#[cfg(test)]
mod naca_tests {
    /// The published figure for NACA 23012: a maximum camber of 1.84 % of the chord.
    #[test]
    fn naca_23012_has_the_published_camber() {
        let (camber, thickness) = super::naca_from_digits("23012").unwrap().camber_thickness();
        assert!((camber - 0.0184).abs() < 0.0006, "camber {camber}");
        assert!((thickness - 0.12).abs() < 0.002, "thickness {thickness}");
    }

    use super::*;

    #[test]
    fn four_digits_match_naca4() {
        let a = naca_from_digits("2412").unwrap();
        let b = naca4(0.02, 0.4, 0.12, "x");
        assert_eq!(a.upper, b.upper);
        assert_eq!(a.lower, b.lower);
    }

    #[test]
    fn symmetric_0012() {
        let a = naca_from_digits("0012").unwrap();
        for (u, l) in a.upper.iter().zip(&a.lower) {
            assert_eq!(u[0], l[0]);
            assert!((u[1] + l[1]).abs() < 1e-12);
        }
        let (c, t) = a.camber_thickness();
        assert!(c.abs() < 1e-9);
        assert!((t - 0.12).abs() < 0.002, "{t}");
        assert!(naca_from_digits("0009").is_ok());
    }

    #[test]
    fn five_digits() {
        let a = naca_from_digits("23012").unwrap();
        let (c, t) = a.camber_thickness();
        assert!((t - 0.12).abs() < 0.002, "{t}");
        assert!(c > 0.005 && c < 0.03, "{c}");
        // position of the maximum of the mean line
        let m = a.mean_line();
        let best = m.iter().fold(m[0], |b, p| if p[1] > b[1] { *p } else { b });
        assert!((best[0] - 0.15).abs() < 0.06, "{best:?}");
        let r = naca_from_digits("23112").unwrap();
        assert_ne!(a.upper, r.upper);
        // closed at the leading edge, ordered leading edge to trailing edge
        for s in [&a, &r] {
            assert_eq!(s.upper[0][0], 0.0);
            assert!((s.upper[0][1] - s.lower[0][1]).abs() < 1e-12);
            assert!(s.upper.windows(2).all(|w| w[1][0] > w[0][0]));
            assert!(s.lower.windows(2).all(|w| w[1][0] > w[0][0]));
            assert!((s.upper.last().unwrap()[0] - 1.0).abs() < 1e-12);
        }
        // reflexed line returns towards zero camber at the trailing edge
        let tail = r.mean_line();
        assert!(tail[tail.len() - 1][1].abs() < 1e-3);
    }

    #[test]
    fn invalid_digits() {
        for d in ["12", "abcd", "99999", "", "1", "2400", "23412", "00000", "24"] {
            assert!(naca_from_digits(d).is_err(), "{d}");
        }
    }
}
