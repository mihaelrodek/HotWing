//! Whole-program checks: projects, wing figures, profiles, cut files and the two languages.

use crate::config::{Foam, Table};
use crate::cut::{self, CutOptions, GcodeOptions};
use crate::i18n::{self, Lang};
use crate::model::{Ellipse, EllipseCalc, Panel, Project};
use crate::profile;

fn close(a: f64, b: f64, eps: f64) -> bool {
    (a - b).abs() <= eps
}

// ------------------------------------------------------------------ projects and wing figures

#[test]
fn project_survives_save_and_open() {
    let mut p = Project::default();
    p.panels.push(Panel::default());
    p.panels[1].span = 210.0;
    p.panels[1].sweep = 25.0;
    p.comments = "test wing".into();
    p.current = 1;
    let text = serde_json::to_string_pretty(&p).unwrap();
    let back: Project = serde_json::from_str(&text).unwrap();
    assert_eq!(back.panels.len(), 2);
    assert_eq!((back.current, back.comments.as_str()), (1, "test wing"));
    assert!(close(back.panels[1].span, 210.0, 1e-12) && close(back.panels[1].sweep, 25.0, 1e-12));
    // saving the opened project again gives the same file
    let again: Project = serde_json::from_str(&serde_json::to_string_pretty(&back).unwrap()).unwrap();
    assert_eq!(serde_json::to_string_pretty(&back).unwrap(), serde_json::to_string_pretty(&again).unwrap());
}

#[test]
fn rectangular_wing_figures() {
    // one 300 mm panel, 150 mm chord: MAC = chord, at half span, 4.5 dm²
    let p = Project::default();
    let (avc, dist, surf) = crate::views::mac(&p);
    assert!(close(avc, 150.0, 1e-9), "{avc}");
    assert!(close(dist, 150.0, 1e-9), "{dist}");
    assert!(close(surf, 4.5, 1e-9), "{surf}");
}

#[test]
fn tapered_wing_figures() {
    // root 200, tip 100, span 300: MAC = 2/3 (cr²+cr·ct+ct²)/(cr+ct) = 155.56
    let mut p = Project::default();
    let pan = p.panel_mut();
    pan.root.chord = 200.0;
    pan.diff_root_tip = true;
    pan.tip = pan.root.clone();
    pan.tip.chord = 100.0;
    let (avc, dist, surf) = crate::views::mac(&p);
    assert!(close(avc, 2.0 / 3.0 * (40000.0 + 20000.0 + 10000.0) / 300.0, 1e-6), "{avc}");
    // distance of the MAC from the root: span/3 (cr+2ct)/(cr+ct) = 133.33
    assert!(close(dist, 300.0 / 3.0 * (200.0 + 200.0) / 300.0, 1e-6), "{dist}");
    assert!(close(surf, 4.5, 1e-9), "{surf}");
}

#[test]
fn split_keeps_span_and_area() {
    let mut p = Project::default();
    p.panel_mut().diff_root_tip = true;
    p.panel_mut().tip.chord = 100.0;
    let (span, area) = (p.total_span(), p.total_area());
    p.split_current(40.0);
    assert_eq!(p.panels.len(), 2);
    assert!(close(p.total_span(), span, 1e-9));
    assert!(close(p.total_area(), area, 1e-9));
    assert!(close(p.panels[0].tip.chord, p.panels[1].root.chord, 1e-9));
}

#[test]
fn align_copies_tip_on_next_root() {
    let mut p = Project::default();
    p.panel_mut().diff_root_tip = true;
    p.panel_mut().tip.chord = 120.0;
    p.panels.push(Panel::default());
    p.align();
    assert!(close(p.panels[1].root.chord, 120.0, 1e-9));
}

// ------------------------------------------------------------------ profiles

#[test]
fn dat_export_reads_back() {
    let a = profile::default_profile();
    let text = a.to_dat();
    let b = profile::load_coordinates(&text, "x.dat").unwrap();
    let (c1, t1) = a.camber_thickness();
    let (c2, t2) = b.camber_thickness();
    assert!(close(c1, c2, 1e-4) && close(t1, t2, 1e-4), "{c1} {c2} {t1} {t2}");
}

#[test]
fn bad_files_are_refused() {
    assert!(profile::load_coordinates("hello", "x.dat").is_err());
    assert!(profile::load_dxf("0\nEOF\n").is_err());
}

#[test]
fn dxf_polyline_is_read() {
    // 0x444bc0: a LWPOLYLINE is read from its AcDbPolyline marker, group 90 first
    let head = "0\nSECTION\n2\nENTITIES\n0\nLWPOLYLINE\n5\n2A\n100\nAcDbEntity\n8\n0\n100\nAcDbPolyline\n90\n4\n70\n1\n";
    let dxf = format!("{head}10\n0\n20\n0\n10\n100\n20\n0\n10\n100\n20\n50\n10\n0\n20\n50\n0\nENDSEC\n0\nEOF\n");
    // the closed flag of a LWPOLYLINE is not used: 4 points
    assert_eq!(profile::load_dxf(&dxf).unwrap(), vec![[0.0, 0.0], [100.0, 0.0], [100.0, 50.0], [0.0, 50.0]]);
    // without the marker (not a file of AutoCAD R13 or later) nothing is found
    assert!(profile::load_dxf(&dxf.replace("100\nAcDbPolyline\n", "")).is_err());
}

// ------------------------------------------------------------------ cut files

#[test]
fn cut_script_and_gcode_round_trip() {
    let r = cut::plan_panel(&Panel::default(), &Table::default(), Some(&Foam::named("x")), &CutOptions::default());
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let back = cut::parse_cut(&cut::write_cut(&r.traj, &Table::default(), false)).unwrap();
    // 0x41f210: the first T line of a script only sets the position, so the warm-up wait is not read back
    let warm = Table::default().heat_time;
    assert!(close(back.total_time() + warm, r.traj.total_time(), 0.01), "{} {}", back.total_time(), r.traj.total_time());
    let g = cut::write_gcode(&r.traj, &GcodeOptions::default());
    assert!(g.starts_with("; HotWing hot wire cut"));
    assert!(g.trim_end().ends_with("M30"));
}

#[test]
fn files_stay_in_english_whatever_the_language() {
    // .cut scripts and G-code are read by controllers: the language must never change them
    let plan = || cut::plan_panel(&Panel::default(), &Table::default(), Some(&Foam::named("x")), &CutOptions::default());
    i18n::set_lang(Lang::Hr);
    let hr = plan();
    let (hr_cut, hr_g) = (cut::write_cut(&hr.traj, &Table::default(), true), cut::write_gcode(&hr.traj, &GcodeOptions::default()));
    i18n::set_lang(Lang::En);
    let en = plan();
    let (en_cut, en_g) = (cut::write_cut(&en.traj, &Table::default(), true), cut::write_gcode(&en.traj, &GcodeOptions::default()));
    i18n::set_lang(Lang::Hr);
    assert_eq!(hr_cut, en_cut);
    assert_eq!(hr_g, en_g);
    assert!(en_cut.contains("// Tempo"));
}

#[test]
fn short_and_long_times() {
    i18n::set_lang(Lang::En);
    assert_eq!(cut::fmt_time(42.0), "42 sec");
    assert_eq!(cut::fmt_time(125.0), "2 min 5 sec");
    i18n::set_lang(Lang::Hr);
    assert_eq!(cut::fmt_time(125.0), "2 min 5 s");
}

#[test]
fn out_of_table_cut_is_reported() {
    let mut p = Panel::default();
    p.span = 5000.0;
    let r = cut::plan_panel(&p, &Table::default(), Some(&Foam::named("x")), &CutOptions::default());
    assert!(!r.errors.is_empty());
}

// ------------------------------------------------------------------ languages

/// Every text the windows show through `tr`/`trd` has a Croatian version (names of keys,
/// axes and units are the same in both languages).
#[test]
fn every_screen_text_has_a_croatian_version() {
    let same = ["HotWing", " in", " mm", " mm/s", "X", "Y", "XG", "YG", "XD", "YD", "Panel 1 cut"];
    let keys: std::collections::HashSet<&str> = crate::i18n_hr::HR.iter().map(|(e, _)| *e).collect();
    let mut missing = Vec::new();
    for src in [include_str!("app.rs"), include_str!("dialogs.rs"), include_str!("views.rs")] {
        for part in src.split("tr(\"").skip(1).chain(src.split("trd(&\"").skip(1)) {
            let mut text = String::new();
            let mut chars = part.chars();
            while let Some(c) = chars.next() {
                match c {
                    '\\' => match chars.next() {
                        Some('n') => text.push('\n'),
                        Some(o) => text.push(o),
                        None => {}
                    },
                    '"' => break,
                    _ => text.push(c),
                }
            }
            if text.starts_with("Ctrl+") || same.contains(&text.as_str()) {
                continue;
            }
            if !keys.contains(text.as_str()) && !missing.contains(&text) {
                missing.push(text);
            }
        }
    }
    assert!(missing.is_empty(), "no Croatian text for: {missing:#?}");
}

#[test]
fn croatian_entries_are_unique_and_complete() {
    let mut seen = std::collections::HashSet::new();
    for (en, hr) in crate::i18n_hr::HR {
        assert!(seen.insert(*en), "twice: {en}");
        assert!(!hr.trim().is_empty(), "empty: {en}");
        assert_eq!(en.matches("{}").count(), hr.matches("{}").count(), "parts differ: {en}");
    }
    assert_eq!(crate::i18n_hr::HELP_HR.len(), crate::dialogs::HELP.len());
}

#[test]
fn messages_with_numbers_are_translated() {
    i18n::set_lang(Lang::Hr);
    assert_eq!(i18n::trd("Total time 2 min 5 s"), "Ukupno vrijeme 2 min 5 s");
    assert_eq!(i18n::trd("Upper surface cut, point 12"), "Rez gornjake, točka 12");
    assert_eq!(i18n::trd("XG axis limit overflow : 3.5 mm"), "Prekoračena granica osi XG : 3.5 mm");
    assert_eq!(i18n::trd("Speed limit: Maximum cut speed (foam)"), "Ograničenje brzine: Najveća brzina rezanja (pjena)");
    assert_eq!(i18n::trd("something else 12"), "something else 12");
    i18n::set_lang(Lang::En);
    assert_eq!(i18n::trd("Total time 2 min 5 sec"), "Total time 2 min 5 sec");
    i18n::set_lang(Lang::Hr);
}

#[test]
fn every_cut_error_and_step_is_translated() {
    // plan a cut that hits several messages and check none stays in English
    i18n::set_lang(Lang::Hr);
    let mut p = Panel::default();
    p.span = 5000.0;
    p.spars[0].active = true;
    let r = cut::plan_panel(&p, &Table::default(), Some(&Foam::named("x")), &CutOptions::default());
    for line in r.errors.iter().chain(r.info.iter()) {
        assert_ne!(&i18n::trd(line), line, "not translated: {line}");
    }
    let ok = cut::plan_panel(&Panel::default(), &Table::default(), Some(&Foam::named("x")), &CutOptions::default());
    for seg in &ok.traj.segs {
        if let cut::Seg::Comment(c) = seg {
            assert_ne!(&i18n::trd(c), c, "step not translated: {c}");
        }
    }
}

// ------------------------------------------------------------------ .cnc files of the original program

