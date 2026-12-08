//! Reader and writer for the project files (`.cnc`) of the original GMFC program.
//!
//! The layout below was taken from the Serialize functions of GMFC PRO 3.0.87 (GMFC.exe):
//! document 0x4528d0, panel 0x453af0, section 0x450640, spar 0x454220, and checked against real
//! projects (tests in `real_files`). The meaning of several fields is not established (see
//! `unknown_*` and the notes on each field); these are kept as raw numbers and written back
//! unchanged.
//!
//! Container: an OLE compound file (the document class is a `COleDocument`) with one stream
//! named `Contents`. The stream starts with a `u32` count of embedded OLE items
//! (`COleDocument::Serialize`, called first at 0x45290f; always 0), then the data below.
//!
//! Stream: raw MFC `CArchive`, little endian, no class header.
//! - `i32`, `f64`: plain.
//! - string (`CString`): 1 byte length; `0xFF` then a `u16` length; `0xFFFF` then a `u32`
//!   length; then the ANSI bytes.
//! - point list: `u16` count, then count x (`f64` x, `f64` y).
//!
//! The first `f64` is `version + 100000 x edition` (edition 0 = PE, 1 = PRO). The writer here
//! writes PRO, version 1016 (`101016.0`). The reader takes versions 1003 to 1016; the single
//! panel layout of older versions (code at 0x452ae8) is not decoded.

use crate::model::{LeCut, Panel, Project, Section, Spar, SparKind, TeCut};
use crate::profile::{closed_curve, Airfoil, P};

/// Version written by GMFC 3.0.87.
pub const VERSION: u32 = 1016;
const OLDEST: u32 = 1003;

/// Cut values that the original stores for each panel. The rebuild keeps them in the cut
/// options of the program, not in the project.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelCut {
    /// panel +0x3dc: intermediate cut on/off
    pub intermediate: bool,
    /// panel +0x3d8: intermediate position Z (mm)
    pub intermediate_z: i32,
    /// panel +0x408: offset X0 (mm)
    pub offset_x0: i32,
    /// panel +0x410: block centered in Z
    pub centered: bool,
    /// panel +0x414: root axis offset (mm)
    pub root_axis_offset: i32,
    /// panel +0x418: repeat number
    pub repeat: i32,
    /// panel +0x41c: left/right intertwined
    pub intertwined: bool,
    /// panel +0x420: block separation
    pub separation: bool,
    /// panel +0x3e4: meaning not established
    pub unknown_3e4: i32,
    /// panel +0x40c: wedge Y0 (mm)
    pub wedge_y0: i32,
    /// panel +0x424: 0 = maximum / measured speed, 1 = user choice
    pub speed_mode: i32,
    /// panel +0x428: cut speed (mm/s)
    pub speed: f64,
    /// panel +0x400: cutting with acceleration
    pub accel_cut: bool,
    /// panel +0x3f8: margin outside the block (mm)
    pub margin_outside: f64,
    /// panel +0x404: accelerated positioning
    pub accel_positioning: bool,
    /// panel +0x3e8: meaning not established (selects the profile transform 0x44e570)
    pub unknown_3e8: i32,
    /// section +0x30 of root and tip: meaning not established
    pub sec_unknown_30: [f64; 2],
    /// section +0x1c0 of root and tip (flag of the profile object, +0xa8; cleared by the DXF
    /// loader 0x40d590): meaning not established
    pub sec_flag_1c0: [i32; 2],
    /// the tip section as stored, when the panel has "different root/tip" off and the stored
    /// tip is not equal to the root (the model keeps one section in that case)
    pub stored_tip: Option<Section>,
    /// flags of the panel record that were stored with a value other than 0 or 1 (members the
    /// original never initialised): byte offset in the record, stored value. Written back as
    /// long as the flag is still on.
    pub odd_flags: Vec<(usize, i32)>,
}

impl Default for PanelCut {
    /// Values of the panel constructor of the original (0x452440).
    fn default() -> Self {
        PanelCut {
            intermediate: false,
            intermediate_z: 0,
            offset_x0: 20,
            centered: true,
            root_axis_offset: 0,
            repeat: 1,
            intertwined: false,
            separation: false,
            unknown_3e4: 0,
            wedge_y0: 0,
            speed_mode: 0,
            speed: 0.0,
            accel_cut: true,
            margin_outside: 20.0,
            accel_positioning: false,
            unknown_3e8: 0,
            sec_unknown_30: [0.0; 2],
            sec_flag_1c0: [0; 2],
            stored_tip: None,
            odd_flags: Vec::new(),
        }
    }
}

