//! Machine tables, foam types and preferences, stored in the configuration folder.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Axis {
    pub steps_per_rev: u32,
    pub thread: f64,
    pub lost_steps: u32,
    /// backlash compensation speed, % of max
    pub backlash_speed: u32,
    /// minimum time between steps without acceleration (ms)
    pub min_time: f64,
    /// minimum time between steps with acceleration (ms)
    pub min_time_acc: f64,
    pub acc_steps: u32,
    pub invert_left: bool,
    pub invert_right: bool,
}

impl Default for Axis {
    fn default() -> Self {
        Axis {
            steps_per_rev: 48,
            thread: 1.0,
            lost_steps: 0,
            backlash_speed: 100,
            min_time: 5.0,
            min_time_acc: 5.0,
            acc_steps: 20,
            invert_left: false,
            invert_right: false,
        }
    }
}

impl Axis {
    /// mm/s = thread / (steps per rev * min time)
    pub fn vmax(&self) -> f64 {
        self.thread / (self.steps_per_rev.max(1) as f64 * self.min_time.max(1e-6) / 1000.0)
    }
    pub fn vmax_acc(&self) -> f64 {
        self.thread / (self.steps_per_rev.max(1) as f64 * self.min_time_acc.max(1e-6) / 1000.0)
    }
    pub fn step(&self) -> f64 {
        self.thread / self.steps_per_rev.max(1) as f64
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Interface {
    Parallel,
    Usb,
    GCode,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Table {
    pub name: String,
    pub x: Axis,
    pub y: Axis,
    /// distance between wire supports (mm)
    pub wire_distance: f64,
    pub x_travel: f64,
    pub y_travel: f64,
    pub zero_x: f64,
    pub zero_y: f64,
    pub reverse_layout: bool,
    pub interface: Interface,
    /// timer value in microseconds
    pub timer_us: f64,
    pub heat_time: f64,
    pub heat_acquisition: bool,
    pub foams: Vec<Foam>,
    /// `ArmVMax` of the old table file. The original only stores it (default 1).
    #[serde(default = "one_u32")]
    pub arm_vmax: u32,
    /// `MargeBlocX` / `MargeBlocZ` of the old table file. The original only stores them.
    #[serde(default)]
    pub marge_bloc_x: i32,
    #[serde(default)]
    pub marge_bloc_z: i32,
    /// `TypeInterf` of the old table file: timer preset 0..5 (see `timer_us_for_type`).
    #[serde(default)]
    pub type_interf: u32,
}

fn one_u32() -> u32 {
    1
}

/// Timer value chosen by `TypeInterf` in the original (function 0x420840):
/// 0 = 500 us, 1 = 250 us, 2 = 100 us, 3 = 125 us, 5 = 100 us; 4 keeps the `Tempo` value.
pub fn timer_us_for_type(type_interf: u32) -> Option<f64> {
    match type_interf {
        0 => Some(500.0),
        1 => Some(250.0),
        2 => Some(100.0),
        3 => Some(125.0),
        5 => Some(100.0),
        _ => None,
    }
}

impl Default for Table {
    fn default() -> Self {
        Table {
            name: "Default".into(),
            x: Axis::default(),
            y: Axis::default(),
            wire_distance: 1500.0,
            x_travel: 1000.0,
            y_travel: 500.0,
            zero_x: 0.0,
            zero_y: 0.0,
            reverse_layout: false,
            interface: Interface::GCode,
            timer_us: 500.0,
            heat_time: 10.0,
            heat_acquisition: true,
            foams: default_foams(),
            arm_vmax: 1,
            marge_bloc_x: 0,
            marge_bloc_z: 0,
            type_interf: 0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Foam {
    pub name: String,
    pub computed_heat: bool,
    /// speed S (mm/s) - max speed in computed mode, calibration speed in fixed mode
    pub vmax: f64,
    pub heat_max: u32,
    pub vmin: f64,
    pub heat_min: u32,
    /// kerf at speed S (mm)
    pub kerf: f64,
    /// kerf at speed S/2 (mm)
    pub kerf_half: f64,
}

impl Foam {
    pub fn named(name: &str) -> Foam {
        Foam {
            name: name.into(),
            computed_heat: true,
            vmax: 4.0,
            heat_max: 70,
            vmin: 1.0,
            heat_min: 30,
            kerf: 0.8,
            kerf_half: 1.5,
        }
    }
    /// kerf reference line through (S, K) and (S/2, K/2)
    pub fn kerf_at(&self, v: f64) -> f64 {
        let s = self.vmax.max(1e-6);
        (self.kerf_half + (self.kerf - self.kerf_half) * (v - s / 2.0) / (s / 2.0)).max(0.0)
    }
    /// heat reference line through (Vmin, Hmin) and (Vmax, Hmax)
    pub fn heat_at(&self, v: f64) -> f64 {
        let d = (self.vmax - self.vmin).abs().max(1e-6);
        self.heat_min as f64 + (self.heat_max as f64 - self.heat_min as f64) * (v - self.vmin) / d
    }
}

/// Name the original selects as current foam on a fresh install (string 0x517258).
pub const DEFAULT_FOAM_NAME: &str = "Poly expansé";

/// Foams the original creates when a table has no foam file (function 0x41cb5e).
pub fn default_foams() -> Vec<Foam> {
    vec![
        Foam { name: "Depron".into(), computed_heat: false, vmax: 2.0, heat_max: 50, vmin: 2.0, heat_min: 50, kerf: 0.8, kerf_half: 1.5 },
        Foam {
            name: "Expanded polystyrene".into(),
            computed_heat: true,
            vmax: 4.0,
            heat_max: 70,
            vmin: 1.0,
            heat_min: 30,
            kerf: 0.8,
            kerf_half: 1.5,
        },
        Foam {
            name: "Extruded Polystyrene".into(),
            computed_heat: true,
            vmax: 3.5,
            heat_max: 80,
            vmin: 1.0,
            heat_min: 45,
            kerf: 0.8,
            kerf_half: 1.5,
        },
    ]
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Colors {
    pub root_upper: [u8; 3],
    pub root_lower: [u8; 3],
    pub tip_upper: [u8; 3],
    pub tip_lower: [u8; 3],
    pub message: [u8; 3],
    pub error: [u8; 3],
}

impl Default for Colors {
    fn default() -> Self {
        Colors {
            root_upper: [255, 0, 0],
            root_lower: [0, 160, 0],
            tip_upper: [255, 0, 0],
            tip_lower: [0, 160, 0],
            message: [0, 160, 0],
            error: [255, 0, 0],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Settings {
    pub tables: Vec<Table>,
    pub current_table: usize,
    pub profile_dir: String,
    pub project_dir: String,
    pub finish_sound: String,
    pub check_new_version: bool,
    pub colors: Colors,
    pub recent: Vec<String>,
    #[serde(default)]
    pub language: crate::i18n::Lang,
    /// interface look: Classic (the original's) or Modern
    #[serde(default)]
    pub ui_mode: crate::theme::UiMode,
    /// variant of the modern interface: dark (the default) or light
    #[serde(default = "default_true")]
    pub modern_dark: bool,
    /// look for a newer version at start, download it and use it after a restart
    #[serde(default = "default_true")]
    pub auto_update: bool,
    /// the welcome card and the tour were seen (or skipped)
    #[serde(default)]
    pub onboarding_done: bool,
}

fn default_true() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        let docs = dirs::document_dir().unwrap_or_else(|| PathBuf::from("."));
        Settings {
            tables: vec![Table::default()],
            current_table: 0,
            profile_dir: docs.join("HotWing").join("profiles").to_string_lossy().to_string(),
            project_dir: docs.join("HotWing").join("projects").to_string_lossy().to_string(),
            finish_sound: String::new(),
            check_new_version: false,
            colors: Colors::default(),
            recent: Vec::new(),
            language: crate::i18n::Lang::default(),
            ui_mode: crate::theme::UiMode::default(),
            modern_dark: true,
            auto_update: true,
            onboarding_done: false,
        }
    }
}

pub fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("HotWing")
}

/// The settings folder used before the program was named HotWing.
fn old_config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("GMFC")
}

impl Settings {
    pub fn path() -> PathBuf {
        config_dir().join("settings.json")
    }
    pub fn load() -> Settings {
        std::fs::read_to_string(Self::path())
            .or_else(|_| std::fs::read_to_string(old_config_dir().join("settings.json")))
            .ok()
            .and_then(|s| serde_json::from_str::<Settings>(&s).ok())
            .map(|mut s| {
                if s.tables.is_empty() {
                    s.tables.push(Table::default());
                }
                s.current_table = s.current_table.min(s.tables.len() - 1);
                s
            })
            .unwrap_or_default()
    }
    pub fn save(&self) -> Result<(), String> {
        let p = Self::path();
        std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(&p, serde_json::to_string_pretty(self).unwrap()).map_err(|e| e.to_string())
    }
    pub fn table(&self) -> &Table {
        &self.tables[self.current_table.min(self.tables.len() - 1)]
    }
    pub fn table_mut(&mut self) -> &mut Table {
        let i = self.current_table.min(self.tables.len() - 1);
        &mut self.tables[i]
    }
}

fn c_int(v: &str) -> Option<i64> {
    // sscanf %d: optional sign, then digits; stops at the first other character
    let v = v.trim_start();
    let end = v
        .char_indices()
        .take_while(|(i, c)| c.is_ascii_digit() || (*i == 0 && (*c == '-' || *c == '+')))
        .map(|(i, c)| i + c.len_utf8())
        .last()?;
    v[..end].parse().ok()
}

fn c_float(v: &str) -> Option<f64> {
    // sscanf %lf: longest leading number
    let v = v.trim_start();
    let mut end = 0;
    for i in (1..=v.len()).rev() {
        if v.is_char_boundary(i) && v[..i].parse::<f64>().is_ok() {
            end = i;
            break;
        }
    }
    if end == 0 {
        None
    } else {
        v[..end].parse().ok()
    }
}

/// Import an old GMFC `<name>_table.bd` file, as the original reader does (0x41be58):
/// one `Key value` per line. `XVmax` and `XVmaxAcc` are times between steps in ms, `Tempo`
/// is the timer in ms. Keys of the right axes (`XD...`, `YD...`) are read by the original and
/// then overwritten with the left axis values (0x41c5c9), so they are ignored here.
/// `VitesseInvSensX/Y` are written as 100 and never read by the original.
pub fn import_table_bd(text: &str, name: &str) -> Table {
    let mut t = Table { name: name.into(), ..Table::default() };
    let mut tempo_ms = 0.5;
    for line in text.lines() {
        let line = line.trim_end_matches('\r');
        let Some((k, v)) = line.split_once(' ') else { continue };
        let i = c_int(v);
        let f = c_float(v);
        macro_rules! int {
            ($e:expr, $ty:ty) => {
                if let Some(i) = i {
                    $e = i as $ty;
                }
            };
        }
        macro_rules! flag {
            ($e:expr) => {
                if let Some(i) = i {
                    $e = i != 0;
                }
            };
        }
        macro_rules! num {
            ($e:expr) => {
                if let Some(f) = f {
                    $e = f;
                }
            };
        }
        match k {
            "TableInv" => flag!(t.reverse_layout),
            "InterfChauf" => flag!(t.heat_acquisition),
            "Tempo" => num!(tempo_ms),
            "Chauffe" => num!(t.heat_time),
            "ArmVMax" => int!(t.arm_vmax, u32),
            "Entraxe" => {
                if let Some(i) = i {
                    t.wire_distance = i as f64;
                }
            }
            "AxesX" => {
                if let Some(i) = i {
                    t.x_travel = i as f64;
                }
            }
            "AxesY" => {
                if let Some(i) = i {
                    t.y_travel = i as f64;
                }
            }
            "ZeroX" => num!(t.zero_x),
            "ZeroY" => num!(t.zero_y),
            "XNtour" => int!(t.x.steps_per_rev, u32),
            "XPasInvSens" => int!(t.x.lost_steps, u32),
            "XPas" => num!(t.x.thread),
            // a time of 0 is replaced by 1 ms; the same value is also the accelerated time
            // until XVmaxAcc is read (0x41c10f)
            "XVmax" => {
                if let Some(f) = f {
                    let f = if f == 0.0 { 1.0 } else { f };
                    t.x.min_time = f;
                    t.x.min_time_acc = f;
                }
            }
            "XVmaxAcc" => num!(t.x.min_time_acc),
            "XPasAcc" => int!(t.x.acc_steps, u32),
            "YNtour" => int!(t.y.steps_per_rev, u32),
            "YPasInvSens" => int!(t.y.lost_steps, u32),
            "YPas" => num!(t.y.thread),
            "YVmax" => {
                if let Some(f) = f {
                    let f = if f == 0.0 { 1.0 } else { f };
                    t.y.min_time = f;
                    t.y.min_time_acc = f;
                }
            }
            "YVmaxAcc" => num!(t.y.min_time_acc),
            "YPasAcc" => int!(t.y.acc_steps, u32),
            "MargeBlocX" => int!(t.marge_bloc_x, i32),
            "MargeBlocZ" => int!(t.marge_bloc_z, i32),
            "InverseXRight" => flag!(t.x.invert_right),
            "InverseYRight" => flag!(t.y.invert_right),
            "InverseXLeft" => flag!(t.x.invert_left),
            "InverseYLeft" => flag!(t.y.invert_left),
            "TypeInterf" => int!(t.type_interf, u32),
            _ => {}
        }
    }
    // the original sets the timer from TypeInterf after reading (0x437f5b); type 4 keeps Tempo
    t.timer_us = timer_us_for_type(t.type_interf).unwrap_or(tempo_ms * 1000.0);
    t
}

/// Write a table in the format and key order of the original writer (0x41d4fd..0x41dd53).
pub fn export_table_bd(t: &Table) -> String {
    let b = |v: bool| v as i32;
    let mut s = String::new();
    s += &format!("TableInv {}\n", b(t.reverse_layout));
    s += &format!("InterfChauf {}\n", b(t.heat_acquisition));
    s += &format!("Tempo {:.6}\n", t.timer_us / 1000.0);
    s += &format!("Chauffe {:.6}\n", t.heat_time);
    s += &format!("ArmVMax {}\n", t.arm_vmax);
    s += &format!("Entraxe {}\n", t.wire_distance as i64);
    s += &format!("AxesX {}\n", t.x_travel as i64);
    s += &format!("AxesY {}\n", t.y_travel as i64);
    s += &format!("ZeroX {:.6}\n", t.zero_x);
    s += &format!("ZeroY {:.6}\n", t.zero_y);
    s += &format!("XNtour {}\n", t.x.steps_per_rev);
    s += &format!("XPasInvSens {}\n", t.x.lost_steps);
    s += &format!("XPas {:.6}\n", t.x.thread);
    s += &format!("XVmax {:.6}\n", t.x.min_time);
    s += "VitesseInvSensX 100\n";
    s += "VitesseInvSensY 100\n";
    s += &format!("YNtour {}\n", t.y.steps_per_rev);
    s += &format!("YPasInvSens {}\n", t.y.lost_steps);
    s += &format!("YPas {:.6}\n", t.y.thread);
    s += &format!("YVmax {:.6}\n", t.y.min_time);
    s += &format!("MargeBlocX {}\n", t.marge_bloc_x);
    s += &format!("MargeBlocZ {}\n", t.marge_bloc_z);
    s += &format!("InverseXRight {}\n", b(t.x.invert_right));
    s += &format!("InverseYRight {}\n", b(t.y.invert_right));
    s += &format!("InverseXLeft {}\n", b(t.x.invert_left));
    s += &format!("InverseYLeft {}\n", b(t.y.invert_left));
    s += &format!("XVmaxAcc {:.6}\n", t.x.min_time_acc);
    s += &format!("YVmaxAcc {:.6}\n", t.y.min_time_acc);
    s += &format!("XPasAcc {}\n", t.x.acc_steps);
    s += &format!("YPasAcc {}\n", t.y.acc_steps);
    s += &format!("TypeInterf {}\n", t.type_interf);
    s
}

/// Table names of an old installation: `TableNames.bd`, one name per line (0x41b380).
pub fn import_table_names(text: &str) -> Vec<String> {
    text.lines().map(|l| l.trim_end_matches('\r')).filter(|l| !l.is_empty()).map(|l| l.to_string()).collect()
}

/// Import an old GMFC `<name>_foam.bd` file as the original reader does (0x41c7d0).
/// First line: `V1`, `V2` or `V3` (no tag is read as V3). Then `name: values`:
/// * V3 `mode vmin vmax kerfS kerfS/2 heat_min heat_max`, mode 1 = fixed heat, 2 = computed;
/// * V2 `speed kerfS kerfS/2 heat` (fixed heat);
/// * V1 `speed kerfS kerfS/2` (fixed heat 75).
pub fn import_foam_bd(text: &str) -> Vec<Foam> {
    let mut out: Vec<Foam> = Vec::new();
    let mut lines = text.lines().map(|l| l.trim_end_matches('\r'));
    let mut version = 3;
    let mut pending: Option<&str> = None;
    match lines.next() {
        Some("V1") => version = 1,
        Some("V2") => version = 2,
        Some("V3") => {}
        Some(l) => pending = Some(l),
        None => {}
    }
    for line in pending.into_iter().chain(lines) {
        // the name ends at the first ':' (0x41c96f)
        let Some((name, rest)) = line.split_once(':') else { continue };
        let v: Vec<&str> = rest.split_whitespace().collect();
        let f = |i: usize| v.get(i).and_then(|s| c_float(s));
        let d = |i: usize| v.get(i).and_then(|s| c_int(s));
        let foam = match version {
            1 => {
                let (Some(a), c, k) = (f(0), f(1), f(2)) else { continue };
                Foam {
                    name: name.to_string(),
                    computed_heat: false,
                    vmax: a,
                    vmin: a,
                    kerf: c.unwrap_or(0.0),
                    kerf_half: k.unwrap_or(0.0),
                    heat_min: 75,
                    heat_max: 75,
                }
            }
            2 => {
                let (Some(a), c, k, h) = (f(0), f(1), f(2), d(3)) else { continue };
                let h = h.unwrap_or(0).max(0) as u32;
                Foam {
                    name: name.to_string(),
                    computed_heat: false,
                    vmax: a,
                    vmin: a,
                    kerf: c.unwrap_or(0.0),
                    kerf_half: k.unwrap_or(0.0),
                    heat_min: h,
                    heat_max: h,
                }
            }
            _ => {
                let Some(mode) = d(0) else { continue };
                Foam {
                    name: name.to_string(),
                    computed_heat: mode == 2,
                    vmin: f(1).unwrap_or(0.0),
                    vmax: f(2).unwrap_or(0.0),
                    kerf: f(3).unwrap_or(0.0),
                    kerf_half: f(4).unwrap_or(0.0),
                    heat_min: d(5).unwrap_or(0).max(0) as u32,
                    heat_max: d(6).unwrap_or(0).max(0) as u32,
                }
            }
        };
        // foams are kept by name; a repeated name replaces the earlier one
        if let Some(old) = out.iter_mut().find(|o| o.name == foam.name) {
            *old = foam;
        } else {
            out.push(foam);
        }
    }
    out
}

/// Write foams as the original writer does (0x41dda0): `V3`, then
/// `name: mode vmin vmax kerfS kerfS/2 heat_min heat_max`.
pub fn export_foam_bd(foams: &[Foam]) -> String {
    let mut s = String::from("V3\n");
    for f in foams {
        s += &format!(
            "{}: {} {:.6} {:.6} {:.6} {:.6} {} {}\n",
            f.name,
            if f.computed_heat { 2 } else { 1 },
            f.vmin,
            f.vmax,
            f.kerf,
            f.kerf_half,
            f.heat_min,
            f.heat_max
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn max_speed() {
        let a = Axis::default();
        assert!((a.vmax() - 4.16666).abs() < 1e-3);
    }
    #[test]
    fn kerf_line() {
        let f = Foam::named("x");
        assert!((f.kerf_at(4.0) - 0.8).abs() < 1e-9);
        assert!((f.kerf_at(2.0) - 1.5).abs() < 1e-9);
    }
    #[test]
    fn foam_roundtrip() {
        let f = default_foams();
        let text = export_foam_bd(&f);
        assert!(text.starts_with("V3\nDepron: 1 2.000000 2.000000 0.800000 1.500000 50 50\n"), "{text}");
        let g = import_foam_bd(&text);
        assert_eq!(g, f);
    }

    /// The values recorded in mechanics.json are the ones the program uses.
    #[test]
    fn mechanics_sheet_matches_program() {
        let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/mechanics.json")).unwrap();
        let v: serde_json::Value = serde_json::from_str(&text).unwrap();
        let get = |name: &str| -> f64 {
            v["values"].as_array().unwrap().iter().find(|x| x["name"] == name).and_then(|x| x["value"].as_f64()).unwrap_or_else(|| panic!("{name}"))
        };
        let t = Table::default();
        let f = t.foams.iter().find(|f| f.name == "Expanded polystyrene").unwrap();
        let p = crate::model::Panel::default();
        let o = crate::cut::CutOptions::default();
        let x = crate::model::XLe::default();
        let checks: Vec<(&str, f64)> = vec![
            ("steps per revolution", t.x.steps_per_rev as f64),
            ("screw thread", t.x.thread),
            ("min time between steps", t.x.min_time),
            ("acceleration steps", t.x.acc_steps as f64),
            ("distance between wire supports", t.wire_distance),
            ("X axis travel", t.x_travel),
            ("Y axis travel", t.y_travel),
            ("timer value", t.timer_us),
            ("time for wire heating", t.heat_time),
            ("foam max speed", f.vmax),
            ("foam heat at max speed", f.heat_max as f64),
            ("foam min speed", f.vmin),
            ("foam heat at min speed", f.heat_min as f64),
            ("kerf at speed S", f.kerf),
            ("kerf at speed S/2", f.kerf_half),
            ("default foam thickness", p.foam_thickness),
            ("default panel span", p.span),
            ("default chord", p.root.chord),
            ("default basic height", p.root.basic_height),
            ("max spars per panel", p.spars.len() as f64),
            ("X LE length l", x.length),
            ("default block offset X0", o.offset_x0),
            ("default clearance", o.clearance),
            ("X LE heights h1 h2", x.h1),
            ("default margin outside block", o.margin_outside),
            ("default root axis offset", o.root_axis_offset),
        ];
        for (name, prog) in checks {
            assert!((get(name) - prog).abs() < 1e-6, "{name}: sheet {} program {}", get(name), prog);
        }
        // camber / thickness of the default profile, as the original reports them
        let (c, th) = crate::profile::default_profile().camber_thickness();
        assert!((c * 100.0 - get("default profile camber")).abs() < 0.01, "camber {c}");
        assert!((th * 100.0 - get("default profile thickness")).abs() < 0.01, "thickness {th}");
        // max axis speed shown by the original's table dialog: 4.16666 mm/s
        assert!((t.x.vmax() - 1.0 / (48.0 * 0.005)).abs() < 1e-9);
    }
}