#[test]
fn cnc_project_survives_write_and_read() {
    use crate::cnc::{self, DocCut, PanelCut};
    use crate::model::{LeCut, SparKind, TeCut};
    let mut p = Project::default();
    p.panels.push(Panel::default());
    p.comments = "krilo \u{e9}".into();
    p.foam = "Depron".into();
    {
        let a = &mut p.panels[0];
        a.span = 420.5;
        a.sweep = 31.0;
        a.diff_root_tip = true;
        a.tip.chord = 110.0;
        a.tip.washout = -2.0;
        a.root.xle.h1 = 6.0;
        a.le_cut = LeCut::X;
        a.te_cut = TeCut::Upper;
        a.dihedral_in_degree = true;
        a.dihedral = 3.0;
        a.spars[0].active = true;
        a.spars[0].label = "main".into();
        a.spars[0].kind = SparKind::UpperRound;
        a.spars[0].tip_width = 3.0;
        a.spars[1].prop_thickness = true;
        a.spars[1].in_percent = false;
    }
    p.panels[1].x_centered = true;
    p.panels[1].wing_panel = false;
    let pc = vec![PanelCut { offset_x0: 33, repeat: 2, speed_mode: 1, speed: 2.5, ..Default::default() }, PanelCut::default()];
    let dc = DocCut { wing_side: 1, kerf_profile: true, unknown_tail: 1.5, ..Default::default() };
    let bytes = cnc::write(&p, &pc, &dc);
    // compound file; its stream starts with the item count 0, then the version
    let stream = cnc::contents(&bytes).unwrap();
    assert_eq!(&stream[..4], &[0u8; 4]);
    assert_eq!(&stream[4..12], &101016.0f64.to_le_bytes());
    let doc = cnc::read(&bytes).unwrap();
    assert_eq!(doc.version, 1016);
    assert_eq!(doc.edition, 1);
    assert_eq!(doc.panel_cut, pc);
    assert_eq!(doc.doc_cut, dc);
    assert_eq!(doc.project.panels.len(), 2);
    assert_eq!(doc.project.comments, p.comments);
    assert_eq!(doc.project.foam, "Depron");
    for (a, b) in doc.project.panels.iter().zip(p.panels.iter()) {
        assert_eq!(a.span, b.span);
        assert_eq!(a.sweep, b.sweep);
        assert_eq!(a.le_cut, b.le_cut);
        assert_eq!(a.te_cut, b.te_cut);
        assert_eq!(a.x_centered, b.x_centered);
        assert_eq!(a.wing_panel, b.wing_panel);
        assert_eq!(a.dihedral, b.dihedral);
        assert_eq!(a.spars, b.spars);
        assert_eq!(a.root.xle, b.root.xle);
        assert_eq!(a.tip_section().chord, b.tip_section().chord);
        assert_eq!(a.tip_section().washout, b.tip_section().washout);
        assert_eq!(a.root.airfoil.name, b.root.airfoil.name);
        if b.wing_panel {
            assert_eq!(a.root.airfoil.upper.len(), b.root.airfoil.upper.len());
            assert!(close(a.root.camber, b.root.camber, 1e-6));
            assert!(close(a.root.thickness, b.root.thickness, 1e-6));
        } else {
            // no wing panel: read as one curve (the two stored lists joined, 0x450df0)
            assert!(a.root.airfoil.is_complex());
            assert_eq!(a.root.airfoil.curve.len(), b.root.airfoil.upper.len() + b.root.airfoil.lower.len() - 1);
        }
    }
    // a second write gives the same bytes (a curve is stored split at its first point)
    let again = cnc::write(&doc.project, &doc.panel_cut, &doc.doc_cut);
    let doc2 = cnc::read(&again).unwrap();
    assert_eq!(doc2.project, doc.project);
    assert_eq!(cnc::write(&doc2.project, &doc2.panel_cut, &doc2.doc_cut), again);
    assert!(cnc::read(&bytes[..bytes.len() - 3]).is_err());
    assert!(cnc::read(b"{ \"panels\": [] }").is_err());
}

/// Bytes built by hand in the order of the original's Serialize functions
/// (document 0x4528d0, panel 0x453af0, section 0x450640, spar 0x454220), version 1016, PRO.
#[test]
fn cnc_hand_built_file_is_read() {
    fn i(b: &mut Vec<u8>, v: i32) {
        b.extend_from_slice(&v.to_le_bytes());
    }
    fn f(b: &mut Vec<u8>, v: f64) {
        b.extend_from_slice(&v.to_le_bytes());
    }
    fn s(b: &mut Vec<u8>, t: &str) {
        b.push(t.len() as u8);
        b.extend_from_slice(t.as_bytes());
    }
    fn section(b: &mut Vec<u8>, chord: f64, name: &str) {
        // basic height, chord, LE margin, TE margin, skin, washout, h1, h2, l, beta, alpha, unknown
        for v in [12.0, chord, 1.0, 2.0, 0.6, 1.5, 5.0, 6.0, 10.0, 40.0, 45.0, 0.0] {
            f(b, v);
        }
        b.extend_from_slice(&3u16.to_le_bytes()); // upper surface, leading edge first
        for q in [[0.0, 0.0], [0.5, 0.08], [1.0, 0.0]] {
            f(b, q[0]);
            f(b, q[1]);
        }
        b.extend_from_slice(&3u16.to_le_bytes()); // lower surface, leading edge first
        for q in [[0.0, 0.0], [0.5, -0.04], [1.0, 0.0]] {
            f(b, q[0]);
            f(b, q[1]);
        }
        i(b, 0);
        s(b, name);
    }
    let mut b = Vec::new();
    f(&mut b, 101016.0);
    i(&mut b, 1); // one panel
    i(&mut b, 1); // different root/tip
    f(&mut b, 25.0); // sweep
    i(&mut b, 1); // intermediate cut
    i(&mut b, 120); // intermediate Z
    i(&mut b, 1); // LE: horizontal
    i(&mut b, 2); // TE: both
    f(&mut b, 600.0); // span
    f(&mut b, 40.0); // foam thickness
    i(&mut b, 1); // skin
    i(&mut b, 15); // X0
    i(&mut b, 0); // centered
    i(&mut b, 4); // root axis offset
    i(&mut b, 1); // wing panel
    i(&mut b, 1); // dihedral in degree
    f(&mut b, 2.5); // dihedral
    i(&mut b, 3); // repeat
    i(&mut b, 1); // intertwined
    i(&mut b, 0); // separation
    i(&mut b, 0); // +0x3e4
    i(&mut b, 0); // X centered
    i(&mut b, 7); // wedge Y0
    i(&mut b, 1); // speed: user choice
    f(&mut b, 3.25); // speed
    i(&mut b, 1); // cutting with acceleration
    f(&mut b, 8.0); // margin outside block
    i(&mut b, 0); // accelerated positioning
    i(&mut b, 0); // +0x3e8
    section(&mut b, 200.0, "ROOT");
    section(&mut b, 140.0, "TIP");
    for n in 0..10 {
        i(&mut b, (n == 0) as i32); // active
        s(&mut b, if n == 0 { "Spar" } else { "Inactive" });
        i(&mut b, 2); // widths independent
        f(&mut b, 6.0); // root width
        f(&mut b, 4.0); // tip width
        f(&mut b, 3.0); // root thickness
        f(&mut b, 30.0); // position
        i(&mut b, 2); // type: second button = upper surface spar
        i(&mut b, 1); // thickness proportional
        f(&mut b, 2.0); // tip thickness
        i(&mut b, 1); // in percent
        i(&mut b, 0);
        f(&mut b, 30.0);
    }
    i(&mut b, 0); // wing side
    i(&mut b, 1); // spline
    i(&mut b, 0); // intermediate section
    i(&mut b, 0); // +0xb8
    i(&mut b, 0); // cut order
    i(&mut b, 1); // kerf: profile
    i(&mut b, 1); // (stored two times)
    i(&mut b, 0); // kerf: ref. lower surface
    s(&mut b, "Depron");
    f(&mut b, 0.0);
    s(&mut b, "hello");

    let doc = crate::cnc::read(&b).unwrap();
    let p = &doc.project.panels[0];
    assert_eq!(doc.project.foam, "Depron");
    assert_eq!(doc.project.comments, "hello");
    assert!(p.diff_root_tip && p.skin && p.wing_panel && p.dihedral_in_degree && p.smooth);
    assert_eq!((p.span, p.sweep, p.foam_thickness, p.dihedral), (600.0, 25.0, 40.0, 2.5));
    assert_eq!(p.le_cut, crate::model::LeCut::Horizontal);
    assert_eq!(p.te_cut, crate::model::TeCut::Both);
    assert_eq!((p.root.chord, p.tip.chord), (200.0, 140.0));
    assert_eq!((p.root.basic_height, p.root.le_margin, p.root.te_margin, p.root.skin, p.root.washout), (12.0, 1.0, 2.0, 0.6, 1.5));
    assert_eq!((p.root.xle.h1, p.root.xle.h2, p.root.xle.length, p.root.xle.beta, p.root.xle.alpha), (5.0, 6.0, 10.0, 40.0, 45.0));
    assert_eq!(p.root.airfoil.name, "ROOT");
    assert_eq!(p.tip.airfoil.name, "TIP");
    assert_eq!(p.root.airfoil.upper[1], [0.5, 0.08]);
    assert_eq!(p.root.airfoil.lower[1], [0.5, -0.04]);
    let sp = &p.spars[0];
    assert!(sp.active && sp.in_percent && sp.prop_thickness && !sp.prop_width);
    assert_eq!(sp.kind, crate::model::SparKind::UpperSpar);
    assert_eq!((sp.root_width, sp.tip_width, sp.root_thickness, sp.tip_thickness, sp.position), (6.0, 4.0, 3.0, 2.0, 30.0));
    assert!(!p.spars[1].active);
    let c = &doc.panel_cut[0];
    assert!(c.intermediate && !c.centered && c.intertwined && !c.separation && c.accel_cut);
    assert_eq!((c.intermediate_z, c.offset_x0, c.root_axis_offset, c.repeat, c.wedge_y0, c.speed_mode), (120, 15, 4, 3, 7, 1));
    assert_eq!((c.speed, c.margin_outside), (3.25, 8.0));
    assert!(doc.doc_cut.kerf_profile && !doc.doc_cut.kerf_lower_ref);
}

// ------------------------------------------------------------------ cut rules of the original

fn moves(t: &cut::Trajectory) -> Vec<(String, f64, [f64; 4])> {
    let mut label = String::new();
    let mut v = Vec::new();
    for s in &t.segs {
        match s {
            cut::Seg::Comment(c) => label = c.clone(),
            cut::Seg::Move { t, xg, yg, xd, yd } => v.push((label.clone(), *t, [*xg, *yg, *xd, *yd])),
            _ => {}
        }
    }
    v
}

/// 0x45dfb0: half kerf. Computed heat: K/2 + (ratio - 1)(K - K2); fixed heat: the line through
/// (S, K) and (S/2, K2), halved; never below zero.
#[test]
fn half_kerf_follows_the_original() {
    let mut f = Foam::named("x"); // S 4, K 0.8, K2 1.5
    assert!(close(cut::half_kerf(&f, 3.0, 1.0), 0.4, 1e-12));
    assert!(close(cut::half_kerf(&f, 3.0, 0.5), 0.75, 1e-12));
    f.computed_heat = false;
    assert!(close(cut::half_kerf(&f, 4.0, 1.0), 0.4, 1e-12));
    assert!(close(cut::half_kerf(&f, 4.0, 0.5), 0.75, 1e-12));
    assert!(close(cut::half_kerf(&f, 2.0, 1.0), 0.75, 1e-12));
    assert_eq!(cut::half_kerf(&f, 40.0, 1.0), 0.0);
}

/// 0x45e2c0: computed heat is the whole part of the heat line; fixed heat is the stored value.
#[test]
fn heat_is_truncated_like_the_original() {
    let mut f = Foam::named("x"); // (1, 30) .. (4, 70)
    assert_eq!(cut::heat_for(&f, 2.0), 43.0); // 43.33
    f.computed_heat = false;
    assert_eq!(cut::heat_for(&f, 2.0), 70.0);
}

/// 0x43dec0: "Ref. Lower Surface" lifts the profile by half a kerf, by a full kerf with
/// "Profile"; "Profile" moves the leading edge point half a kerf forward.
#[test]
fn kerf_options_lift_and_widen_the_profile() {
    let plan = |profile: bool, lower: bool| {
        let o = CutOptions { kerf_profile: profile, kerf_lower_ref: lower, ..CutOptions::default() };
        cut::plan_panel(&Panel::default(), &Table::default(), Some(&Foam::named("x")), &o)
    };
    let le = |r: &cut::CutResult| r.root_path.iter().cloned().fold([f64::MAX, 0.0], |a, p| if p[0] < a[0] { p } else { a });
    let none = le(&plan(false, false));
    let lower = le(&plan(false, true));
    let both = le(&plan(true, true));
    let profile = le(&plan(true, false));
    assert!(close(lower[1] - none[1], 0.4, 1e-9), "{lower:?} {none:?}");
    assert!(close(both[1] - profile[1], 0.8, 1e-9), "{both:?} {profile:?}");
    assert!(none[0] - profile[0] > 0.0 && none[0] - profile[0] <= 0.4 + 1e-9, "{none:?} {profile:?}");
}

/// 0x432bf0: a profile move takes root length / speed; 0x435ee0: the cut starts with the
/// warm-up wait; every record carries its label (0x432250).
#[test]
fn records_have_labels_and_root_speed_timing() {
    let o = CutOptions { speed: cut::SpeedChoice::User, user_speed: 2.0, ..CutOptions::default() };
    let r = cut::plan_panel(&Panel::default(), &Table::default(), Some(&Foam::named("x")), &o);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let m = moves(&r.traj);
    assert_eq!(m[0].0, "Tempo");
    assert!(close(m[0].1, Table::default().heat_time, 1e-9));
    let comments = r.traj.segs.iter().filter(|s| matches!(s, cut::Seg::Comment(_))).count();
    // one more label: the heat record "Chauffe" at the head of the list (0x431f50)
    assert_eq!(comments, m.len() + 1);
    // root and tip are the same section: both axes run the same path at 2 mm/s
    for w in m.windows(2) {
        if w[1].0.contains(", point ") {
            let d = (w[1].2[0] - w[0].2[0]).hypot(w[1].2[1] - w[0].2[1]);
            assert!(close(w[1].1, d / 2.0, 1e-9), "{:?}", w[1]);
        }
    }
    assert_eq!(m.last().unwrap().2, [0.0; 4]);
    assert_eq!(m.last().unwrap().0, "Return to the initial position");
}