/// Values stored once for the document, after the panels.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DocCut {
    /// doc +0xec: wing side list of the cut dialog (index, value meaning not established)
    pub wing_side: i32,
    /// doc +0xf0: intermediate section list of the cut dialog (index)
    pub intermediate_section: i32,
    /// doc +0xb8: block trimming of the cut dialog (radio group 1041, 0x411c90): 0 none, 1 before,
    /// 2 while, 3 after, 4 only
    pub trimming: i32,
    /// doc +0xa0: cut order list of the cut dialog (index)
    pub cut_order: i32,
    /// doc +0xa8: kerf compensation "Profile"
    pub kerf_profile: bool,
    /// doc +0xa4: kerf compensation "Ref. lower surface"
    pub kerf_lower_ref: bool,
    /// f64 written after the foam name: meaning not established
    pub unknown_tail: f64,
}

/// A `.cnc` file as read.
#[derive(Clone, Debug, PartialEq)]
pub struct CncDoc {
    pub project: Project,
    /// one entry for each panel
    pub panel_cut: Vec<PanelCut>,
    pub doc_cut: DocCut,
    /// 0 = PE, 1 = PRO
    pub edition: u32,
    pub version: u32,
}

// ------------------------------------------------------------------ archive primitives

struct Rd<'a> {
    b: &'a [u8],
    at: usize,
    /// position and value of the flags read with a value other than 0 or 1
    odd: Vec<(usize, i32)>,
}

impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if self.at + n > self.b.len() {
            return Err("unexpected end of file".into());
        }
        let s = &self.b[self.at..self.at + n];
        self.at += n;
        Ok(s)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, String> {
        let s = self.take(2)?;
        Ok(u16::from_le_bytes([s[0], s[1]]))
    }
    fn i32(&mut self) -> Result<i32, String> {
        let s = self.take(4)?;
        Ok(i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
    }
    fn flag(&mut self) -> Result<bool, String> {
        let v = self.i32()?;
        if v != 0 && v != 1 {
            self.odd.push((self.at - 4, v));
        }
        Ok(v != 0)
    }
    fn f64(&mut self) -> Result<f64, String> {
        let s = self.take(8)?;
        let mut a = [0u8; 8];
        a.copy_from_slice(s);
        Ok(f64::from_le_bytes(a))
    }
    fn string(&mut self) -> Result<String, String> {
        let mut n = self.u8()? as usize;
        if n == 0xFF {
            n = self.u16()? as usize;
            if n == 0xFFFF {
                n = self.i32()? as u32 as usize;
            }
        }
        Ok(ansi_to_string(self.take(n)?))
    }
    fn points(&mut self) -> Result<Vec<P>, String> {
        let n = self.u16()? as usize;
        let mut v = Vec::with_capacity(n);
        for _ in 0..n {
            let x = self.f64()?;
            let y = self.f64()?;
            v.push([x, y]);
        }
        Ok(v)
    }
}

#[derive(Default)]
struct Wr {
    b: Vec<u8>,
}

impl Wr {
    fn i32(&mut self, v: i32) {
        self.b.extend_from_slice(&v.to_le_bytes());
    }
    fn flag(&mut self, v: bool) {
        self.i32(v as i32);
    }
    fn f64(&mut self, v: f64) {
        self.b.extend_from_slice(&v.to_le_bytes());
    }
    fn string(&mut self, s: &str) {
        let a = string_to_ansi(s);
        if a.len() < 0xFF {
            self.b.push(a.len() as u8);
        } else if a.len() < 0xFFFF {
            self.b.push(0xFF);
            self.b.extend_from_slice(&(a.len() as u16).to_le_bytes());
        } else {
            self.b.push(0xFF);
            self.b.extend_from_slice(&0xFFFFu16.to_le_bytes());
            self.b.extend_from_slice(&(a.len() as u32).to_le_bytes());
        }
        self.b.extend_from_slice(&a);
    }
    fn points(&mut self, p: &[P]) {
        let n = p.len().min(0xFFFF);
        self.b.extend_from_slice(&(n as u16).to_le_bytes());
        for q in &p[..n] {
            self.f64(q[0]);
            self.f64(q[1]);
        }
    }
}

/// ANSI bytes to text. Bytes are taken as Latin-1 (the original is an ANSI program; the code
/// page of the writing PC is not stored in the file).
fn ansi_to_string(b: &[u8]) -> String {
    b.iter().map(|&c| c as char).collect()
}

fn string_to_ansi(s: &str) -> Vec<u8> {
    s.chars().map(|c| if (c as u32) < 256 { c as u32 as u8 } else { b'?' }).collect()
}

// ------------------------------------------------------------------ value maps

/// panel +0x3a8, set by the menu handlers 0x463c94 (0), 0x463c44 (1), 0x4641ba (2).
fn le_from(v: i32) -> LeCut {
    match v {
        1 => LeCut::Horizontal,
        2 => LeCut::X,
        _ => LeCut::None,
    }
}