/// 0x4395e0 / 0x432bf0 mode 4: a free move of n steps takes acc * tNoAcc + (n - acc + 3) * tAcc
/// when n > 2 * acc, else n * tNoAcc; steps are whole (0x435230).
#[test]
fn free_moves_use_the_acceleration_ramp() {
    let mut t = Table::default();
    t.x.min_time = 5.0;
    t.x.min_time_acc = 2.0;
    t.x.acc_steps = 20;
    t.y = t.x.clone();
    let f = Foam::named("x");
    let per_mm = t.x.steps_per_rev as f64 / t.x.thread;
    let tr = cut::steps_traj(&t, &f, 2.0, None, &[cut::Step::Rapid([10.0, 0.0], [10.0, 0.0], "a".into()), cut::Step::Rapid([10.0, 0.5], [10.0, 0.5], "b".into())]);
    let m = moves(&tr);
    let n = (10.0 * per_mm).trunc();
    assert!(close(m[1].1, (20.0 * 5.0 + (n - 20.0 + 3.0) * 2.0) / 1000.0, 1e-9), "{}", m[1].1);
    let n2 = (0.5 * per_mm).trunc();
    assert!(n2 <= 40.0);
    assert!(close(m[2].1, n2 * 5.0 / 1000.0, 1e-9), "{}", m[2].1);
}

/// 0x435230: a cutting move whose step period is below the step time with acceleration is
/// error 10010.
#[test]
fn too_fast_user_speed_is_reported() {
    let o = CutOptions { speed: cut::SpeedChoice::User, user_speed: 40.0, ..CutOptions::default() };
    let r = cut::plan_panel(&Panel::default(), &Table::default(), Some(&Foam::named("x")), &o);
    assert!(r.errors.iter().any(|e| e.starts_with("Speed above step motor limit")), "{:?}", r.errors);
}

/// 0x436b10 / 0x436b60: the maximum speed comes from whole steps and is cut to 1/100 mm/s;
/// with it no move is above the step motor limit.
#[test]
fn maximum_speed_is_whole_hundredths_and_within_the_motors() {
    let r = cut::plan_panel(&Panel::default(), &Table::default(), Some(&Foam::named("x")), &CutOptions::default());
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    assert!(close(r.speed * 100.0, (r.speed * 100.0).round(), 1e-6), "{}", r.speed);
    assert!(!r.limit_label.is_empty());
}

/// 0x43dec0 / 0x441810: trimming "Before" cuts down at the leading edge margin and behind the
/// trailing edge with a 4000 ms dwell on the table (0x5176b0); "Only" stops after them, rising
/// to 5 mm (0x514de0) and leaving with "Sortie BF".
#[test]
fn block_trimming_modes_follow_the_original() {
    let plan = |t: cut::Trimming| {
        let o = CutOptions { trimming: t, ..CutOptions::default() };
        cut::plan_panel(&Panel::default(), &Table::default(), Some(&Foam::named("x")), &o)
    };
    let dwell = |r: &cut::CutResult| moves(&r.traj).iter().filter(|m| m.0 == "Tempo" && close(m.1, 4.0, 1e-9)).count();
    assert_eq!(dwell(&plan(cut::Trimming::None)), 0);
    assert_eq!(dwell(&plan(cut::Trimming::Before)), 2);
    assert_eq!(dwell(&plan(cut::Trimming::After)), 2);
    let only = plan(cut::Trimming::Only);
    assert_eq!(dwell(&only), 2);
    let m = moves(&only.traj);
    assert!(m.iter().all(|x| !x.0.contains("surface cut")));
    let s = m.iter().position(|x| x.0 == "Sortie BF").unwrap();
    assert_eq!(m[s].2, [0.0, 5.0, 0.0, 5.0]);
    // "While" with no leading edge margin: shaping at the leading edge and behind the trailing edge
    let w = plan(cut::Trimming::While);
    assert_eq!(dwell(&w), 2);
    assert!(moves(&w.traj).iter().any(|x| x.0 == "Block shaping at leading edge"));
}

/// 0x43dec0: the entry runs 2 mm (0x5127c0) before the trailing edge end point; without
/// "Accelerated Positioning" the wire first rises above zero.
#[test]
fn entry_follows_accelerated_positioning() {
    let plan = |acc: bool| {
        let o = CutOptions { raise_at_max: acc, ..CutOptions::default() };
        moves(&cut::plan_panel(&Panel::default(), &Table::default(), Some(&Foam::named("x")), &o).traj)
    };
    let (slow, fast) = (plan(false), plan(true));
    assert_eq!(slow[1].2[0], 0.0);
    assert!(slow[1].2[1] > 0.0);
    assert!(fast[1].2[0] > 0.0);
    for m in [&slow, &fast] {
        assert!(close(m[3].2[0] - m[2].2[0], 2.0, 1e-9), "{:?} {:?}", m[2], m[3]);
        assert_eq!(m[3].2[1], m[2].2[1]);
    }
}

/// 0x43dec0: repeated cores are cut from the top one down; "intertwined" doubles the count and
/// turns every other core upside down.
#[test]
fn repeat_starts_with_the_top_core() {
    let p = Panel::default();
    let o = CutOptions { repeat: 2, ..CutOptions::default() };
    let m = moves(&cut::plan_panel(&p, &Table::default(), Some(&Foam::named("x")), &o).traj);
    let ins: Vec<f64> = m.iter().filter(|x| x.0 == "Cut of trailing edge prolongation (input)").map(|x| x.2[1]).collect();
    assert_eq!(ins.len(), 2);
    assert!(close(ins[0] - ins[1], p.foam_thickness, 1e-9), "{ins:?}");
    let o = CutOptions { repeat: 2, intertwined: true, ..CutOptions::default() };
    let m = moves(&cut::plan_panel(&p, &Table::default(), Some(&Foam::named("x")), &o).traj);
    assert_eq!(m.iter().filter(|x| x.0 == "Cut of trailing edge prolongation (input)").count(), 4);
}

/// 0x43b9d0 with dialog 196 (0x464176): the upper leg of the X cut rises h1 with angle alpha,
/// the lower leg falls h2 with angle beta; dx = h * tan(angle), both end at length l.
#[test]
fn x_leading_edge_uses_alpha_up_and_beta_down() {
    let mut p = Panel::default();
    p.root.le_margin = 20.0;
    p.le_cut = crate::model::LeCut::X;
    p.root.xle = crate::model::XLe { alpha: 45.0, beta: 30.0, length: 12.0, h1: 4.0, h2: 6.0 };
    p.sync();
    let o = CutOptions { kerf_profile: false, kerf_lower_ref: false, ..CutOptions::default() };
    let r = cut::plan_panel(&p, &Table::default(), Some(&Foam::named("x")), &o);
    assert!(r.errors.is_empty(), "{:?}", r.errors);
    let m = moves(&r.traj);
    let i = m.iter().position(|x| x.0 == "Leading edge cut").unwrap();
    let le = m[i + 4].2; // the fifth move is back on the leading edge
    let d: Vec<[f64; 2]> = (0..4).map(|k| [m[i + k].2[0] - le[0], m[i + k].2[1] - le[1]]).collect();
    // top surface first: the lower leg is cut first
    assert!(close(d[0][0], 6.0 * 30f64.to_radians().tan(), 1e-9) && close(d[0][1], -6.0, 1e-9), "{d:?}");
    assert!(close(d[1][0], 12.0, 1e-9) && close(d[2][0], 12.0, 1e-9));
    assert!(close(d[3][0], 4.0, 1e-9) && close(d[3][1], 4.0, 1e-9), "{d:?}");
}

/// 0x439640: a round spar is a circle of radius l/2 - half kerf in 15 degree steps, left with
/// a free move; 0x43ac30: it is cut from the surface cut first when that is its surface.
#[test]
fn round_spar_is_a_24_step_circle() {
    let mut p = Panel::default();
    p.spars[0].active = true;
    p.spars[0].kind = crate::model::SparKind::UpperRound;
    p.spars[0].root_width = 6.0;
    p.spars[0].prop_width = true;
    // the tip kerf uses the stored tip width (+0x18), which the spar dialog keeps at
    // root width x chord ratio in this mode (0x459b60)
    p.spars[0].tip_width = 6.0;
    p.sync();
    let r = cut::plan_panel(&p, &Table::default(), Some(&Foam::named("x")), &CutOptions::default());
    let m = moves(&r.traj);
    let c: Vec<&(String, f64, [f64; 4])> = m.iter().filter(|x| x.0 == "Circle saignee").collect();
    assert_eq!(c.len(), 24);
    let (xs, ys): (Vec<f64>, Vec<f64>) = c.iter().map(|x| (x.2[0], x.2[1])).unzip();
    let dx = xs.iter().cloned().fold(f64::MIN, f64::max) - xs.iter().cloned().fold(f64::MAX, f64::min);
    let dy = ys.iter().cloned().fold(f64::MIN, f64::max) - ys.iter().cloned().fold(f64::MAX, f64::min);
    assert!(close(dx, 6.0 - 0.8, 1e-9) && close(dy, 6.0 - 0.8, 1e-9), "{dx} {dy}");
    assert_eq!(m.iter().filter(|x| x.0 == "Sortie saignee").count(), 1);
}

/// 0x432250 / 0x432100: with step details every record has its label and a step line waits
/// 1..127 timer periods; longer waits are split in lines of 127 without a step.
#[test]
fn step_detail_lines_wait_at_most_127_periods() {
    let t = Table::default();
    let tr = cut::steps_traj(&t, &Foam::named("x"), 0.05, None, &[cut::Step::Cut([1.0, 0.0], [1.0, 0.0], "slow".into())]);
    let text = cut::write_cut(&tr, &t, true);
    assert!(text.contains("// slow\nT:"));
    let mut lines = 0;
    for l in text.lines().filter(|l| l.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false)) {
        let n: i64 = l.split_whitespace().next().unwrap().parse().unwrap();
        assert!((1..=127).contains(&n), "{l}");
        lines += 1;
    }
    assert!(lines > 0);
    assert!(text.contains("\n127\n"));
    // 0x41f210 reads every line that is not // Hw: F: N: P: as a move: step lines are a read error
    assert!(cut::parse_cut(&text).unwrap_err().starts_with("Read error\nScript file , line "));
}

/// 0x43dec0: a left wing is placed from the right axis and its root is on the right side.
#[test]
fn left_wing_is_mirrored_along_the_wire() {
    let mut p = Panel::default();
    p.diff_root_tip = true;
    p.tip.chord = 100.0;
    let plan = |right: bool| {
        let o = CutOptions { right_wing: right, centered: false, root_axis_offset: 100.0, ..CutOptions::default() };
        moves(&cut::plan_panel(&p, &Table::default(), Some(&Foam::named("x")), &o).traj)
    };
    let (r, l) = (plan(true), plan(false));
    assert_eq!(r.len(), l.len());
    for (a, b) in r.iter().zip(l.iter()) {
        assert!(close(a.2[0], b.2[2], 1e-6) && close(a.2[1], b.2[3], 1e-6) && close(a.2[2], b.2[0], 1e-6), "{a:?} {b:?}");
    }
}

/// 0x461e60 / 0x44f3a0 / 0x461ca0: the text export has the French labels of the original,
/// flags as O / N and every point of the two sections.
#[test]
fn text_export_has_the_layout_of_the_original() {
    let pr = Project::default();
    let t = crate::dialogs::project_text_export(&pr, &Table::default(), Some(&Foam::named("x")), &CutOptions::default());
    assert!(t.starts_with("Configuration de la table:\nEntre-axe XGXD: 1500 mm\nAxe X:\nNombre de pas par tour: 48 mm\n"), "{t}");
    assert!(t.contains("Début découpe par l'intrados: O\nCompensation du rayonnement: O\n"));
    assert!(t.contains("Emplanture/Saumon identiques: O\nCoffrage: N\n"));
    assert!(t.contains("\nEmplanture:\nNom: ") && t.contains("\nSaumon:\nNom: "));
    let n = pr.panel().root.airfoil.upper.len();
    assert!(t.contains(&format!("\nExtrados: {n} points\n")));
    assert!(t.ends_with("\nCommentaires:\n"));
}

/// Dialog 141 (0x411c90) and the document tail: wing side, cut order, intermediate part,
/// trimming and the two acceleration options go to the .cnc values and back.
#[test]
fn cut_dialog_values_keep_their_original_numbers() {
    assert_eq!(CutOptions::default().margin_outside, 20.0); // 0x4525fc
    assert_eq!(CutOptions::default().root_axis_offset, 0.0); // 0x452644
    assert_eq!(Panel::default().te_cut, crate::model::TeCut::Mean); // 0x45255e
    assert_eq!((crate::model::XLe::default().h1, crate::model::XLe::default().h2), (5.0, 5.0));
}

/// 0x455c10: the foam cut first brings the wire to the far end of the cut, stops, then cuts
/// back to the start with mode 2 moves, returns to zero and waits 3000 ms (0x518da8).
#[test]
fn foam_cut_follows_the_original() {
    let t = Table::default();
    let mut st = crate::dialogs::FoamCutState::default();
    st.height = 40.0;
    st.angle = true;
    st.alpha = 45.0;
    let tr = crate::dialogs::foam_cut_traj(&st, &t, &Foam::named("x"));
    let m = moves(&tr);
    assert!(tr.segs.iter().any(|s| *s == cut::Seg::Pause));
    let far = m.iter().find(|x| x.2[1] == 40.0).unwrap();
    assert!(close(far.2[0], 40.0, 1e-9), "{far:?}");
    let last = m.last().unwrap();
    assert!(last.0 == "Tempo" && close(last.1, 3.0, 1e-12));
    // horizontal: whole millimetres of width at the Y offset
    st.horizontal = true;
    st.width = 120.7;
    st.y = 15.0;
    let m = moves(&crate::dialogs::foam_cut_traj(&st, &t, &Foam::named("x")));
    assert!(m.iter().any(|x| x.2 == [120.0, 15.0, 120.0, 15.0]));
}

/// 0x44f720: washout turns the section about its leading edge; 0x43dec0 does not read the
/// dihedral, so the cut is the same with and without it.
#[test]
fn washout_pivots_on_the_leading_edge_and_dihedral_is_not_cut() {
    let mut p = Panel::default();
    let le0 = p.place(false).upper[0];
    p.root.washout = 3.0;
    p.sync();
    let pl = p.place(false);
    assert!(close(pl.upper[0][0], le0[0], 1e-9) && close(pl.upper[0][1], le0[1], 1e-9));
    let te = pl.upper.last().unwrap();
    assert!(close(te[1] - le0[1], -(p.root.chord * 3f64.to_radians().sin()), 1e-6), "{te:?}");
    let plan = |d: f64| {
        let mut q = Panel::default();
        q.dihedral = d;
        moves(&cut::plan_panel(&q, &Table::default(), Some(&Foam::named("x")), &CutOptions::default()).traj)
    };
    let (a, b) = (plan(0.0), plan(25.0));
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(b.iter()) {
        assert!((0..4).all(|i| close(x.2[i], y.2[i], 1e-9)), "{x:?} {y:?}");
    }
}

/// 0x43a800: a panel that is not a wing is cut as one outline with mode 2 moves, labelled
/// "Cut complex shape, point n" (10081).
#[test]
fn complex_shape_is_one_outline() {
    let mut p = Panel::default();
    p.wing_panel = false;
    let n = p.root.airfoil.upper.len() + p.root.airfoil.lower.len();
    let m = moves(&cut::plan_panel(&p, &Table::default(), Some(&Foam::named("x")), &CutOptions::default()).traj);
    assert_eq!(m.iter().filter(|x| x.0.starts_with("Cut complex shape, point ")).count(), n);
    assert!(m.iter().all(|x| !x.0.contains("surface cut")));
}


// ------------------------------------------------------------------ spars dialog, ellipse dialog

/// Ellipse panel calculation 0x4257e0 (tangent 0x426190 / 0x4263e0, length 0x4267d0, chords
/// 0x426f90, sweep 0x427690).
#[test]
fn ellipse_panels_touch_the_ellipse() {
    for sym in [100.0, 60.0, 30.0] {
        let e = Ellipse { half_span: 1000.0, root_chord: 200.0, tip_chord: 50.0, symmetry: sym };
        assert!(e.valid());
        let mut c = EllipseCalc::default();
        e.compute(&mut c);
        assert!(c.n >= 2 && c.n <= Ellipse::MAX_PANELS, "sym {sym}: n = {}", c.n);
        let a1 = sym * 2.0;
        for i in 1..=c.n {
            // the point of contact is on the front quarter ellipse (0x426190)
            let on = (c.p[i] / 1000.0).powi(2) + (c.q[i] / a1).powi(2);
            assert!(close(on, 1.0, 1e-9), "sym {sym} panel {i}: {on}");
            // the panel edge goes through the outer end of the panel
            assert!(close(e.front_at(&c, i, c.z[i]), c.y[i], 1e-9));
            // tip chord of a panel = root chord of the panel outside it (0x426f90)
            assert_eq!(c.b[i], c.a[i - 1]);
            assert!(c.s[i] >= 0.0);
        }
        assert_eq!(c.a[0], 50.0);
        let (len, sweep) = c.totals();
        // the panels reach the wing centre and the root chord of T1 is the chord of the ellipse there
        assert!(close(len, 1000.0, 1e-6), "sym {sym}: length {len}");
        assert!(close(c.column(1)[0], 200.0, 0.5), "sym {sym}: root {}", c.column(1)[0]);
        assert!(close(sweep, a1 - sym * 0.5, 0.5), "sym {sym}: sweep {sweep}");
        assert_eq!(c.column(c.n + 1), [0.0; 4]);
        // surfaces 0x4281d0 / 0x428290: the panels are outside the ellipse
        assert!(close(e.ellipse_area_dm2(), 3.1415926535 * 1000.0 * 200.0 / 4.0 / 10000.0, 1e-9));
        assert!(c.panels_area_dm2() > e.ellipse_area_dm2());
    }
    // values of the formulas for 1000 / 200 / 50 / 100 %
    let e = Ellipse { half_span: 1000.0, root_chord: 200.0, tip_chord: 50.0, symmetry: 100.0 };
    let mut c = EllipseCalc::default();
    e.compute(&mut c);
    assert_eq!(c.n, 4);
    assert!(close(c.l[1], 4000.0 / 17.0, 1e-9) && close(c.a[1], 2350.0 / 17.0, 1e-9) && close(c.s[1], 1500.0 / 17.0, 1e-9));
    // 2.546 x half-span / root chord (0x425896)
    assert!(close(e.length_ratio(), 12.73, 1e-9));
    // range test at the head of 0x4257e0
    assert!(!Ellipse { half_span: 0.5, ..e }.valid());
    assert!(!Ellipse { root_chord: 5001.0, ..e }.valid());
    assert!(!Ellipse { symmetry: 101.0, ..e }.valid());
}

/// Spar record 0x454220: the tip width, tip thickness and tip position are written as they
/// are stored, whatever the width / thickness mode and the "own tip position" byte say.
#[test]
fn spar_record_is_kept_as_stored() {
    use crate::cnc::{self, DocCut, PanelCut};
    let mut p = Project::default();
    {
        let s = &mut p.panels[0].spars;
        s[0].active = true;
        s[0].set_width_mode(0);
        s[0].root_width = 6.0;
        s[0].tip_width = 4.5; // not the root width although the mode is "tip as root"
        s[0].set_thickness_mode(1);
        s[0].tip_thickness = 1.25;
        s[0].position = 30.0;
        s[0].tip_position = 42.0; // own position flag off
        s[1].active = true;
        s[1].set_width_mode(2);
        s[1].set_thickness_mode(2);
        s[1].own_tip_position = true;
        s[1].tip_position = 77.0;
        s[1].in_percent = false;
    }
    let bytes = cnc::write_contents(&p, &[PanelCut::default()], &DocCut::default());
    let doc = cnc::read_contents(&bytes).unwrap();
    let (a, b) = (&doc.project.panels[0].spars, &p.panels[0].spars);
    for i in 0..10 {
        assert_eq!((a[i].width_mode(), a[i].thickness_mode()), (b[i].width_mode(), b[i].thickness_mode()), "spar {i}");
        assert_eq!((a[i].tip_width, a[i].tip_thickness, a[i].tip_position), (b[i].tip_width, b[i].tip_thickness, b[i].tip_position), "spar {i}");
        assert_eq!((a[i].own_tip_position, a[i].in_percent, a[i].active), (b[i].own_tip_position, b[i].in_percent, b[i].active));
    }
    assert_eq!((a[0].width_mode(), a[0].thickness_mode(), a[1].width_mode()), (0, 1, 2));
    // the width used by the cut still follows the mode (0x439cb0)
    assert_eq!(a[0].width_at_tip(0.5), 6.0);
    assert_eq!(cnc::write_contents(&doc.project, &doc.panel_cut, &doc.doc_cut), bytes);
}

/// Spar dialog 210: three state boxes 1125 / 1128 (0x459b60, 0x459d30) and the box
/// "Distance LE-middle spar in %" (0x459c70).
#[test]
fn spar_dialog_rules() {
    use crate::model::{Spar, SparKind};
    let mut s = Spar { active: true, root_width: 6.0, tip_width: 1.0, root_thickness: 4.0, tip_thickness: 1.0, ..Default::default() };
    // mode 2: both tip values are free
    s.set_width_mode(2);
    s.set_thickness_mode(2);
    s.sync_tip(200.0, 100.0);
    assert_eq!((s.tip_width, s.tip_thickness), (1.0, 1.0));
    // mode 1: root value x tip chord / root chord; mode 0: root value
    s.set_width_mode(1);
    s.set_thickness_mode(0);
    s.sync_tip(200.0, 100.0);
    assert_eq!((s.tip_width, s.tip_thickness), (3.0, 4.0));
    // soles: the thickness is not touched (0x459d30 leaves at the type test)
    s.kind = SparKind::UpperSole;
    s.tip_thickness = 9.0;
    s.sync_tip(200.0, 100.0);
    assert_eq!(s.tip_thickness, 9.0);
    // an inactive spar is not touched
    s.active = false;
    s.tip_width = 8.0;
    s.sync_tip(200.0, 100.0);
    assert_eq!(s.tip_width, 8.0);
    // percent -> mm with the root chord, the tip position with the tip chord, and back
    s.in_percent = true;
    s.position = 25.0;
    s.tip_position = 40.0;
    s.set_in_percent(false, 200.0, 100.0);
    assert_eq!((s.position, s.tip_position, s.in_percent), (50.0, 40.0, false));
    s.set_in_percent(true, 200.0, 100.0);
    assert_eq!((s.position, s.tip_position, s.in_percent), (25.0, 40.0, true));
}

/// 0x43ac30 / 0x43b5d0: a spar with its own tip position is not cut in the surface walk and the
/// spars behind it in the list are not reached. 0x43b0b0 (block trimming value 5, 0x43f510)
/// cuts the upper ones from above the block.
#[test]
fn spar_with_own_tip_position() {
    use crate::model::SparKind;
    let mut p = Panel::default();
    for (i, pos) in [(0, 30.0), (1, 60.0)] {
        p.spars[i].active = true;
        p.spars[i].kind = SparKind::UpperSpar;
        p.spars[i].position = pos;
        p.spars[i].tip_position = pos;
    }
    p.sync();
    let (t, f) = (Table::default(), Foam::named("x"));
    let count = |p: &Panel, o: &CutOptions| moves(&cut::plan_panel(p, &t, Some(&f), o).traj).iter().filter(|x| x.0 == "Longeron ").count();
    let o = CutOptions::default();
    assert_eq!(count(&p, &o), 16);
    for top_first in [false, true] {
        let o = CutOptions { top_first, ..CutOptions::default() };
        // first spar met with its own position: nothing is cut on this surface
        let mut q = p.clone();
        q.spars[if top_first { 1 } else { 0 }].own_tip_position = true;
        assert_eq!(count(&q, &o), 0, "top first {top_first}");
        // the other one: the spar before it is still cut
        let mut q = p.clone();
        q.spars[if top_first { 0 } else { 1 }].own_tip_position = true;
        assert_eq!(count(&q, &o), 8, "top first {top_first}");
    }
    // spar pass
    let mut q = p.clone();
    q.spars[1].own_tip_position = true;
    q.spars[1].in_percent = false;
    q.spars[1].tip_position = 50.0;
    let o = CutOptions { trimming: cut::Trimming::SparsOnly, ..CutOptions::default() };
    let r = cut::plan_panel(&q, &t, Some(&f), &o);
    let m = moves(&r.traj);
    let names: Vec<&str> = m.iter().map(|x| x.0.as_str()).collect();
    let i = names.iter().position(|n| *n == "Lg H").unwrap();
    assert_eq!(&names[i..i + 2], ["Lg H", "Lg H"]);
    assert!(names[i + 2..i + 10].iter().all(|n| *n == "Longeron "));
    assert_eq!(&names[i + 10..i + 12], ["Lg V", "Exit"]);
    assert_eq!(names.iter().filter(|n| **n == "Longeron ").count(), 8);
    // above the block: foam thickness + 5 (0x514de0) over the wedge
    assert!(close(m[i].2[1], q.foam_thickness + 5.0 + o.wedge_y0, 1e-9), "{:?}", m[i]);
    assert!(!names.iter().any(|n| n.starts_with("Upper surface")));
}