fn le_to(v: LeCut) -> i32 {
    match v {
        LeCut::None => 0,
        LeCut::Horizontal => 1,
        LeCut::X => 2,
    }
}

/// panel +0x3a4, set by the menu handlers 0x463ae0..0x463bd0.
fn te_from(v: i32) -> TeCut {
    match v {
        1 => TeCut::Mean,
        2 => TeCut::Both,
        3 => TeCut::Upper,
        _ => TeCut::Horizontal,
    }
}

fn te_to(v: TeCut) -> i32 {
    match v {
        TeCut::Horizontal => 0,
        TeCut::Mean => 1,
        TeCut::Both => 2,
        TeCut::Upper => 3,
    }
}

/// spar +0x8 = index of the type button in the spar dialog + 1 (transfer code 0x45a1b4).
fn kind_from(v: i32) -> SparKind {
    if (1..=8).contains(&v) {
        SparKind::ALL[(v - 1) as usize]
    } else {
        SparKind::LowerSpar
    }
}

fn kind_to(k: SparKind) -> i32 {
    SparKind::ALL.iter().position(|x| *x == k).unwrap_or(0) as i32 + 1
}

// ------------------------------------------------------------------ reader

/// Read a `.cnc` file: the compound file of the original, or the bare stream (with or without
/// the item count in front).
pub fn read(bytes: &[u8]) -> Result<CncDoc, String> {
    if bytes.starts_with(&CFB_MAGIC) {
        let c = cfb_stream(bytes, "Contents")?;
        return read_contents(&c);
    }
    read_contents(bytes)
}

/// The `Contents` stream of a compound file.
pub fn contents(bytes: &[u8]) -> Result<Vec<u8>, String> {
    cfb_stream(bytes, "Contents")
}

fn plausible_version(b: &[u8], at: usize) -> bool {
    if b.len() < at + 8 {
        return false;
    }
    let mut a = [0u8; 8];
    a.copy_from_slice(&b[at..at + 8]);
    let v = f64::from_le_bytes(a);
    v.is_finite() && (1.0..1.0e7).contains(&v) && v.fract() == 0.0
}

/// Read the content stream. Every byte must be used.
pub fn read_contents(bytes: &[u8]) -> Result<CncDoc, String> {
    let mut r = Rd { b: bytes, at: 0, odd: Vec::new() };
    if !plausible_version(bytes, 0) && plausible_version(bytes, 4) {
        // COleDocument::Serialize: number of embedded items, then the items
        if r.i32()? != 0 {
            return Err("project with embedded OLE items: not supported".into());
        }
    }
    let v = r.f64()?;
    if !v.is_finite() || !(0.0..1.0e7).contains(&v) || v.fract() != 0.0 {
        return Err("not a GMFC project file".into());
    }
    let edition = (v / 100000.0).floor() as u32;
    let version = (v - edition as f64 * 100000.0) as u32;
    // the original refuses 200000 and above (file of a newer edition)
    if edition >= 2 {
        return Err("project of a newer program edition".into());
    }
    if version < OLDEST {
        return Err(format!("project version {version} is too old (single panel layout, not decoded)"));
    }
    if version > VERSION {
        return Err(format!("project version {version} is newer than {VERSION}"));
    }
    let n = r.i32()?;
    if !(0..=1000).contains(&n) {
        return Err("not a GMFC project file".into());
    }
    let mut panels = Vec::new();
    let mut panel_cut = Vec::new();
    for _ in 0..n {
        let (p, c) = read_panel(&mut r, version)?;
        panels.push(p);
        panel_cut.push(c);
    }
    let mut dc = DocCut { wing_side: r.i32()?, ..Default::default() };
    let spline = r.flag()?;
    dc.intermediate_section = r.i32()?;
    dc.trimming = r.i32()?;
    dc.cut_order = r.i32()?;
    // the writer stores doc +0xa8 two times
    dc.kerf_profile = r.flag()?;
    let _ = r.i32()?;
    dc.kerf_lower_ref = r.flag()?;
    if version == 1003 {
        // X0, root axis offset, centered: stored for the document in this version
        let x0 = r.i32()?;
        let root = r.i32()?;
        let centered = r.flag()?;
        for c in panel_cut.iter_mut() {
            c.offset_x0 = x0;
            c.root_axis_offset = root;
            c.centered = centered;
        }
    }
    let foam = r.string()?;
    dc.unknown_tail = r.f64()?;
    let comments = r.string()?;
    for p in panels.iter_mut() {
        p.smooth = spline;
    }
    if r.at != bytes.len() {
        return Err(format!("{} bytes after the end of the project data", bytes.len() - r.at));
    }
    if panels.is_empty() {
        panels.push(Panel::default());
        panel_cut.push(PanelCut::default());
    }
    Ok(CncDoc {
        project: Project { panels, current: 0, comments, foam },
        panel_cut,
        doc_cut: dc,
        edition,
        version,
    })
}