/// OK of the ellipse dialog (0x467040): copies of the current panel behind it, root first, whole
/// millimetres of length (0x46743e); the current panel is deleted (0x4666d0); margins 0x466b60.
#[test]
fn ellipse_ok_replaces_the_current_panel() {
    let mut pr = Project::default();
    pr.panels[0].root.le_margin = 10.0;
    pr.panels[0].root.te_margin = -3.0;
    pr.panels.push(Panel::default());
    pr.panels[1].span = 111.0;
    pr.current = 0;
    let e = Ellipse { half_span: 1000.0, root_chord: 200.0, tip_chord: 50.0, symmetry: 100.0 };
    let mut c = EllipseCalc::default();
    e.compute(&mut c);
    pr.apply_ellipse(&c);
    assert_eq!(pr.panels.len(), c.n + 1);
    assert_eq!(pr.current, 0);
    assert_eq!(pr.panels[c.n].span, 111.0);
    for t in 1..=c.n {
        let (p, col) = (&pr.panels[t - 1], c.column(t));
        assert!(p.wing_panel);
        assert_eq!((p.root.chord, p.tip_section().chord, p.span, p.sweep), (col[0], col[1], col[2].trunc(), col[3]));
        assert_eq!(p.diff_root_tip, !(col[3] == 0.0 && col[0] == col[1]));
        // the tip margin is taken from the root margin before the root takes the margin of the
        // panel before it
        let m = if t == 1 { 10.0 } else { pr.panels[t - 2].tip.le_margin };
        assert!(close(p.root.le_margin, m, 1e-12) && close(p.tip.le_margin, 10.0 * col[1] / col[0], 1e-9));
        assert_eq!((p.root.te_margin, p.tip.te_margin), (-3.0, -3.0));
    }
    // dialog start values (0x467040): symmetry from the sweep
    let mut p = Panel::default();
    p.diff_root_tip = true;
    p.root.chord = 200.0;
    p.tip.chord = 100.0;
    p.sweep = 25.0;
    assert_eq!(Ellipse::from_panel(&p).symmetry, 25.0);
    p.sweep = 0.0;
    assert_eq!(Ellipse::from_panel(&p).symmetry, 0.0);
    p.sweep = 100.0;
    assert_eq!(Ellipse::from_panel(&p).symmetry, 100.0);
    p.diff_root_tip = false;
    p.sweep = 0.0;
    assert_eq!((Ellipse::from_panel(&p).symmetry, Ellipse::from_panel(&p).half_span), (100.0, p.span));
}

// ------------------------------------------------------------------ import / export, real files

/// Files of the user's old PC (`original/Rezanje`) with the given extension; none when the
/// folder is missing.
fn real_files(ext: &str) -> Vec<std::path::PathBuf> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../original/Rezanje");
    let mut v: Vec<std::path::PathBuf> = std::fs::read_dir(dir).map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).collect()).unwrap_or_default();
    v.retain(|p| p.extension().map(|e| e.to_string_lossy().to_lowercase() == ext).unwrap_or(false));
    v.sort();
    v
}

/// HPGL reader 0x4571a0, scaling 0x40dc40 and import 0x420300 against the projects that the
/// original stored: same number of points, same chord, and the stored points are the imported
/// ones, turned to another start point and / or reversed by the user in the alignment mode.
#[test]
fn hpgl_import_gives_the_shapes_of_the_real_projects() {
    let plts = real_files("plt");
    let stem = |p: &std::path::PathBuf| p.file_stem().unwrap().to_string_lossy().to_lowercase();
    for p in &plts {
        let s = profile::import_shape(&std::fs::read(p).unwrap(), true).unwrap_or_else(|e| panic!("{p:?}: {e}"));
        assert!(s.points.len() > 2 && s.chord > 0.0, "{p:?}");
        assert!(s.points.iter().all(|q| (0.0..=1.0).contains(&q[0])), "{p:?}");
    }
    let near = |a: &[f64; 2], b: &[f64; 2]| close(a[0], b[0], 1e-9) && close(a[1], b[1], 1e-9);
    let (mut matched, mut exact) = (0, 0);
    for c in real_files("cnc") {
        // Cutting2.cnc (version 1014, profile "Z") is not the drawing of z.plt
        if stem(&c) == "cutting2" {
            continue;
        }
        let d = crate::cnc::read(&std::fs::read(&c).unwrap()).unwrap();
        let r = &d.project.panels[0].root;
        let cv = &r.airfoil.curve;
        let cand: Vec<_> = plts.iter().filter(|p| stem(p) == stem(&c) || stem(p) == r.airfoil.name.to_lowercase()).collect();
        if cand.is_empty() {
            continue;
        }
        let mut ok = false;
        for p in cand {
            let mut panel = Panel::default();
            let name = p.file_stem().unwrap().to_string_lossy().to_string();
            crate::app::import_shape_panel(&mut panel, &std::fs::read(p).unwrap(), true, &name, "x.plt").unwrap();
            let pts = &panel.root.airfoil.curve;
            let n = pts.len();
            if n != cv.len() || panel.root.chord != r.chord {
                continue;
            }
            assert!(!panel.wing_panel && !panel.diff_root_tip && panel.tip == panel.root);
            exact += (pts == cv) as usize;
            let turned = (0..n).any(|k| {
                near(&pts[k], &cv[0]) && ((0..n).all(|i| near(&pts[(k + i) % n], &cv[i])) || (0..n).all(|i| near(&pts[(k + n - i) % n], &cv[i])))
            });
            ok |= turned;
        }
        assert!(ok, "{c:?}: no .plt gives the stored shape");
        matched += 1;
    }
    if !plts.is_empty() {
        assert!(matched >= 30 && exact >= 1, "{matched} {exact}");
    }
}

/// Every real project opens as a complex shape and plans a cut on the outline path (0x43a800).
#[test]
fn real_projects_plan_a_cut() {
    let mut report = Vec::new();
    for c in real_files("cnc") {
        let name = c.file_name().unwrap().to_string_lossy().to_string();
        let d = crate::cnc::read(&std::fs::read(&c).unwrap()).unwrap();
        let p = &d.project.panels[0];
        assert!(!p.wing_panel && p.root.airfoil.is_complex(), "{name}");
        // the section list is the stored profile, reversed, lowest y = 0 (0x44ea40)
        let out = p.root.airfoil.outline();
        assert!(out.len() > 2 && out.len() <= p.root.airfoil.curve.len(), "{name}");
        assert!(close(out.iter().map(|q| q[1]).fold(f64::MAX, f64::min), 0.0, 1e-12), "{name}");
        let placed = p.place(false);
        assert_eq!(placed.upper.len(), out.len(), "{name}");
        let res = cut::plan_panel(p, &Table::default(), Some(&Foam::named(&d.project.foam)), &CutOptions::default());
        let n = res.traj.segs.len();
        assert!(n >= out.len(), "{name}: {n} moves for {} points", out.len());
        if !res.errors.is_empty() {
            report.push(format!("{name}: {:?}", res.errors));
        }
    }
    // errors of the plan (table limits and the like) are listed, they do not fail the test
    if !report.is_empty() {
        eprintln!("cut plan messages for real projects:\n{}", report.join("\n"));
    }
}

/// 0x4454d0 / 0x444860 / 0x448140: bulge arcs. An arc element has 4 * trunc(radius * 2 atan(b))
/// points; shorter arcs add no point.
#[test]
fn dxf_bulge_arcs_follow_the_original() {
    // half circle of radius 10 from (0,0) to (20,0), bulge 1: centre (10,0), passes (10,-10)
    let pts = profile::bulge_points([0.0, 0.0], [20.0, 0.0], 1.0);
    // radius * angle / 2 = 10 * pi / 2 = 15.7 -> 15 -> 60 points, the first is the start
    assert_eq!(pts.len(), 59);
    assert!(pts.iter().all(|p| close(((p[0] - 10.0).powi(2) + p[1].powi(2)).sqrt(), 10.0, 1e-6)), "{pts:?}");
    assert!(close(pts[29][0], 10.0, 0.6) && pts[29][1] < -9.9);
    assert!(close(pts[58][0], 20.0, 1e-6) && close(pts[58][1], 0.0, 1e-6));
    // the other direction of travel puts the arc on the other side
    let up = profile::bulge_points([20.0, 0.0], [0.0, 0.0], 1.0);
    assert!(up.len() == 59 && up[29][1] > 9.9);
    // arc length below 2 mm (radius * half angle below 1): no points
    assert!(profile::bulge_points([0.0, 0.0], [1.0, 0.0], 1.0).is_empty());
    assert!(profile::bulge_points([0.0, 0.0], [20.0, 0.0], 0.0).is_empty());
    // POLYLINE with a bulge on the first vertex, closed by flag 70
    let v = |x: f64, y: f64, b: &str| format!("0\nVERTEX\n8\n0\n10\n{x}\n20\n{y}\n{b}");
    let dxf = format!(
        "0\nSECTION\n2\nENTITIES\n0\nPOLYLINE\n8\n0\n66\n1\n70\n1\n{}{}{}0\nSEQEND\n8\n0\n0\nENDSEC\n0\nEOF\n",
        v(0.0, 0.0, "42\n1.0\n"), v(20.0, 0.0, ""), v(20.0, 30.0, "")
    );
    let pts = profile::load_dxf(&dxf).unwrap();
    // start, 59 arc points, the vertex (20,0) again unless equal to the arc end, (20,30), (0,0)
    assert!(pts.len() == 62 || pts.len() == 63, "{}", pts.len());
    assert_eq!(pts[0], [0.0, 0.0]);
    assert_eq!(pts[pts.len() - 2], [20.0, 30.0]);
    assert_eq!(pts[pts.len() - 1], [0.0, 0.0]);
    // LINE entities: start and end of each, a start equal to the last point is not repeated;
    // only the starts are counted, so two lines are refused and three are read
    let line = |a: [f64; 2], b: [f64; 2]| format!("LINE\n8\n0\n10\n{}\n20\n{}\n11\n{}\n21\n{}\n0\n", a[0], a[1], b[0], b[1]);
    let file = |body: String| format!("0\nSECTION\n2\nENTITIES\n0\n{body}ENDSEC\n0\nEOF\n");
    assert!(profile::load_dxf(&file(line([0.0, 0.0], [5.0, 0.0]) + &line([5.0, 0.0], [5.0, 5.0]))).is_err());
    let three = file(line([0.0, 0.0], [5.0, 0.0]) + &line([5.0, 0.0], [5.0, 5.0]) + &line([6.0, 6.0], [0.0, 6.0]));
    assert_eq!(profile::load_dxf(&three).unwrap(), vec![[0.0, 0.0], [5.0, 0.0], [5.0, 5.0], [6.0, 6.0], [0.0, 6.0]]);
}

/// "Dxf 3D file" reader 0x443c30 and what the import 0x420300 does with it.
#[test]
fn dxf_3dface_import_builds_root_and_tip() {
    // a ruled surface between a 100 x 40 rectangle at z = 0 and a 50 x 20 one at z = 300,
    // moved by (30, 10); face i: corner 1 = root point i, 2 = root point i-1, 3 = tip i-1, 4 = tip i
    let root = [[0.0, 0.0], [100.0, 0.0], [100.0, 40.0], [0.0, 40.0]];
    let tip = [[30.0, 10.0], [80.0, 10.0], [80.0, 30.0], [30.0, 30.0]];
    let mut s = String::from("0\nSECTION\n2\nENTITIES\n0\n");
    for i in 0..4 {
        let j = (i + 3) % 4;
        s += "3DFACE\n8\n0\n";
        for (k, (p, z)) in [(root[i], 0.0), (root[j], 0.0), (tip[j], 300.0), (tip[i], 300.0)].iter().enumerate() {
            s += &format!("1{k}\n{}\n2{k}\n{}\n3{k}\n{}\n", p[0], p[1], z);
        }
        s += "0\n";
    }
    s += "ENDSEC\n0\nEOF\n";
    assert!(profile::dxf_has_3dface(&s));
    let d = profile::load_dxf_3d(&s);
    // corners 2 and 3 of the first face are the last points: the outlines are closed
    assert_eq!(d.count, 5);
    assert_eq!(d.span, 300.0);
    assert_eq!(d.root, vec![root[0], root[1], root[2], root[3], root[0]]);
    assert_eq!(d.tip, vec![tip[0], tip[1], tip[2], tip[3], tip[0]]);
    let mut p = Panel::default();
    crate::app::import_shape_panel(&mut p, s.as_bytes(), false, "box", "box.dxf").unwrap();
    assert!(!p.wing_panel && p.diff_root_tip);
    assert_eq!((p.span, p.root.chord, p.tip.chord, p.sweep), (300.0, 100.0, 50.0, 30.0));
    assert_eq!((p.root.basic_height, p.tip.basic_height), (5.0, 15.0));
    assert_eq!(p.root.airfoil.curve, vec![[0.0, 0.0], [1.0, 0.0], [1.0, 0.4], [0.0, 0.4], [0.0, 0.0]]);
    assert_eq!(p.tip.airfoil.curve[2], [1.0, 0.4]);
    // another z at corner 4 starts again: two faces are not enough for the import
    let two = s.replacen("33\n300\n", "33\n200\n", 3);
    assert!(profile::load_dxf_3d(&two).count <= 2);
}

/// 2D import (0x420300 with 0x44d810, 0x40dc40, 0x44ea40, 0x44fbc0) and the export writer 0x4445f0.
#[test]
fn shape_import_and_dxf_export_follow_the_original() {
    let plt = b"IN;SP1;PU4000,400;PD4000,2400;PD0,2400;PD0,400;PD0,400;PD4000,400;SP0;";
    let mut p = Panel::default();
    crate::app::import_shape_panel(&mut p, plt, true, "box", "box.plt").unwrap();
    assert!(!p.wing_panel && !p.diff_root_tip && !p.smooth);
    assert_eq!((p.le_cut, p.te_cut), (crate::model::LeCut::None, crate::model::TeCut::Horizontal));
    // chord = drawing width; x from the lowest x, y from the y of the first point with that x
    assert_eq!(p.root.chord, 100.0);
    assert_eq!(p.root.airfoil.curve, vec![[1.0, 0.0], [0.0, 0.0], [0.0, -0.5], [1.0, -0.5]]);
    // section list: reversed, lowest y = 0
    assert_eq!(p.root.airfoil.upper, vec![[1.0, 0.0], [0.0, 0.0], [0.0, 0.5], [1.0, 0.5]]);
    assert!(p.root.airfoil.lower.is_empty() && p.tip == p.root);
    assert_eq!(p.root.basic_height, Panel::default().root.basic_height);
    // a file with too few points gives the message and leaves the new project without wing panel
    let mut q = Panel::default();
    assert!(crate::app::import_shape_panel(&mut q, b"PU0,0;PD1,1;", true, "x", "x.plt").is_err());
    assert!(!q.wing_panel);
    // export: upper list from its last point, then that point once more with handle ffffffff
    let a = &p.root.airfoil;
    let dxf = profile::dxf_polyline(&a.upper, &a.lower, p.root.chord, false);
    assert!(dxf.starts_with("  0\nSECTION\n  2\nENTITIES\n  0\nPOLYLINE\n  8\nexport\n 66\n 1\n  0\nVERTEX\n  5\n  0\n  8\nexport\n 10\n100.000000\n 20\n50.000000\n 30\n0.0\n  0\n"));
    assert!(dxf.ends_with("VERTEX\n  5\n  ffffffff\n  8\nexport\n 10\n100.000000\n 20\n50.000000\n 30\n0.0\n  0\nSEQEND\n 0\nENDSEC\n 0\nEOF\n"));
    assert_eq!(dxf.matches("VERTEX").count(), 5);
    // wing panel: upper reversed, then the whole lower list, handles count on in hex
    let w = profile::dxf_polyline(&[[0.0, 0.0], [1.0, 0.0]], &vec![[0.0, 0.0]; 10], 2.0, true);
    assert_eq!(w.matches("VERTEX").count(), 12);
    assert!(w.contains("  5\n  b\n") && !w.contains("ffffffff"));
    // the original reads its own export back (POLYLINE / VERTEX / SEQEND)
    assert_eq!(profile::load_dxf(&dxf).unwrap().len(), 5);
}

// ------------------------------------------------------------------ dialog cuts and .cut details

fn labelled(t: &cut::Trajectory) -> Vec<(String, f64, [f64; 4])> {
    moves(t)
}

/// Test cut, caller 0x465320 and builder 0x441dd0. Margins 5 mm (0x514de0) beside the narrow
/// side, number of passes (height - 1) / spacing, every move at the cutting speed, labels
/// 10013, 10021 "Slice cut %1", 10018; the clearance is the height of the last way back.
#[test]
fn test_cut_follows_the_original() {
    use crate::dialogs::{test_traj, TestCutState};
    let t = Table::default();
    let f = Foam::named("x");
    let p = Panel::default();
    let o = CutOptions::default();
    let st0 = TestCutState::new(&p, &o, &t, "x");
    // values put in dialog 158 before it opens (0x465362..0x4655c3, document defaults 0x4522c7)
    assert!(!st0.top_first && st0.spacing == 10.0 && st0.taper == 0.0);
    assert_eq!(st0.height, p.foam_thickness.trunc());
    assert_eq!(st0.length, (p.span - 20.0).trunc());
    assert_eq!(st0.left_width, (p.root.le_margin + p.root.chord + p.root.te_margin).trunc());
    assert_eq!(st0.right_width, st0.left_width);
    assert_eq!(st0.cuts(), (st0.height as i64 - 1) / 10);
    let mut st = TestCutState {
        heat: 60,
        speed: 2.0,
        centered: false,
        left_offset: 100.0,
        x0: 20.0,
        left_width: 100.0,
        right_width: 100.0,
        taper: 0.0,
        length: 400.0,
        height: 35.0,
        spacing: 10.0,
        clearance: 55.0,
        ..TestCutState::new(&p, &o, &t, "x")
    };
    assert_eq!(st.cuts(), 3);
    // bottom first, odd count: s, 2s, 3s, the last way back at the clearance height
    let tr = test_traj(&st, &t, &f).unwrap();
    assert_eq!(tr.segs[2], cut::Seg::Heat(60));
    let m = labelled(&tr);
    assert!(m[0].0 == "Tempo" && close(m[0].1, t.heat_time, 1e-12));
    let labels: Vec<&str> = m.iter().map(|x| x.0.as_str()).collect();
    assert_eq!(
        labels[1..],
        [
            "Move to block start",
            "Slice cut 0",
            "Slice cut 0",
            "Slice cut 1",
            "Slice cut 1",
            "Slice cut 2",
            "Slice cut 2",
            "Slice cut 3",
            "Slice cut 3",
            "Return to the initial position"
        ]
    );
    // the block is as wide on both sides: the wire stays parallel, 15 .. 125 mm
    let xy: Vec<[f64; 2]> = m[1..].iter().map(|x| [x.2[0], x.2[1]]).collect();
    let want = [[15.0, 10.0], [15.0, 10.0], [125.0, 10.0], [125.0, 20.0], [15.0, 20.0], [15.0, 30.0], [125.0, 30.0], [125.0, 55.0], [15.0, 55.0], [0.0, 0.0]];
    for (a, b) in xy.iter().zip(want.iter()) {
        assert!(close(a[0], b[0], 1e-9) && close(a[1], b[1], 1e-9), "{xy:?}");
    }
    // mode 2: 110 mm at 2 mm/s
    assert!(close(m[3].1, 55.0, 1e-9));
    // top first, odd count: one pass more, from max(clearance, (n + 1) s) down (0x441eb8)
    st.top_first = true;
    let m = labelled(&test_traj(&st, &t, &f).unwrap());
    let ys: Vec<f64> = m[1..m.len() - 1].iter().map(|x| x.2[1]).collect();
    assert_eq!(ys, [55.0, 55.0, 55.0, 30.0, 30.0, 20.0, 20.0, 10.0, 10.0]);
    // wider right side: its margin grows in proportion, the narrow left side moves back (0x4656ed, 0x465771)
    st.top_first = false;
    st.right_width = 200.0;
    st.speed = 0.5;
    let m = labelled(&test_traj(&st, &t, &f).unwrap());
    // at the block sides: left 120 - 5, right 20 - 10; the axis positions are on that line
    let (zl, zr, e) = (100.0, 500.0, t.wire_distance);
    let at = |z: f64| 115.0 + (10.0 - 115.0) * (z - zl) / (zr - zl);
    assert!(close(m[1].2[0], at(0.0), 1e-9) && close(m[1].2[2], at(e), 1e-9), "{:?}", m[1]);
    // heat outside 0..99: message 10027 (0x45e1c0)
    st.heat = 100;
    assert_eq!(test_traj(&st, &t, &f).unwrap_err(), "Invalid power coefficient 100");
}

/// Block shaping, 0x464e90 -> 0x4419d0 -> 0x441b00 / 0x441810: free moves at the clearance
/// height, a vertical cut with a 4000 ms wait at the front and at the back, no kerf. The
/// first wait is the heat time taken as milliseconds (0x441a43).
#[test]
fn block_shaping_follows_the_original() {
    use crate::dialogs::{shaping_traj, ShapingState};
    let t = Table::default();
    let f = Foam::named("x");
    let p = Panel::default();
    let o = CutOptions::default();
    let d = ShapingState::new(&p, &o, &t, "x");
    assert_eq!(d.length, p.span);
    assert_eq!(d.left_width, p.root.le_margin + p.root.chord + p.root.te_margin);
    assert_eq!(d.taper, p.sweep);
    let st = ShapingState { speed: 2.0, x0: 20.0, centered: true, left_width: 200.0, right_width: 150.0, taper: 20.0, length: 600.0, clearance: 70.0, ..d };
    let m = labelled(&shaping_traj(&st, &t, &f).unwrap());
    assert!(m[0].0 == "Tempo" && close(m[0].1, t.heat_time / 1000.0, 1e-12));
    let labels: Vec<&str> = m.iter().map(|x| x.0.as_str()).collect();
    assert_eq!(
        labels[1..],
        [
            "Move to block start",
            "Move to block start",
            "Down vertical cut",
            "Tempo",
            "Up vertical cut",
            "Move to leading edge margin",
            "Down vertical cut",
            "Tempo",
            "Up vertical cut",
            "Return to the initial position",
            "Return to the initial position"
        ]
    );
    assert!(close(m[4].1, 4.0, 1e-12));
    // 200 - 150 - 20 = 30: the left side starts at X0, the right one 30 mm further
    let zl = ((t.wire_distance - 600.0).trunc() as i64 / 2) as f64;
    let at = |l: f64, r: f64, z: f64| l + (r - l) * (z - zl) / 600.0;
    assert!(close(m[3].2[0], at(20.0, 50.0, 0.0), 1e-9) && close(m[3].2[1], 0.0, 1e-9), "{:?}", m[3]);
    assert!(close(m[7].2[2], at(220.0, 200.0, t.wire_distance), 1e-9), "{:?}", m[7]);
    assert!(close(m[2].2[1], 70.0, 1e-9));
    // a block longer than the table: 10007
    let long = ShapingState { length: t.wire_distance + 10.0, ..ShapingState::new(&p, &o, &t, "x") };
    assert!(shaping_traj(&long, &t, &f).unwrap_err().starts_with("Block size greater than"));
}

/// Spar cut 0x430820 (dialog 264, caller 0x4659f0): labels 0x516cd0..0x516d4c, travel 5 mm
/// above the block, rectangular slot without kerf, round slot of 25 points.
#[test]
fn spar_cut_follows_the_original() {
    use crate::dialogs::{spar_traj, SparCutState};
    let t = Table::default();
    let f = Foam::named("x");
    let p = Panel::default();
    let o = CutOptions::default();
    let d = SparCutState::new(&p, &o, &t, "x");
    assert_eq!((d.height, d.length, d.x0, d.left_offset), (p.foam_thickness, p.span, o.offset_x0, o.root_axis_offset));
    assert_eq!((d.pos_left, d.width_left, d.depth_left), (0.0, 0.0, 0.0)); // 0x55de78, 0x55de88, 0x55de98
    let mut st = SparCutState {
        speed: 2.0,
        x0: 20.0,
        left_offset: 100.0,
        length: 600.0,
        height: 30.0,
        pos_left: 60.0,
        pos_right: 50.0,
        width_left: 6.0,
        width_right: 4.0,
        depth_left: 3.0,
        depth_right: 2.0,
        ..d
    };
    let side = |m: &(String, f64, [f64; 4])| -> ([f64; 2], [f64; 2]) {
        // back from the axes to the block sides at z = 100 and 700
        let e = Table::default().wire_distance;
        let a = |i: usize, z: f64| m.2[i] + (m.2[i + 2] - m.2[i]) * z / e;
        ([a(0, 100.0), a(1, 100.0)], [a(0, 700.0), a(1, 700.0)])
    };
    let m = labelled(&spar_traj(&st, &t, &f).unwrap());
    assert!(close(m[0].1, t.heat_time / 1000.0, 1e-12)); // 0x430882
    let labels: Vec<&str> = m.iter().map(|x| x.0.as_str()).collect();
    assert_eq!(labels[1..], ["Montée Vmax", "Position X Vmax", "Spar go down", "Spar down", "Spar go up", "Back 0x Vmax", "Back 0 Vmax"]);
    let want = [([0.0, 35.0], [0.0, 35.0]), ([80.0, 35.0], [70.0, 35.0]), ([80.0, 27.0], [70.0, 28.0]), ([86.0, 27.0], [74.0, 28.0]), ([86.0, 35.0], [74.0, 35.0]), ([0.0, 35.0], [0.0, 35.0]), ([0.0, 0.0], [0.0, 0.0])];
    for (x, w) in m[1..].iter().zip(want.iter()) {
        let (l, r) = side(x);
        assert!(close(l[0], w.0[0], 1e-9) && close(l[1], w.0[1], 1e-9) && close(r[0], w.1[0], 1e-9) && close(r[1], w.1[1], 1e-9), "{} {l:?} {r:?}", x.0);
    }
    st.round = true;
    let m = labelled(&spar_traj(&st, &t, &f).unwrap());
    let c: Vec<_> = m.iter().filter(|x| x.0 == "Round spar 0").collect();
    assert_eq!(c.len(), 25);
    let hk = cut::half_kerf(&f, 2.0, 1.0);
    // from the top of the circle: centre (80, 30 - 3 - 3), radius 3 - half kerf
    let (l, _) = side(c[0]);
    assert!(close(l[0], 80.0, 1e-9) && close(l[1], 24.0 + 3.0 - hk, 1e-9), "{l:?}");
    let (l, _) = side(c[6]);
    assert!(close(l[0], 80.0 + 3.0 - hk, 1e-6) && close(l[1], 24.0, 1e-6), "{l:?}");
    assert_eq!(m[m.len() - 3].0, "Spar go up");
}