fn read_panel(r: &mut Rd, ver: u32) -> Result<(Panel, PanelCut), String> {
    let mut c = PanelCut::default();
    let head = r.at;
    r.odd.clear();
    let diff_root_tip = r.flag()?;
    let sweep = r.f64()?;
    c.intermediate = r.flag()?;
    c.intermediate_z = r.i32()?;
    let le_cut = le_from(r.i32()?);
    let te_cut = te_from(r.i32()?);
    let span = if ver < 1005 { r.i32()? as f64 } else { r.f64()? };
    let foam_thickness = r.f64()?;
    let skin = r.flag()?;
    if ver >= 1004 {
        c.offset_x0 = r.i32()?;
        c.centered = r.flag()?;
        c.root_axis_offset = r.i32()?;
    }
    let wing_panel = if ver >= 1005 { r.flag()? } else { true };
    let (dihedral_in_degree, dihedral) = if ver >= 1007 { (r.flag()?, r.f64()?) } else { (false, 0.0) };
    if ver >= 1008 {
        c.repeat = r.i32()?;
        c.intertwined = r.flag()?;
        c.separation = r.flag()?;
    } else {
        c.repeat = 1;
        c.intertwined = false;
        c.separation = false;
    }
    if ver >= 1010 {
        c.unknown_3e4 = r.i32()?;
    }
    let x_centered = if ver >= 1011 { r.flag()? } else { false };
    if ver >= 1012 {
        c.wedge_y0 = r.i32()?;
    }
    if ver >= 1013 {
        c.speed_mode = r.i32()?;
        c.speed = r.f64()?;
    }
    if ver >= 1014 {
        c.accel_cut = r.flag()?;
        c.margin_outside = r.f64()?;
        c.accel_positioning = r.flag()?;
    } else {
        c.margin_outside = 2.0;
    }
    if ver >= 1016 {
        c.unknown_3e8 = r.i32()?;
    }
    if ver == VERSION {
        c.odd_flags = r.odd.iter().map(|(at, v)| (at - head, *v)).collect();
    }
    let (root, u0, f0) = read_section(r, ver, wing_panel)?;
    let (tip, u1, f1) = read_section(r, ver, wing_panel)?;
    c.sec_unknown_30 = [u0, u1];
    c.sec_flag_1c0 = [f0, f1];
    if !diff_root_tip && tip != root {
        c.stored_tip = Some(tip.clone());
    }
    let n = if ver < 1005 { 6 } else { 10 };
    let mut spars = Vec::new();
    for _ in 0..n {
        spars.push(read_spar(r, ver)?);
    }
    spars.resize(10, Spar::default());
    let mut p = Panel {
        foam_thickness,
        span,
        sweep,
        wing_panel,
        diff_root_tip,
        skin,
        dihedral_in_degree,
        dihedral,
        x_centered,
        root,
        tip,
        le_cut,
        te_cut,
        smooth: false,
        spars,
        // the old format has no lightening holes
        holes: Vec::new(),
    };
    p.sync();
    Ok((p, c))
}

fn read_section(r: &mut Rd, ver: u32, wing: bool) -> Result<(Section, f64, i32), String> {
    let basic_height = r.f64()?;
    let chord = r.f64()?;
    let le_margin = r.f64()?;
    let te_margin = r.f64()?;
    let skin = r.f64()?;
    let washout = r.f64()?;
    let h1 = r.f64()?;
    let h2 = r.f64()?;
    let length = r.f64()?;
    let beta = r.f64()?;
    let alpha = r.f64()?;
    let unknown_30 = r.f64()?;
    let upper = r.points()?;
    let lower = r.points()?;
    // section +0x1c0: read only by versions above 1008 (gate at 0x450b27), meaning not established
    let flag_1c0 = if ver > 1008 { r.i32()? } else { 0 };
    let name = r.string()?;
    // The original joins the lists as: first list reversed, then the second list from its
    // second point (0x450df0). So both lists run from the leading edge to the trailing edge.
    let airfoil = if !wing && !upper.is_empty() {
        // no wing panel: the stored lists are the points of the profile object, split at its
        // leading edge index (0 after a DXF / HPGL import, 0x40c0d0). The section list is made
        // from them by 0x44ea40 with 0.
        crate::profile::complex_airfoil(closed_curve(&upper, &lower), &name, flag_1c0 != 0)
    } else if upper.len() >= 2 && lower.len() >= 2 {
        let curve = closed_curve(&upper, &lower);
        let mut a = Airfoil { name, upper, lower, curve, file: String::new() };
        a.normalise();
        a
    } else {
        let mut a = crate::profile::default_profile();
        a.name = name;
        a
    };
    let mut s = Section::new(airfoil);
    s.chord = chord;
    s.le_margin = le_margin;
    s.te_margin = te_margin;
    s.washout = washout;
    s.basic_height = basic_height;
    s.skin = skin;
    s.xle.alpha = alpha;
    s.xle.beta = beta;
    s.xle.length = length;
    s.xle.h1 = h1;
    s.xle.h2 = h2;
    Ok((s, unknown_30, flag_1c0))
}

fn read_spar(r: &mut Rd, ver: u32) -> Result<Spar, String> {
    let active = r.flag()?;
    let label = r.string()?;
    // 0 = tip as root, 1 = proportional to the chord, 2 = independent
    let width_mode = r.i32()?;
    let root_width = r.f64()?;
    let tip_width = r.f64()?;
    let root_thickness = r.f64()?;
    let position = r.f64()?;
    let mut kind = r.i32()?;
    if ver < 1007 {
        kind = (kind + 1) % 7; // 0x4542c9
    }
    let (thick_mode, tip_thickness) = if ver >= 1002 { (r.i32()?, r.f64()?) } else { (0, root_thickness) };
    let in_percent = if ver >= 1007 { r.flag()? } else { true };
    // byte +2 (enables the tip position box of the spar dialog) and the tip position
    let (own_tip_position, tip_position) = if ver >= 1015 { (r.i32()? != 0, r.f64()?) } else { (false, position) };
    // the stored tip width and thickness are kept as read (0x454220 changes nothing by the mode);
    // `Spar::width_at_tip` / `thickness_at_tip` apply the mode
    Ok(Spar {
        active,
        label,
        kind: kind_from(kind),
        in_percent,
        position,
        prop_width: width_mode == 1,
        root_width,
        tip_width,
        prop_thickness: thick_mode == 1,
        root_thickness,
        tip_thickness,
        same_width: width_mode == 0,
        same_thickness: thick_mode == 0,
        own_tip_position,
        tip_position,
    })
}

// ------------------------------------------------------------------ writer

/// Write a `.cnc` file: PRO edition, version 1016. `panel_cut` gives the cut values of each
/// panel (the last entry is used for the panels after it; none = constructor values).
pub fn write(project: &Project, panel_cut: &[PanelCut], doc_cut: &DocCut) -> Vec<u8> {
    cfb_write("Contents", &write_contents(project, panel_cut, doc_cut))
}

/// The `Contents` stream: item count 0 (COleDocument::Serialize), then the project data.
pub fn write_contents(project: &Project, panel_cut: &[PanelCut], doc_cut: &DocCut) -> Vec<u8> {
    let mut w = Wr::default();
    w.i32(0);
    w.f64(VERSION as f64 + 100000.0);
    w.i32(project.panels.len() as i32);
    let fallback = panel_cut.last().cloned().unwrap_or_default();
    for (i, p) in project.panels.iter().enumerate() {
        write_panel(&mut w, p, panel_cut.get(i).unwrap_or(&fallback));
    }
    w.i32(doc_cut.wing_side);
    w.flag(project.panels.first().map(|p| p.smooth).unwrap_or(false));
    w.i32(doc_cut.intermediate_section);
    w.i32(doc_cut.trimming);
    w.i32(doc_cut.cut_order);
    w.flag(doc_cut.kerf_profile);
    w.flag(doc_cut.kerf_profile);
    w.flag(doc_cut.kerf_lower_ref);
    w.string(&project.foam);
    w.f64(doc_cut.unknown_tail);
    w.string(&project.comments);
    w.b
}

fn write_panel(w: &mut Wr, p: &Panel, c: &PanelCut) {
    let head = w.b.len();
    w.flag(p.diff_root_tip);
    w.f64(p.sweep);
    w.flag(c.intermediate);
    w.i32(c.intermediate_z);
    w.i32(le_to(p.le_cut));
    w.i32(te_to(p.te_cut));
    w.f64(p.span);
    w.f64(p.foam_thickness);
    w.flag(p.skin);
    w.i32(c.offset_x0);
    w.flag(c.centered);
    w.i32(c.root_axis_offset);
    w.flag(p.wing_panel);
    w.flag(p.dihedral_in_degree);
    w.f64(p.dihedral);
    w.i32(c.repeat);
    w.flag(c.intertwined);
    w.flag(c.separation);
    w.i32(c.unknown_3e4);
    w.flag(p.x_centered);
    w.i32(c.wedge_y0);
    w.i32(c.speed_mode);
    w.f64(c.speed);
    w.flag(c.accel_cut);
    w.f64(c.margin_outside);
    w.flag(c.accel_positioning);
    w.i32(c.unknown_3e8);
    for (at, v) in &c.odd_flags {
        let o = head + at;
        if o + 4 <= w.b.len() && w.b[o..o + 4] == 1i32.to_le_bytes() {
            w.b[o..o + 4].copy_from_slice(&v.to_le_bytes());
        }
    }
    write_section(w, &p.root, c.sec_unknown_30[0], c.sec_flag_1c0[0]);
    let tip = match (&c.stored_tip, p.diff_root_tip) {
        (Some(t), false) => t,
        _ => p.tip_section(),
    };
    write_section(w, tip, c.sec_unknown_30[1], c.sec_flag_1c0[1]);
    for i in 0..10 {
        match p.spars.get(i) {
            Some(s) => write_spar(w, s),
            None => write_spar(w, &Spar::default()),
        }
    }
}