/// Wire cleaning 0x41a210 (dialog 263, constructor 0x41a0f0): 10 mm, 30 s, 50 %; free move
/// up, wait, free move back; the records have an empty label.
#[test]
fn wire_cleaning_follows_the_original() {
    use crate::dialogs::{cleaning_traj, CleaningState};
    let t = Table::default();
    let st = CleaningState::default();
    assert_eq!((st.height, st.time, st.heat), (10.0, 30, 50));
    let tr = cleaning_traj(&st, &t).unwrap();
    assert!(tr.segs.contains(&cut::Seg::Heat(50)));
    let m = labelled(&tr);
    assert_eq!(m.len(), 4);
    assert!(m[0].0 == "Tempo" && close(m[0].1, t.heat_time, 1e-12));
    assert!(m[1].0.is_empty() && m[1].2 == [0.0, 10.0, 0.0, 10.0]);
    assert!(m[2].0 == "Tempo" && close(m[2].1, 30.0, 1e-12));
    assert!(m[3].0.is_empty() && m[3].2 == [0.0; 4]);
    assert!(cleaning_traj(&CleaningState { heat: 100, ..CleaningState::default() }, &t).is_err());
}

/// Foam cut 0x455c10: every record has the empty label 0x518b79; 10096 "Raise Wire" and
/// 10067 "Cut" are the captions of button 1090.
#[test]
fn foam_cut_records_have_no_label() {
    let mut st = crate::dialogs::FoamCutState::default();
    st.height = 40.0;
    st.x = 10.0;
    let tr = crate::dialogs::foam_cut_traj(&st, &Table::default(), &Foam::named("x"));
    for m in moves(&tr) {
        assert!(m.0.is_empty() || m.0 == "Tempo", "{}", m.0);
    }
}

/// "Cut to file" 0x401000 / 0x401506 / 0x432250: header F: N: Hw:, then the head record
/// "// Chauffe" + Hw:, every record under its label, no heat record at the end; a move
/// without a whole step is dropped (0x434600); the packer of 0x436290 returns at once, so
/// there is never a "Rep:" line.
#[test]
fn cut_file_layout_of_the_original() {
    use cut::Step;
    let t = Table::default();
    let a = [10.0, 5.0];
    let steps = [Step::Cut(a, a, "one".into()), Step::Cut(a, a, "same".into()), Step::Cut([10.0, 6.0], [10.0, 6.0], "two".into())];
    let tr = cut::block_traj(&t, Some("x"), 40, 2.0, 0.0, t.wire_distance, 1000.0, false, &steps).unwrap();
    let text = cut::write_cut(&tr, &t, false);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[..7], ["F:x", &format!("N:{}", t.name)[..], "Hw:40", "// Chauffe", "Hw:40", "// Tempo", "T:1.000000 XG:0.000000 YG:0.000000 XD:0.000000 YD:0.000000"]);
    assert!(text.contains("// one\nT:"));
    assert!(!text.contains("// same"));
    assert!(text.trim_end().ends_with("YD:6.000000"));
    assert!(!text.contains("Hw:0"));
    let det = cut::write_cut(&tr, &t, true);
    assert!(!det.contains("Rep:"));
    // step periods in ms (0x435840): 1 mm in Y takes 0.5 s
    let n = (1.0 / t.y.step()).round();
    assert!(det.contains(&format!("// VXG:0.000000 VYG:{:.6} VXD:0.000000 VYD:{:.6}\n", 500.0 / n, 500.0 / n)), "{det}");
    // both Y motors step on the same timer period: one line, YG before YD
    assert!(det.lines().any(|l| l.ends_with(" +YG +YD")));
    // the waits of a record add up to its time in timer periods, less than one period short per step chain
    let after: Vec<&str> = det.split("// two\n").nth(1).unwrap().lines().skip(2).collect();
    let ticks: i64 = after.iter().map(|l| l.split_whitespace().next().unwrap().parse::<i64>().unwrap()).sum();
    let total = (500.0 / (t.timer_us / 1000.0)) as i64;
    assert!(ticks <= total && ticks > total - 2, "{ticks} {total}");
    // tempo: waits of trunc(126 * timer) ms (0x517370)
    let chunk = ((126.0 * t.timer_us / 1000.0).trunc() / (t.timer_us / 1000.0)).trunc() as i64;
    if (1..=127).contains(&chunk) {
        assert!(det.contains(&format!("// Tempo\nT:1.000000 XG:0.000000 YG:0.000000 XD:0.000000 YD:0.000000\n// VXG:0.000000 VYG:0.000000 VXD:0.000000 VYD:0.000000\n{chunk}\n")), "{det}");
    }
}

/// Script reader 0x41f210: // lines are skipped, the first T line only sets the position, a
/// T line that does not move is a "Tempo", the others are labelled 10034; anything else is
/// 10035 + 10034; an unknown table is 10082; the heat goes through 0x45e1c0 (10027).
#[test]
fn script_reader_follows_the_original() {
    let text = "F:Depron\nN:MyTable\nHw:40\n// Chauffe\nHw:40\n// Tempo\nT:3.000000 XG:0.000000 YG:0.000000 XD:0.000000 YD:0.000000\n// a\nT:2.000000 XG:1.000000 YG:0.000000 XD:1.000000 YD:0.000000\n// b\nT:1.5 XG:1.000000 YG:0.000000 XD:1.000000 YD:0.000000\n";
    let tables = vec!["MyTable".to_string()];
    let tr = cut::parse_cut_script(text, "C:\\a.cut", Some(&tables)).unwrap();
    assert_eq!(
        tr.segs,
        vec![
            cut::Seg::Foam("Depron".into()),
            cut::Seg::Table("MyTable".into()),
            cut::Seg::Heat(40),
            cut::Seg::Heat(40),
            cut::Seg::Comment("Script file C:\\a.cut, line 9".into()),
            cut::Seg::Move { t: 2.0, xg: 1.0, yg: 0.0, xd: 1.0, yd: 0.0 },
            cut::Seg::Comment("Tempo".into()),
            cut::Seg::Move { t: 1.5, xg: 1.0, yg: 0.0, xd: 1.0, yd: 0.0 },
        ]
    );
    assert_eq!(cut::parse_cut_script(text, "a.cut", Some(&[])).unwrap_err(), "Table \"MyTable\" does not exist");
    assert_eq!(cut::parse_cut_script("Hw:20\n12 +XG\n", "a.cut", None).unwrap_err(), "Read error\nScript file a.cut, line 2");
    assert_eq!(cut::parse_cut_script("Hw:20\n\nT:1 XG:0 YG:0 XD:0 YD:0\n", "a.cut", None).unwrap_err(), "Read error\nScript file a.cut, line 2");
    assert_eq!(cut::parse_cut_script("T:1 XG:0 YG:0 XD:0\n", "a.cut", None).unwrap_err(), "Read error\nScript file a.cut, line 1");
    assert_eq!(cut::parse_cut_script("Hw:100\n", "a.cut", None).unwrap_err(), "Invalid power coefficient 100");
    assert!(cut::parse_cut_script("P:\nT:1 XG:0 YG:0 XD:0 YD:0\n", "a.cut", None).unwrap().segs.contains(&cut::Seg::Pause));
}

// ------------------------------------------------------------------ Classic / Modern dialogs

/// The dialogs exist twice in `dialogs.rs`: the Classic functions and their twins in
/// `mod modern`. They must stay the same program with another look, so this check reads the
/// source and compares, window by window: the edited fields, the labels, the number boxes
/// (speed, decimals, range), the shared helpers that are called, and every statement that
/// writes to the application (project, settings, last cut, other windows).
mod dialog_twins {
    const SRC: &str = include_str!("dialogs.rs");

    /// Body of `fn name` at the given indentation, without comments.
    fn body(lines: &[&str], indent: &str, name: &str) -> String {
        let heads = [format!("{indent}fn {name}("), format!("{indent}fn {name}<"), format!("{indent}pub fn {name}("), format!("{indent}pub(super) fn {name}(")];
        let start = lines.iter().position(|l| heads.iter().any(|h| l.starts_with(h.as_str()))).unwrap_or_else(|| panic!("fn {name} not found"));
        let end = format!("{indent}}}");
        let mut out = String::new();
        for l in &lines[start..] {
            out.push_str(l.split("//").next().unwrap_or(""));
            out.push('\n');
            if *l == end {
                break;
            }
        }
        out
    }

    fn bodies(lines: &[&str], indent: &str, names: &[&str]) -> String {
        names.iter().map(|n| body(lines, indent, n)).collect()
    }