fn write_section(w: &mut Wr, s: &Section, unknown_30: f64, flag_1c0: i32) {
    w.f64(s.basic_height);
    w.f64(s.chord);
    w.f64(s.le_margin);
    w.f64(s.te_margin);
    w.f64(s.skin);
    w.f64(s.washout);
    w.f64(s.xle.h1);
    w.f64(s.xle.h2);
    w.f64(s.xle.length);
    w.f64(s.xle.beta);
    w.f64(s.xle.alpha);
    w.f64(unknown_30); // section +0x30, meaning not established
    if s.airfoil.is_complex() {
        // the profile points, split at the leading edge index 0
        w.points(&s.airfoil.curve[..s.airfoil.curve.len().min(1)]);
        w.points(&s.airfoil.curve);
    } else {
        w.points(&s.airfoil.upper);
        w.points(&s.airfoil.lower);
    }
    w.i32(flag_1c0); // section +0x1c0, meaning not established
    w.string(&s.airfoil.name);
}

fn write_spar(w: &mut Wr, s: &Spar) {
    let mode = |prop: bool, same: bool, _root: f64, _tip: f64| {
        if prop {
            1
        } else if same {
            0
        } else {
            2
        }
    };
    w.flag(s.active);
    w.string(&s.label);
    w.i32(mode(s.prop_width, s.same_width, s.root_width, s.tip_width));
    w.f64(s.root_width);
    w.f64(s.tip_width);
    w.f64(s.root_thickness);
    w.f64(s.position);
    w.i32(kind_to(s.kind));
    w.i32(mode(s.prop_thickness, s.same_thickness, s.root_thickness, s.tip_thickness));
    w.f64(s.tip_thickness);
    w.flag(s.in_percent);
    w.i32(s.own_tip_position as i32); // byte +2
    w.f64(s.tip_position); // +0x40 as stored (0x454220)
}

// ------------------------------------------------------------------ compound file

const CFB_MAGIC: [u8; 8] = [0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1];
const FREESECT: u32 = 0xFFFF_FFFF;
const ENDOFCHAIN: u32 = 0xFFFF_FFFE;
const FATSECT: u32 = 0xFFFF_FFFD;

fn le32(b: &[u8], at: usize) -> Result<u32, String> {
    b.get(at..at + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])).ok_or_else(|| "unexpected end of file".to_string())
}

/// Read one stream of the root storage of an OLE compound file.
fn cfb_stream(b: &[u8], name: &str) -> Result<Vec<u8>, String> {
    let bad = || "damaged project file (compound file)".to_string();
    if b.len() < 512 || b[..8] != CFB_MAGIC {
        return Err("not a GMFC project file".into());
    }
    let ss = 1usize << u16::from_le_bytes([b[30], b[31]]).min(20);
    let mss = 1usize << u16::from_le_bytes([b[32], b[33]]).min(12);
    let nfat = le32(b, 44)? as usize;
    let dir_start = le32(b, 48)?;
    let cutoff = le32(b, 56)? as usize;
    let minifat_start = le32(b, 60)?;
    let mut difat_sec = le32(b, 68)?;
    let sector = |i: u32| -> Result<&[u8], String> {
        let o = ss + i as usize * ss;
        b.get(o..o + ss).ok_or_else(bad)
    };
    let mut dif: Vec<u32> = (0..109).map(|i| le32(b, 76 + 4 * i)).collect::<Result<_, _>>()?;
    let mut guard = 0;
    while difat_sec < FATSECT && guard < 100_000 {
        let s = sector(difat_sec)?;
        for i in 0..ss / 4 - 1 {
            dif.push(le32(s, 4 * i)?);
        }
        difat_sec = le32(s, ss - 4)?;
        guard += 1;
    }
    let mut fat: Vec<u32> = Vec::new();
    for &s in dif.iter().take(nfat) {
        if s < FATSECT {
            let sec = sector(s)?;
            for i in 0..ss / 4 {
                fat.push(le32(sec, 4 * i)?);
            }
        }
    }
    let chain = |start: u32, tab: &[u32]| -> Result<Vec<u32>, String> {
        let mut o = Vec::new();
        let mut s = start;
        while s < FATSECT {
            if o.len() > tab.len() {
                return Err(bad());
            }
            o.push(s);
            s = *tab.get(s as usize).ok_or_else(bad)?;
        }
        Ok(o)
    };
    let read_chain = |start: u32| -> Result<Vec<u8>, String> {
        let mut v = Vec::new();
        for s in chain(start, &fat)? {
            v.extend_from_slice(sector(s)?);
        }
        Ok(v)
    };
    let dir = read_chain(dir_start)?;
    let mut root: Option<(u32, usize)> = None;
    let mut found: Option<(u32, usize)> = None;
    for e in dir.chunks_exact(128) {
        let nl = u16::from_le_bytes([e[64], e[65]]) as usize;
        if nl < 2 || nl > 64 {
            continue;
        }
        let nm: String = e[..nl - 2].chunks_exact(2).map(|c| char::from_u32(u16::from_le_bytes([c[0], c[1]]) as u32).unwrap_or('?')).collect();
        let start = le32(e, 116)?;
        let size = le32(e, 120)? as usize;
        match e[66] {
            5 => root = Some((start, size)),
            2 if nm == name => found = Some((start, size)),
            _ => {}
        }
    }
    let (start, size) = found.ok_or_else(|| "not a GMFC project file".to_string())?;
    let mut data = if size < cutoff {
        let (rs, _) = root.ok_or_else(bad)?;
        let mini = read_chain(rs)?;
        let mut mfat = Vec::new();
        for s in chain(minifat_start, &fat)? {
            let sec = sector(s)?;
            for i in 0..ss / 4 {
                mfat.push(le32(sec, 4 * i)?);
            }
        }
        let mut v = Vec::new();
        for s in chain(start, &mfat)? {
            let o = s as usize * mss;
            v.extend_from_slice(mini.get(o..o + mss).ok_or_else(bad)?);
        }
        v
    } else {
        read_chain(start)?
    };
    if data.len() < size {
        return Err(bad());
    }
    data.truncate(size);
    Ok(data)
}

/// Write a compound file with one stream in the root storage (version 3, 512 byte sectors;
/// header values as in the files of the original: minor version 0x3e, mini stream cutoff 4096).
/// Sector order: FAT, directory, mini FAT, data. Time stamps are left at zero.
fn cfb_write(name: &str, data: &[u8]) -> Vec<u8> {
    const SS: usize = 512;
    let mini = data.len() < 4096;
    // mini stream: the data in 64 byte sectors, held by the root entry
    let n_mini = if mini { data.len().div_ceil(64) } else { 0 };
    let n_minifat = n_mini.div_ceil(SS / 4);
    let n_data = if mini { (n_mini * 64).div_ceil(SS) } else { data.len().div_ceil(SS) };
    let mut n_fat = 1;
    while n_fat * (SS / 4) < n_fat + 1 + n_minifat + n_data {
        n_fat += 1;
    }
    assert!(n_fat <= 109, "project too large for the compound file writer");
    let dir_sec = n_fat;
    let minifat_sec = dir_sec + 1;
    let data_sec = minifat_sec + n_minifat;
    let total = data_sec + n_data;
    let mut fat = vec![FREESECT; n_fat * (SS / 4)];
    for f in fat.iter_mut().take(n_fat) {
        *f = FATSECT;
    }
    fat[dir_sec] = ENDOFCHAIN;
    let link = |fat: &mut Vec<u32>, first: usize, n: usize| {
        for i in 0..n {
            fat[first + i] = if i + 1 == n { ENDOFCHAIN } else { (first + i + 1) as u32 };
        }
    };
    link(&mut fat, minifat_sec, n_minifat);
    link(&mut fat, data_sec, n_data);
    let mut out = vec![0u8; SS + total * SS];
    out[..8].copy_from_slice(&CFB_MAGIC);
    out[24..26].copy_from_slice(&0x3eu16.to_le_bytes());
    out[26..28].copy_from_slice(&3u16.to_le_bytes());
    out[28..30].copy_from_slice(&0xfffeu16.to_le_bytes());
    out[30..32].copy_from_slice(&9u16.to_le_bytes());
    out[32..34].copy_from_slice(&6u16.to_le_bytes());
    out[44..48].copy_from_slice(&(n_fat as u32).to_le_bytes());
    out[48..52].copy_from_slice(&(dir_sec as u32).to_le_bytes());
    out[56..60].copy_from_slice(&4096u32.to_le_bytes());
    out[60..64].copy_from_slice(&(if n_minifat > 0 { minifat_sec as u32 } else { ENDOFCHAIN }).to_le_bytes());
    out[64..68].copy_from_slice(&(n_minifat as u32).to_le_bytes());
    out[68..72].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
    for i in 0..109 {
        let v = if i < n_fat { i as u32 } else { FREESECT };
        out[76 + 4 * i..80 + 4 * i].copy_from_slice(&v.to_le_bytes());
    }
    for (i, v) in fat.iter().enumerate() {
        out[SS + 4 * i..SS + 4 * i + 4].copy_from_slice(&v.to_le_bytes());
    }
    // directory: root entry, the stream, two unused entries
    let entry = |out: &mut Vec<u8>, idx: usize, nm: &str, typ: u8, color: u8, child: u32, start: u32, size: u32| {
        let o = SS + dir_sec * SS + idx * 128;
        let u: Vec<u16> = nm.encode_utf16().take(31).collect();
        for (i, c) in u.iter().enumerate() {
            out[o + 2 * i..o + 2 * i + 2].copy_from_slice(&c.to_le_bytes());
        }
        let nl = if nm.is_empty() { 0 } else { (u.len() as u16 + 1) * 2 };
        out[o + 64..o + 66].copy_from_slice(&nl.to_le_bytes());
        out[o + 66] = typ;
        out[o + 67] = color;
        out[o + 68..o + 72].copy_from_slice(&FREESECT.to_le_bytes());
        out[o + 72..o + 76].copy_from_slice(&FREESECT.to_le_bytes());
        out[o + 76..o + 80].copy_from_slice(&child.to_le_bytes());
        out[o + 116..o + 120].copy_from_slice(&start.to_le_bytes());
        out[o + 120..o + 124].copy_from_slice(&size.to_le_bytes());
    };
    if mini {
        let rs = if n_data > 0 { data_sec as u32 } else { ENDOFCHAIN };
        entry(&mut out, 0, "Root Entry", 5, 0, 1, rs, (n_mini * 64) as u32);
        entry(&mut out, 1, name, 2, 1, FREESECT, if n_mini > 0 { 0 } else { ENDOFCHAIN }, data.len() as u32);
        for i in 0..n_minifat * (SS / 4) {
            let v = if i < n_mini { if i + 1 == n_mini { ENDOFCHAIN } else { i as u32 + 1 } } else { FREESECT };
            let o = SS + minifat_sec * SS + 4 * i;
            out[o..o + 4].copy_from_slice(&v.to_le_bytes());
        }
    } else {
        entry(&mut out, 0, "Root Entry", 5, 0, 1, ENDOFCHAIN, 0);
        entry(&mut out, 1, name, 2, 1, FREESECT, data_sec as u32, data.len() as u32);
    }
    entry(&mut out, 2, "", 0, 0, FREESECT, 0, 0);
    entry(&mut out, 3, "", 0, 0, FREESECT, 0, 0);
    let o = SS + data_sec * SS;
    out[o..o + data.len()].copy_from_slice(data);
    out
}