    /// Length of the bracketed text that starts at `s[0]` (an opening parenthesis).
    fn balanced(s: &str) -> usize {
        let (mut depth, mut quote, mut esc) = (0, false, false);
        for (i, c) in s.char_indices() {
            if quote {
                if esc {
                    esc = false;
                } else if c == '\\' {
                    esc = true;
                } else if c == '"' {
                    quote = false;
                }
                continue;
            }
            match c {
                '"' => quote = true,
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return i + 1;
                    }
                }
                _ => {}
            }
        }
        s.len()
    }

    /// Paths written through `&mut` (only the ones with a field: `st.speed`, `o.repeat`).
    fn fields(t: &str) -> Vec<String> {
        let mut v: Vec<String> = t
            .split("&mut ")
            .skip(1)
            .map(|r| r.chars().take_while(|c| c.is_alphanumeric() || "_.[]".contains(*c)).collect::<String>())
            .filter(|f| f.contains('.'))
            .collect();
        v.sort();
        v.dedup();
        v
    }

    /// Text literals given to `tr(` and `trd(&format!(`.
    fn labels(t: &str) -> Vec<String> {
        let mut v = Vec::new();
        for key in ["tr(\"", "trd(&format!(\""] {
            for r in t.split(key).skip(1) {
                let (mut s, mut esc) = (String::new(), false);
                for c in r.chars() {
                    if esc {
                        esc = false;
                    } else if c == '\\' {
                        esc = true;
                    } else if c == '"' {
                        break;
                    }
                    s.push(c);
                }
                v.push(s.trim().to_string());
            }
        }
        v.sort();
        v.dedup();
        v
    }

    /// Calls of the form rows: `row(ui, label, &mut field, speed, decimals)`; `mrow` reads
    /// as `row`.
    fn rows(t: &str) -> Vec<String> {
        let mut v = Vec::new();
        for key in ["row(ui, ", "row_u(ui, "] {
            for (i, _) in t.match_indices(key) {
                // not `color_row(`
                if t[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let open = i + key.find('(').unwrap();
                v.push(format!("{}{}", &key[..key.find('(').unwrap()], &t[open..open + balanced(&t[open..])]));
            }
        }
        v.sort();
        v
    }

    /// Number boxes written in place: `DragValue::new(..)` with its whole chain of settings.
    fn drags(t: &str) -> Vec<String> {
        let mut v = Vec::new();
        for (i, key) in t.match_indices("DragValue::new") {
            let mut end = i + key.len();
            end += balanced(&t[end..]);
            while t[end..].starts_with('.') {
                let name: usize = t[end + 1..].chars().take_while(|c| c.is_alphanumeric() || *c == '_').map(char::len_utf8).sum();
                if !t[end + 1 + name..].starts_with('(') {
                    break;
                }
                end += 1 + name;
                end += balanced(&t[end..]);
            }
            v.push(t[i..end].to_string());
        }
        v.sort();
        v
    }

    /// Statements that write to the application or decide what happens to the window.
    fn effects(t: &str) -> Vec<String> {
        let mut v: Vec<String> = t
            .lines()
            .map(str::trim)
            .filter(|l| l.starts_with("app.") || l.starts_with("*app.") || l.starts_with("let _ = app.") || l.starts_with("st.recompute(") || *l == "keep = false;")
            .map(String::from)
            .collect();
        v.sort();
        v
    }

    /// Every item of `a` is in `b`, as many times.
    fn missing(a: &[String], b: &[String]) -> Vec<String> {
        let mut left = b.to_vec();
        a.iter()
            .filter(|x| match left.iter().position(|y| y == *x) {
                Some(i) => {
                    left.remove(i);
                    false
                }
                None => true,
            })
            .cloned()
            .collect()
    }

    #[test]
    fn modern_dialogs_match_classic() {
        let all: Vec<&str> = SRC.lines().collect();
        let cut = all.iter().position(|l| l.starts_with("mod modern {")).expect("mod modern");
        let (classic, modern) = all.split_at(cut);

        // the same windows, in the same order (help is the classic window in both)
        let calls = |t: String| -> Vec<String> { t.lines().map(str::trim).filter(|l| l.ends_with("(app, ctx);") && !l.contains("show_all")).map(|l| l.trim_start_matches("super::").to_string()).collect() };
        let c = calls(body(classic, "", "show_all"));
        assert!(c.len() > 20);
        assert_eq!(c, calls(body(modern, "    ", "show_all")));

        // classic functions, their modern twins
        let pairs: &[(&[&str], &[&str])] = &[
            (&["row"], &["mrow"]),
            (&["row_u"], &["mrow_u"]),
            (&["ok_cancel"], &["ok_cancel"]),
            (&["foam_and_speed"], &["foam_speed_rows"]),
            (&["simple_buttons"], &["simple_buttons"]),
            (&["message"], &["message"]),
            (&["section_cols"], &["section_card"]),
            (&["panel_params"], &["panel_params"]),
            (&["spars"], &["spars"]),
            (&["xle"], &["xle"]),
            (&["comments"], &["comments"]),
            (&["split"], &["split"]),
            (&["ellipse"], &["ellipse"]),
            (&["table_mgt"], &["table_mgt"]),
            (&["table_cfg", "axis_grid"], &["table_cfg", "axes_grid"]),
            (&["foam_mgt"], &["foam_mgt"]),
            (&["timer"], &["timer"]),
            (&["zero_axis"], &["zero_axis"]),
            (&["files"], &["files"]),
            (&["panel_cut"], &["panel_cut", "cut_form_a", "cut_form_b"]),
            (&["foam_cut"], &["foam_cut"]),
            (&["shaping"], &["shaping"]),
            (&["spar_cut"], &["spar_cut"]),
            (&["cleaning"], &["cleaning"]),
            (&["test_cut"], &["test_cut"]),
            (&["preview"], &["preview"]),
            (&["align"], &["align"]),
            (&["about"], &["about"]),
        ];
        // helpers that both sides call by the same name (counted), and the renamed ones
        let same = [
            "save_text(", "finish_simple(", "find_foam(", "_traj(", "centered_offset(", "write_cut(", "write_gcode(", "pick_profile(", "foam_combo(", "foam_speed(",
            "simple_buttons(", "ok_cancel(", "PreviewState::new(", "split_current(", "apply_ellipse(", ".sync(", "sync_tip(", "set_in_percent(", "set_width_mode(",
            "set_thickness_mode(", "import_table_bd(", "import_foam_bd(", "import_table_names(", "export_table_bd(", "export_foam_bd(", "radial_align(", "resample_by_length(",
            "complex_airfoil(", "rotate_left(", ".clear()", "Table::default()", "Settings::default()", "Foam::named(",
        ];
        let renamed = [("foam_and_speed(", "foam_speed_rows("), ("section_cols(", "section_card("), ("axis_grid(", "axes_grid(")];
        let mut bad = Vec::new();
        for (cn, mn) in pairs {
            let c = bodies(classic, "", cn);
            // a modern form row is the classic row with another layout
            let m = bodies(modern, "    ", mn).replace("mrow(", "row(").replace("mrow_u(", "row_u(");
            let who = cn[0];
            for f in missing(&fields(&c), &fields(&m)) {
                bad.push(format!("{who}: field {f} is not edited in Modern"));
            }
            for l in missing(&labels(&c), &labels(&m)) {
                bad.push(format!("{who}: text {l:?} is not in Modern"));
            }
            // the two axes are one table in Modern: its number boxes are written in place
            let (crows, cdrags) = if who == "table_cfg" {
                let grid = body(classic, "", "axis_grid");
                for r in rows(&grid) {
                    let a: Vec<&str> = r.rsplitn(3, ", ").collect();
                    let (last, mid) = (a[0].trim_end_matches(')'), a[1]);
                    let field = r.split("&mut ").nth(1).unwrap().split(',').next().unwrap();
                    let want = if r.starts_with("row_u") {
                        format!("DragValue::new(&mut {field}).range({mid}..={last})")
                    } else {
                        format!("DragValue::new(&mut {field}).speed({mid}).max_decimals({last}).min_decimals({})", last.parse::<usize>().unwrap().min(1))
                    };
                    if !m.contains(&want) {
                        bad.push(format!("{who}: Modern has no {want}"));
                    }
                }
                let own = body(classic, "", "table_cfg");
                (rows(&own), drags(&c))
            } else {
                (rows(&c), drags(&c))
            };
            for r in missing(&crows, &rows(&m)) {
                bad.push(format!("{who}: {r} differs in Modern"));
            }
            for d in missing(&cdrags, &drags(&m)) {
                // the spar table of Modern passes the field and the speed to one closure
                let cell = d.strip_prefix("DragValue::new(").and_then(|r| r.strip_suffix(')')).map(|r| format!("cell(ui, {})", r.replace(").speed(", ", ")));
                if who == "spar_cut" && cell.is_some_and(|c| m.contains(&c)) {
                    continue;
                }
                bad.push(format!("{who}: {d} differs in Modern"));
            }
            let (ce, me) = (effects(&c), effects(&m));
            if ce != me {
                bad.push(format!("{who}: effects differ\n  classic only: {:?}\n  modern only: {:?}", missing(&ce, &me), missing(&me, &ce)));
            }
            for k in same {
                if c.matches(k).count() != m.matches(k).count() {
                    bad.push(format!("{who}: {k} is called {} times in Classic, {} in Modern", c.matches(k).count(), m.matches(k).count()));
                }
            }
            for (ck, mk) in renamed {
                if c.contains(ck) != m.contains(mk) {
                    bad.push(format!("{who}: {ck} / {mk}"));
                }
            }
        }
        assert!(bad.is_empty(), "Modern dialogs differ from Classic:\n{}", bad.join("\n"));
    }
}

/// Switching the interface mode inside a frame: fonts set with `set_fonts` take effect one
/// frame later, so every font family that one mode draws with must exist in the other too.
mod mode_switch {
    use crate::theme::{self, UiMode};

    fn frame(ctx: &egui::Context, switch_to: Option<(UiMode, bool)>) {
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            if let Some((m, dark)) = switch_to {
                theme::set_dark_variant(dark);
                theme::apply(ctx, m);
            }
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label("Krilo č ć đ š ž");
                // the families the two modes draw with, used right after the switch
                let fonts = [
                    theme::semibold(14.0),
                    egui::FontId::new(14.0, egui::FontFamily::Name("ui-semibold".into())),
                    egui::FontId::new(14.0, egui::FontFamily::Name("serif".into())),
                    egui::FontId::new(14.0, egui::FontFamily::Name("serif-bold".into())),
                    egui::FontId::proportional(14.0),
                    egui::FontId::monospace(14.0),
                ];
                for f in fonts {
                    ui.painter().text(egui::Pos2::ZERO, egui::Align2::LEFT_TOP, "Rezanje 123", f, egui::Color32::WHITE);
                }
                if theme::is_modern() {
                    theme::section_label(ui, "Presjek");
                    let mut on = true;
                    theme::toggle(ui, &mut on);
                    let _ = ui.add(theme::primary_button("OK"));
                }
            });
        });
    }

    #[test]
    fn switching_modes_inside_a_frame_does_not_panic() {
        let ctx = egui::Context::default();
        // as at program start: the mode is set before the first frame
        theme::set_dark_variant(true);
        theme::apply(&ctx, UiMode::Classic);
        frame(&ctx, None);
        for (m, dark) in [
            (UiMode::Modern, true),
            (UiMode::Classic, true),
            (UiMode::Modern, false),
            (UiMode::Modern, true),
            (UiMode::Classic, false),
            (UiMode::Modern, true),
        ] {
            frame(&ctx, Some((m, dark)));
            frame(&ctx, None);
        }
        theme::set_mode(UiMode::Classic);
    }
}

/// Every language has every text of the Croatian file, with the same changing parts, and
/// every help page.
#[test]
fn every_language_is_complete() {
    let hr: Vec<&str> = crate::i18n_hr::HR.iter().map(|(e, _)| *e).collect();
    for l in Lang::ALL {
        if l == Lang::En {
            assert!(l.texts().is_empty() && l.help().is_none());
            continue;
        }
        let keys: Vec<&str> = l.texts().iter().map(|(e, _)| *e).collect();
        assert_eq!(keys, hr, "{}: texts differ from the Croatian file", l.code());
        for (en, text) in l.texts() {
            assert!(!text.trim().is_empty() || en.trim().is_empty(), "{}: empty: {en}", l.code());
            assert_eq!(en.matches("{}").count(), text.matches("{}").count(), "{}: parts differ: {en}", l.code());
            assert_eq!(en.matches('\n').count(), text.matches('\n').count(), "{}: lines differ: {en}", l.code());
        }
        assert_eq!(l.help().map(|h| h.len()), Some(crate::dialogs::HELP.len()), "{}: help pages", l.code());
        let (c, s, cmb, thk) = l.profile_marks();
        assert!([c, s, cmb, thk].iter().all(|m| !m.is_empty() && m.len() <= 6), "{}: profile marks", l.code());
        assert_eq!(Lang::from_code(l.code()), Some(l));
    }
}

#[test]
fn a_language_translates_fixed_and_built_texts() {
    for l in Lang::ALL {
        i18n::set_lang(l);
        if l == Lang::En {
            assert_eq!(i18n::tr("Cancel"), "Cancel");
        } else {
            assert_ne!(i18n::tr("Cancel"), "Cancel", "{}", l.code());
            assert!(i18n::trd("Upper surface cut, point 12").contains("12"), "{}", l.code());
            assert_ne!(i18n::trd("Upper surface cut, point 12"), "Upper surface cut, point 12", "{}", l.code());
        }
    }
    i18n::set_lang(Lang::Hr);
}

mod pane_mouse {
    use egui::{pos2, vec2, Event, MouseWheelUnit, PointerButton, RawInput, Rect};

    /// One frame with the given events; returns what the pane read from the mouse.
    fn frame(ctx: &egui::Context, events: Vec<Event>) -> (f32, egui::Vec2, bool) {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))), events, ..Default::default() };
        let mut got = (1.0, egui::Vec2::ZERO, false);
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let nav = crate::app::pane_navigation(ui);
                got = (nav.zoom, nav.pan, nav.fit);
                if nav.at.is_some() {
                    assert_eq!(ui.input(|i| i.smooth_scroll_delta), egui::Vec2::ZERO, "the scroll area must not use the wheel too");
                }
            });
        });
        got
    }

    fn wheel(unit: MouseWheelUnit, y: f32) -> Event {
        Event::MouseWheel { unit, delta: vec2(0.0, y), modifiers: Default::default() }
    }

    #[test]
    fn wheel_zooms_trackpad_moves_middle_button_drags() {
        let ctx = egui::Context::default();
        let at = pos2(400.0, 300.0);
        frame(&ctx, vec![Event::PointerMoved(at)]);
        // mouse wheel, away from the user: the drawing grows; towards: it shrinks
        let (zoom, pan, _) = frame(&ctx, vec![wheel(MouseWheelUnit::Line, 1.0)]);
        assert!(zoom > 1.0 && pan == egui::Vec2::ZERO, "zoom {zoom} pan {pan:?}");
        for _ in 0..60 {
            frame(&ctx, vec![]); // let the smooth scroll run out
        }
        let (zoom, _, _) = frame(&ctx, vec![wheel(MouseWheelUnit::Line, -1.0)]);
        assert!(zoom < 1.0, "zoom {zoom}");
        for _ in 0..60 {
            frame(&ctx, vec![]);
        }
        // trackpad scroll: the drawing moves, its size stays
        let (zoom, pan, _) = frame(&ctx, vec![wheel(MouseWheelUnit::Point, 30.0)]);
        assert!(zoom == 1.0 && pan.y > 0.0, "zoom {zoom} pan {pan:?}");
        for _ in 0..60 {
            frame(&ctx, vec![]);
        }
        // middle button held and moved: the drawing follows the mouse
        let press = |pressed| Event::PointerButton { pos: at, button: PointerButton::Middle, pressed, modifiers: Default::default() };
        frame(&ctx, vec![press(true)]);
        let (zoom, pan, _) = frame(&ctx, vec![Event::PointerMoved(pos2(420.0, 310.0))]);
        assert_eq!((zoom, pan), (1.0, vec2(20.0, 10.0)));
        frame(&ctx, vec![press(false)]);
        // mouse outside the window: nothing
        frame(&ctx, vec![Event::PointerGone]);
        assert_eq!(frame(&ctx, vec![wheel(MouseWheelUnit::Line, 1.0)]), (1.0, egui::Vec2::ZERO, false));
    }
}