#[cfg(test)]
mod real_files {
    use super::*;

    /// The projects of the user's old PC (`original/Rezanje`); none when the folder is missing.
    pub fn real_projects() -> Vec<std::path::PathBuf> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../original/Rezanje");
        let mut v: Vec<_> = std::fs::read_dir(dir)
            .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect())
            .unwrap_or_default();
        v.retain(|p: &std::path::PathBuf| p.extension().map(|e| e.eq_ignore_ascii_case("cnc")).unwrap_or(false));
        v.sort();
        v
    }

    /// Every real project is read to its last byte, and read -> write gives the same stream.
    #[test]
    fn real_projects_read_and_round_trip() {
        let mut complex = 0;
        for p in real_projects() {
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            let b = std::fs::read(&p).unwrap();
            let c = contents(&b).unwrap_or_else(|e| panic!("{name}: {e}"));
            let d = read(&b).unwrap_or_else(|e| panic!("{name}: {e}"));
            let pn = &d.project.panels[0];
            if !pn.wing_panel {
                complex += 1;
                assert!(pn.root.airfoil.curve.len() > 2, "{name}");
            }
            let again = read(&write(&d.project, &d.panel_cut, &d.doc_cut)).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(again.project, d.project, "{name}");
            assert_eq!(again.panel_cut, d.panel_cut, "{name}");
            if d.version == VERSION {
                let w = write_contents(&d.project, &d.panel_cut, &d.doc_cut);
                let diff = w.iter().zip(c.iter()).position(|(a, b)| a != b);
                assert!(w == c, "{name}: stream differs at {:?} (len {} / {})", diff, w.len(), c.len());
            }
        }
        let _ = complex;
    }

    #[test]
    fn compound_file_small_and_large() {
        for n in [0usize, 1, 63, 64, 65, 4095, 4096, 4097, 70_000] {
            let data: Vec<u8> = (0..n).map(|i| (i * 7 % 251) as u8).collect();
            let f = cfb_write("Contents", &data);
            assert_eq!(f.len() % 512, 0);
            assert_eq!(cfb_stream(&f, "Contents").unwrap(), data, "{n}");
            assert!(cfb_stream(&f, "Other").is_err());
        }
    }
}
