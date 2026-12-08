//! Drawing: profile view, wing view, cut preview (LitCut-like) and the panel-cut table views.

use crate::i18n::{tr, trd};
use crate::config::Colors;
use crate::cut::Trajectory;
use crate::model::{HoleShape, LeCut, Panel, Project, TeCut};
use crate::profile::P;
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2};

pub const NAVY: Color32 = Color32::from_rgb(0, 0, 128);
pub const BLOCK: Color32 = Color32::from_rgb(0, 0, 200);
pub const GREY: Color32 = Color32::from_rgb(150, 150, 150);
pub const PURPLE: Color32 = Color32::from_rgb(160, 60, 200);

pub fn c32(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// Colours, strokes and fonts of the section drawing. `classic()` holds exactly the original values.
struct Look {
    modern: bool,
    bg: Color32,
    block: Stroke,
    block_fill: Option<Color32>,
    title_font: FontId,
    title_col: Color32,
    guide: Stroke,
    chord: Stroke,
    orig: Stroke,
    outline_w: f32,
    edge: Stroke,
    cut: Stroke,
    num_font: FontId,
    num_col: Color32,
    num_font2: FontId,
    legend_font: FontId,
    legend_col: Color32,
    dims_font: FontId,
    dims_col: Color32,
}

impl Look {
    fn classic() -> Look {
        Look {
            modern: false,
            bg: Color32::WHITE,
            block: Stroke::new(1.0_f32, BLOCK),
            block_fill: None,
            title_font: serif(15.0),
            title_col: NAVY,
            guide: Stroke::new(1.0_f32, GREY),
            chord: Stroke::new(1.0_f32, GREY),
            orig: Stroke::new(1.0_f32, Color32::BLACK),
            outline_w: 1.3,
            edge: Stroke::new(1.0_f32, Color32::BLACK),
            cut: Stroke::new(1.0_f32, Color32::from_rgb(0, 0, 200)),
            num_font: FontId::proportional(10.0),
            num_col: NAVY,
            num_font2: FontId::proportional(9.0),
            legend_font: serif(14.0),
            legend_col: NAVY,
            dims_font: serif(14.0),
            dims_col: NAVY,
        }
    }
    fn modern() -> Look {
        let p = crate::theme::modern();
        Look {
            modern: true,
            bg: p.canvas,
            block: Stroke::new(1.0_f32, p.border_strong.gamma_multiply(0.8)),
            block_fill: Some(p.surface_alt),
            title_font: FontId::proportional(crate::theme::BODY_SIZE),
            title_col: p.text,
            guide: Stroke::new(1.0_f32, p.border_strong),
            chord: Stroke::new(1.0_f32, p.text_muted.gamma_multiply(0.55)),
            orig: Stroke::new(1.0_f32, p.text_muted),
            outline_w: 2.0,
            edge: Stroke::new(1.25_f32, p.text_muted),
            cut: Stroke::new(1.5_f32, p.accent_hover),
            num_font: FontId::proportional(crate::theme::SMALL_SIZE),
            num_col: p.text_muted,
            num_font2: FontId::proportional(crate::theme::SMALL_SIZE - 1.0),
            legend_font: FontId::proportional(crate::theme::SMALL_SIZE + 0.5),
            legend_col: p.text_muted,
            dims_font: FontId::proportional(crate::theme::BODY_SIZE),
            dims_col: p.text_muted,
        }
    }
    fn get() -> Look {
        if crate::theme::is_modern() {
            Look::modern()
        } else {
            Look::classic()
        }
    }
}

/// Modern: the default red / green settings colours become the palette's `upper` / `lower`
/// (right for both variants); colours the user chose stay as they are.
fn soft(c: [u8; 3]) -> Color32 {
    let p = crate::theme::modern();
    match c {
        [255, 0, 0] => p.upper,
        [0, 160, 0] => p.lower,
        _ => c32(c),
    }
}

/// Faint grid inside a drawing frame (modern drawings only).
fn faint_grid(painter: &egui::Painter, rect: Rect, step: f32) {
    let p = crate::theme::modern();
    let pt = painter.with_clip_rect(rect.shrink(1.0));
    let st = Stroke::new(1.0_f32, p.canvas_grid.gamma_multiply(0.7));
    let mut x = rect.left() + step;
    while x < rect.right() {
        pt.vline(x, rect.y_range(), st);
        x += step;
    }
    let mut y = rect.bottom() - step;
    while y > rect.top() {
        pt.hline(rect.x_range(), y, st);
        y -= step;
    }
}

/// The colour of a surface line: Classic uses the settings colour as is.
fn surf(c: [u8; 3]) -> Color32 {
    if crate::theme::is_modern() {
        soft(c)
    } else {
        c32(c)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ViewFlags {
    pub numbers_orig: bool,
    pub numbers_cut: bool,
    pub superposed: bool,
    pub no_sweep: bool,
    pub legends: bool,
    pub le_on_top: bool,
    pub full_wing: bool,
    pub interval: usize,
}

/// Map block coordinates (mm, y up) into a screen rectangle.
#[derive(Clone, Copy)]
pub struct Map {
    pub origin: Pos2,
    pub scale: f32,
}

impl Map {
    pub fn p(&self, q: P) -> Pos2 {
        Pos2::new(self.origin.x + q[0] as f32 * self.scale, self.origin.y - q[1] as f32 * self.scale)
    }
}

fn polyline(painter: &egui::Painter, m: &Map, pts: &[P], stroke: Stroke) {
    if pts.len() >= 2 {
        painter.add(Shape::line(pts.iter().map(|q| m.p(*q)).collect(), stroke));
    }
}

fn dashed(painter: &egui::Painter, m: &Map, pts: &[P], stroke: Stroke) {
    if pts.len() >= 2 {
        let v: Vec<Pos2> = pts.iter().map(|q| m.p(*q)).collect();
        painter.extend(Shape::dashed_line(&v, stroke, 4.0, 3.0));
    }
}

/// Draw one section (root or tip) of a panel in its block, the way the original's profile view does.
#[allow(clippy::too_many_arguments)]
pub fn draw_section(
    painter: &egui::Painter,
    m: &Map,
    panel: &Panel,
    tip: bool,
    colors: &Colors,
    flags: &ViewFlags,
    title: &str,
    cut_path: Option<&[P]>,
) {
    let lk = Look::get();
    let s = panel.place(tip);
    let sec = if tip { panel.tip_section() } else { &panel.root };
    let bx0 = s.x_le - sec.le_margin;
    let bx = s.x_le + s.chord + sec.te_margin;
    let by = s.block_y;
    // this section's own block (blue, as in the original)
    let r = Rect::from_two_pos(m.p([bx0, 0.0]), m.p([bx, by]));
    if lk.modern {
        let fr = r.expand(3.0);
        if let Some(f) = lk.block_fill {
            painter.rect_filled(fr, 6.0, f);
        }
        let pal = crate::theme::modern();
        // quarter lines of the block: a quiet design grid behind the airfoil
        let gs = Stroke::new(1.0_f32, pal.canvas_grid);
        for k in 1..4 {
            let f = k as f32 / 4.0;
            painter.vline(r.left() + r.width() * f, r.y_range(), gs);
            painter.hline(r.x_range(), r.top() + r.height() * f, gs);
        }
        painter.rect_stroke(fr, 6.0, lk.block, StrokeKind::Middle);
        painter.text(fr.left_top() + Vec2::new(3.0, -5.0), Align2::LEFT_BOTTOM, title, lk.title_font.clone(), lk.title_col);
    } else {
        painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, BLOCK), StrokeKind::Middle);
        painter.text(r.left_top() + Vec2::new(4.0, -4.0), Align2::LEFT_BOTTOM, title, serif(15.0), NAVY);
    }
    // margin lines (LE and TE of the profile)
    let le_x = s.x_le;
    let te_x = s.x_le + s.chord;
    dashed(painter, m, &[[le_x, 0.0], [le_x, by]], lk.guide);
    dashed(painter, m, &[[te_x, 0.0], [te_x, by]], lk.guide);
    // chord & mean line
    dashed(painter, m, &[s.le, s.te], lk.chord);
    dashed(painter, m, &s.mean, lk.chord);
    let (cu, cl) = if tip { (colors.tip_upper, colors.tip_lower) } else { (colors.root_upper, colors.root_lower) };
    let (cu_c, cl_c) = (surf(cu), surf(cl));
    if panel.wing_panel {
        // original profile (black) when a skin makes it differ from the cut
        if panel.skin && sec.skin > 0.0 {
            polyline(painter, m, &s.upper, lk.orig);
            polyline(painter, m, &s.lower, lk.orig);
        }
        polyline(painter, m, &s.cut_upper, Stroke::new(lk.outline_w, cu_c));
        polyline(painter, m, &s.cut_lower, Stroke::new(lk.outline_w, cl_c));
        // point ticks
        for q in s.cut_upper.iter().chain(s.cut_lower.iter()) {
            let p = m.p(*q);
            if lk.modern {
                painter.circle_filled(p, 1.1, crate::theme::modern().canvas_ink.gamma_multiply(0.28));
            } else {
                painter.line_segment([p - Vec2::new(1.5, 0.0), p + Vec2::new(1.5, 0.0)], Stroke::new(1.5_f32, Color32::BLACK));
            }
        }
        // trailing edge prolongation
        if sec.te_margin > 0.0 {
            let up = &s.cut_upper;
            let lo = &s.cut_lower;
            let ext = |a: P, b: P| -> P {
                let k = if (b[0] - a[0]).abs() > 1e-9 { (b[1] - a[1]) / (b[0] - a[0]) } else { 0.0 };
                [bx, b[1] + k * (bx - b[0])]
            };
            let ut = *up.last().unwrap();
            let lt = *lo.last().unwrap();
            let u2 = up[up.len() - 2];
            let l2 = lo[lo.len() - 2];
            let st = lk.edge;
            match panel.te_cut {
                TeCut::Horizontal => polyline(painter, m, &[s.te, [bx, s.te[1]]], st),
                TeCut::Upper => polyline(painter, m, &[ut, ext(u2, ut)], st),
                TeCut::Mean => {
                    let n = s.mean.len();
                    polyline(painter, m, &[s.te, ext(s.mean[n - 2], s.mean[n - 1])], st)
                }
                TeCut::Both => {
                    polyline(painter, m, &[ut, ext(u2, ut)], st);
                    polyline(painter, m, &[lt, ext(l2, lt)], st);
                }
            }
        }
        // leading edge cut
        if sec.le_margin > 0.0 {
            let st = lk.edge;
            match panel.le_cut {
                LeCut::None => {}
                LeCut::Horizontal => polyline(painter, m, &[[bx0, s.le[1]], s.le], st),
                LeCut::X => {
                    let x = &sec.xle;
                    let bt = x.beta.to_radians().tan();
                    let at = x.alpha.to_radians().tan();
                    let udx = (x.h1 * bt).min(x.length);
                    let udy = if bt > 1e-9 { udx / bt } else { x.h1 };
                    let ldx = (x.h2 * at).min(x.length);
                    let ldy = if at > 1e-9 { ldx / at } else { x.h2 };
                    let le = s.le;
                    let xl = (le[0] - x.length).max(bx0);
                    polyline(painter, m, &[le, [le[0] - udx, le[1] + udy], [xl, le[1] + udy], [xl, le[1] - ldy], [le[0] - ldx, le[1] - ldy], le], st);
                }
            }
        }
    } else {
        // complex shape: red when counter clockwise
        let c = &sec.airfoil.outline();
        let ccw = crate::profile::signed_area(c) > 0.0;
        let pts: Vec<P> = c
            .iter()
            .map(|q| [s.x_le + q[0] * sec.chord, sec.basic_height + q[1] * sec.chord])
            .collect();
        polyline(painter, m, &pts, Stroke::new(lk.outline_w, if ccw { cu_c } else { cl_c }));
        if flags.numbers_orig || flags.numbers_cut {
            for (i, q) in pts.iter().enumerate().step_by(flags.interval.max(1)) {
                painter.text(m.p(*q), Align2::LEFT_BOTTOM, format!("{i}"), lk.num_font.clone(), lk.num_col);
            }
        }
    }
    if let Some(path) = cut_path {
        polyline(painter, m, path, lk.cut);
    }
    // lightening holes: outline and slit in the colour of the surface they are cut from, a hole
    // that does not fit in the error colour, its number inside
    if panel.wing_panel && panel.holes.iter().any(|h| h.active) {
        let bad = panel.hole_problems();
        let err = if lk.modern { crate::theme::modern().danger } else { c32(colors.error) };
        for (i, h) in panel.holes.iter().enumerate().filter(|(_, h)| h.active) {
            let g = panel.hole_geo(&s, h, tip);
            let col = if bad.iter().any(|b| b.0 == i) { err } else if h.from_upper { cu_c } else { cl_c };
            let dir = if h.from_upper { 1.0 } else { -1.0 };
            let o = crate::model::hole_outline(g.center, g.half, g.r.max(0.0), h.shape == HoleShape::Round, dir);
            let st = Stroke::new(lk.outline_w, col);
            polyline(painter, m, &o, st);
            polyline(painter, m, &[g.slit, o[0]], st);
            if g.r as f32 * m.scale > 7.0 {
                painter.text(m.p(g.center), Align2::CENTER_CENTER, format!("{}", i + 1), lk.num_font2.clone(), col);
            }
        }
    }
    // spars outline
    if panel.wing_panel {
        // point numbers
        if flags.numbers_orig || flags.numbers_cut {
            let src = if flags.numbers_cut { (&s.cut_upper, &s.cut_lower) } else { (&s.upper, &s.lower) };
            for (i, q) in src.0.iter().enumerate().step_by(flags.interval.max(1)) {
                painter.text(m.p(*q), Align2::CENTER_BOTTOM, format!("{i}"), lk.num_font2.clone(), cu_c);
            }
            for (i, q) in src.1.iter().enumerate().step_by(flags.interval.max(1)) {
                painter.text(m.p(*q), Align2::CENTER_TOP, format!("{i}"), lk.num_font2.clone(), cl_c);
            }
        }
    }
    if flags.legends {
        let skin = if panel.skin { sec.skin } else { 0.0 };
        // c chord, s skin, cmb camber, thk thickness (Croatian: t tetiva, o oplata, zakr, deb)
        let (c, s, cmb, thk) = crate::i18n::lang().profile_marks();
        let text = format!(
            "{}, {:5.3} mm {c}, {:5.3} mm {s}, {:5.3}%{cmb}, {:5.3}%{thk}",
            sec.airfoil.name, sec.chord, skin, sec.camber, sec.thickness
        );
        if lk.modern {
            // under the block, so it never touches the frame
            painter.text(r.left_bottom() + Vec2::new(3.0, 8.0), Align2::LEFT_TOP, text, lk.legend_font.clone(), lk.legend_col);
        } else {
            painter.text(r.right_bottom() + Vec2::new(-4.0, -4.0), Align2::RIGHT_BOTTOM, text, serif(14.0), NAVY);
        }
    }
}

/// Serif text, like the original's drawings (a system serif font when one is found).
pub fn serif(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("serif".into()))
}

pub fn serif_bold(size: f32) -> FontId {
    FontId::new(size, egui::FontFamily::Name("serif-bold".into()))
}

/// Points per mm at 100 % (real size on a 96 dpi screen).
pub const PT_PER_MM: f32 = 96.0 / 25.4;

/// x range of one section's own block (wing coordinates of the placed section).
fn section_block(panel: &Panel, tip: bool) -> (f64, f64) {
    let s = if tip { panel.tip_section() } else { &panel.root };
    let ps = panel.place(tip);
    (ps.x_le - s.le_margin, ps.x_le + s.chord + s.te_margin)
}

/// Profile view: current panel root, block dimensions, then tip (or superposed).
/// `zoom` is a real-size factor (1.0 = 100 %); 0 fits the window.
pub fn profile_view(
    ui: &mut egui::Ui,
    project: &Project,
    colors: &Colors,
    flags: &ViewFlags,
    zoom: f32,
    cut_paths: Option<(&[P], &[P])>,
) -> egui::Response {
    let panel = project.panel();
    let avail = ui.available_size();
    let (r0, r1) = section_block(panel, false);
    let (t0, t1) = section_block(panel, true);
    // with "no sweep" the tip is drawn under the root (LE aligned)
    let shift = if flags.no_sweep { panel.place(false).x_le - panel.place(true).x_le } else { 0.0 };
    let x_min = r0.min(t0 + shift).min(0.0);
    let x_max = r1.max(t1 + shift).max(panel.block_x());
    let w_mm = (x_max - x_min).max(1.0) as f32;
    // row height: the foam block, or the shape when it is taller (complex shapes from HPGL / DXF)
    let top = [false, true]
        .iter()
        .flat_map(|&tip| {
            let ps = panel.place(tip);
            ps.upper.into_iter().chain(ps.lower).map(|p| p[1]).collect::<Vec<f64>>()
        })
        .fold(panel.foam_thickness, f64::max);
    let by = top.max(1.0) as f32;
    let margin_l = 90.0;
    let two = !flags.superposed;
    let rows = if two { 2.0 } else { 1.0 };
    let fixed_h = 46.0 + if two { 46.0 } else { 0.0 } + 20.0;
    let scale = if zoom <= 0.0 {
        ((avail.x - margin_l - 30.0) / w_mm).min((avail.y - fixed_h) / (by * rows)).max(0.05)
    } else {
        zoom * PT_PER_MM
    };
    // kept for zooming with the mouse: the scale in use, also when the drawing is fitted
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("profile_view_scale"), scale));
    let h = fixed_h + by * scale * rows;
    let size = Vec2::new((w_mm * scale + margin_l + 30.0).max(avail.x), h.max(avail.y));
    let (resp, painter) = ui.allocate_painter(size, Sense::click());
    let rect = resp.rect;
    let lk = Look::get();
    painter.rect_filled(rect, 0.0, lk.bg);
    let pnum = project.current + 1;
    let ox = rect.left() + margin_l - x_min as f32 * scale;
    let m1 = Map { origin: Pos2::new(ox, rect.top() + 40.0 + by * scale), scale };
    draw_section(&painter, &m1, panel, false, colors, flags, &trd(&format!("Panel {pnum} - Root")), cut_paths.map(|c| c.0));
    if flags.superposed {
        let m = Map { origin: Pos2::new(ox + shift as f32 * scale, m1.origin.y), scale };
        draw_section(&painter, &m, panel, true, colors, &ViewFlags { legends: false, ..*flags }, "", cut_paths.map(|c| c.1));
    } else {
        let m2 = Map { origin: Pos2::new(ox + shift as f32 * scale, m1.origin.y + 46.0 + by * scale), scale };
        draw_section(&painter, &m2, panel, true, colors, flags, tr("Tip"), cut_paths.map(|c| c.1));
    }
    // block dimensions, at the left between root and tip as in the original
    let t = trd(&format!("Block dim.\nZ: {:.1}\nY: {:.1}\nX: {:.1}", panel.span, panel.foam_thickness, panel.block_x()));
    painter.text(Pos2::new(rect.left() + 6.0, m1.origin.y + 4.0), Align2::LEFT_TOP, t, lk.dims_font.clone(), lk.dims_col);
    resp
}

/// Mean aerodynamic chord of the half wing and its distance from the root.
pub fn mac(project: &Project) -> (f64, f64, f64) {
    let (mut c2, mut a, mut zc) = (0.0, 0.0, 0.0);
    let mut z0 = 0.0;
    for p in &project.panels {
        let (cr, ct, l) = (p.root.chord, p.tip_section().chord, p.span);
        c2 += l * (cr * cr + cr * ct + ct * ct) / 3.0;
        a += l * (cr + ct) / 2.0;
        zc += l * (z0 * (cr + ct) / 2.0 + l * (cr + 2.0 * ct) / 6.0);
        z0 += l;
    }
    if a <= 0.0 {
        return (0.0, 0.0, 0.0);
    }
    (c2 / a, zc / a, a / 10000.0)
}

/// Wing view as in the original: top view (blocks, LE/TE lines), the figures, front view.
/// Returns the clicked panel index.
pub fn wing_view(ui: &mut egui::Ui, project: &Project, flags: &ViewFlags, zoom: f32) -> (egui::Response, Option<usize>) {
    let avail = ui.available_size();
    struct Q {
        z0: f64,
        z1: f64,
        le0: f64,
        te0: f64,
        le1: f64,
        te1: f64,
        b0: (f64, f64),
        b1: (f64, f64),
        y0: f64,
        y1: f64,
        up0: f64,
        lo0: f64,
        up1: f64,
        lo1: f64,
        foam: f64,
    }
    let mut qs = Vec::new();
    let (mut z, mut le, mut y) = (0.0, 0.0, 0.0);
    for p in &project.panels {
        let t = p.tip_section();
        let sweep = if flags.no_sweep { 0.0 } else { p.tip_offset() };
        let dy = p.dihedral_mm();
        let pr = p.place(false);
        let pt = p.place(true);
        let ext = |v: &Vec<P>, hi: bool| v.iter().map(|q| q[1]).fold(if hi { f64::MIN } else { f64::MAX }, |a, b| if hi { a.max(b) } else { a.min(b) });
        qs.push(Q {
            z0: z,
            z1: z + p.span,
            le0: le,
            te0: le + p.root.chord,
            le1: le + sweep,
            te1: le + sweep + t.chord,
            b0: (le - p.root.le_margin, le + p.root.chord + p.root.te_margin),
            b1: (le + sweep - t.le_margin, le + sweep + t.chord + t.te_margin),
            y0: y,
            y1: y + dy,
            up0: ext(&pr.upper, true),
            lo0: ext(&pr.lower, false),
            up1: ext(&pt.upper, true) - dy,
            lo1: ext(&pt.lower, false) - dy,
            foam: p.foam_thickness,
        });
        z += p.span;
        le += sweep;
        y += dy;
    }
    let span = z.max(1.0);
    let min_x = qs.iter().map(|q| q.b0.0.min(q.b1.0)).fold(0.0, f64::min);
    let max_x = qs.iter().map(|q| q.b0.1.max(q.b1.1)).fold(1.0, f64::max);
    let max_y = qs.iter().map(|q| q.y0.max(q.y1) + q.foam).fold(1.0, f64::max);
    let min_y = qs.iter().map(|q| q.y0.min(q.y1)).fold(0.0, f64::min);
    let full = flags.full_wing;
    let width_mm = if full { 2.0 * span } else { span };
    let margin_l = 70.0f32;
    let line_h = 21.0f32;
    let table_h = line_h * 9.0 + 10.0;
    // figures beside the drawings when the window is wide enough, under them otherwise
    let table_w = (150.0 + 70.0 * project.panels.len() as f32).max(330.0);
    let beside = avail.x - table_w > 420.0;
    let draw_w = if beside { avail.x - table_w - 30.0 } else { avail.x };
    let gaps = if beside { 90.0 } else { 90.0 + table_h };
    let scale = if zoom <= 0.0 {
        (((draw_w - margin_l - 30.0) as f64 / width_mm).min((avail.y - gaps).max(60.0) as f64 / (max_x - min_x + max_y - min_y)) as f32).max(0.01)
    } else {
        zoom * PT_PER_MM
    };
    // kept for zooming with the mouse: the scale in use, also when the drawing is fitted
    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::new("wing_view_scale"), scale));
    let top_h = (max_x - min_x) as f32 * scale;
    let front_h = (max_y - min_y) as f32 * scale;
    let draw_px = width_mm as f32 * scale + margin_l + 30.0;
    let h = if beside { (30.0 + top_h + 40.0 + front_h + 30.0).max(table_h + 40.0) } else { 30.0 + top_h + 30.0 + table_h + front_h + 40.0 };
    let w = if beside { draw_px.max(draw_w) + table_w + 20.0 } else { draw_px };
    let size = Vec2::new(w.max(avail.x), h.max(avail.y));
    let (resp, painter) = ui.allocate_painter(size, Sense::click());
    let rect = resp.rect;
    let md = crate::theme::is_modern();
    let pal = crate::theme::modern();
    painter.rect_filled(rect, 0.0, if md { pal.canvas } else { Color32::WHITE });
    let cx = rect.left() + margin_l + if full { span as f32 * scale } else { 0.0 };
    let top = rect.top() + 30.0;
    let fx = |x: f64| -> f32 {
        if flags.le_on_top {
            top + (x - min_x) as f32 * scale
        } else {
            top + (max_x - x) as f32 * scale
        }
    };
    let blue = if md { Stroke::new(1.0_f32, pal.border_strong) } else { Stroke::new(1.0_f32, Color32::from_rgb(0, 0, 220)) };
    let magenta = if md { Stroke::new(1.25_f32, pal.text_muted) } else { Stroke::new(1.0_f32, Color32::from_rgb(230, 0, 230)) };
    let mut selected: Vec<Vec<Pos2>> = Vec::new();
    let mut clicked = None;
    let sides: Vec<f32> = if full { vec![1.0, -1.0] } else { vec![1.0] };
    for (i, q) in qs.iter().enumerate() {
        for &sd in &sides {
            let zx = |zz: f64| cx + sd * zz as f32 * scale;
            let blk = vec![
                Pos2::new(zx(q.z0), fx(q.b0.0)),
                Pos2::new(zx(q.z1), fx(q.b1.0)),
                Pos2::new(zx(q.z1), fx(q.b1.1)),
                Pos2::new(zx(q.z0), fx(q.b0.1)),
            ];
            let fill = if md {
                if i == project.current { pal.accent.gamma_multiply(if crate::theme::is_dark() { 0.13 } else { 0.18 }) } else { pal.surface_alt }
            } else if i == project.current {
                Color32::from_rgb(232, 238, 255)
            } else {
                Color32::WHITE
            };
            if md && i == project.current {
                selected.push(blk.clone());
            }
            painter.add(Shape::convex_polygon(blk.clone(), fill, blue));
            painter.line_segment([Pos2::new(zx(q.z0), fx(q.le0)), Pos2::new(zx(q.z1), fx(q.le1))], magenta);
            painter.line_segment([Pos2::new(zx(q.z0), fx(q.te0)), Pos2::new(zx(q.z1), fx(q.te1))], magenta);
            if let (Some(pos), true) = (resp.interact_pointer_pos(), resp.clicked()) {
                let zz = ((pos.x - cx) / scale / sd) as f64;
                if zz >= q.z0 && zz <= q.z1 && pos.y < top + top_h + 10.0 {
                    clicked = Some(i);
                }
            }
        }
    }
    for blk in selected.drain(..) {
        painter.add(Shape::closed_line(blk, Stroke::new(2.0_f32, pal.accent_hover)));
    }
    if let Some(q) = qs.first() {
        let (lf, lc) = if md { (FontId::proportional(crate::theme::BODY_SIZE), pal.text_muted) } else { (serif(16.0), NAVY) };
        painter.text(Pos2::new(cx - 4.0 - if full { span as f32 * scale } else { 0.0 }, fx(q.le0)), Align2::RIGHT_CENTER, tr("LE"), lf.clone(), lc);
        painter.text(Pos2::new(cx - 4.0 - if full { span as f32 * scale } else { 0.0 }, fx(q.te0)), Align2::RIGHT_CENTER, tr("TE"), lf, lc);
    }
    // figures
    let (avc, dist, surf) = mac(project);
    let (lx, mut ty) = if beside {
        (rect.left() + draw_px.max(draw_w) + 10.0, rect.top() + 18.0)
    } else {
        (rect.left() + 8.0, top + top_h + 30.0)
    };
    if beside {
        let r = Rect::from_min_size(Pos2::new(lx - 8.0, ty - 8.0), Vec2::new(table_w, table_h + 12.0));
        if md {
            painter.rect(r, pal.radius_lg as f32, pal.surface_alt, Stroke::new(1.0_f32, pal.border), StrokeKind::Inside);
        } else {
            painter.rect(r, 6.0, Color32::from_rgb(246, 248, 252), Stroke::new(1.0_f32, Color32::from_rgb(214, 220, 232)), StrokeKind::Inside);
        }
    }
    let (tf, t_txt, t_lab) = if md { (FontId::proportional(crate::theme::BODY_SIZE), pal.text, pal.text_muted) } else { (serif(15.0), NAVY, NAVY) };
    let summary = if beside {
        trd(&format!("Av.C= {:.1}mm   Surf= {:.2}dm2\nDist root-Av.C= {:.1}mm", avc, surf, dist))
    } else {
        trd(&format!("Av.C= {:.1}mm  Dist root-Av.C= {:.1}mm  Surf= {:.2}dm2", avc, dist, surf))
    };
    painter.text(Pos2::new(lx, ty), Align2::LEFT_TOP, summary, tf.clone(), t_txt);
    ty += if beside { 2.0 * line_h + 6.0 } else { line_h + 4.0 };
    if md && beside {
        painter.hline(lx..=(lx + table_w - 24.0), ty - 4.0, Stroke::new(1.0_f32, pal.border));
    }
    let labels = [tr("Dd (°/mm)"), tr("Av.C (mm)"), tr("Surf.(dm2)"), tr("Cr (mm)"), tr("Ct (mm)"), tr("Lg (mm)"), tr("Panel")];
    for (k, l) in labels.iter().enumerate() {
        painter.text(Pos2::new(lx, ty + k as f32 * line_h), Align2::LEFT_TOP, *l, tf.clone(), t_lab);
    }
    let mut next_free = lx + 100.0;
    for (i, (p, q)) in project.panels.iter().zip(qs.iter()).enumerate() {
        let x = if beside { next_free } else { (cx + q.z0 as f32 * scale).max(next_free) };
        let (cr, ct) = (p.root.chord, p.tip_section().chord);
        let pm = 2.0 / 3.0 * (cr * cr + cr * ct + ct * ct) / (cr + ct).max(1e-9);
        let deg = if p.dihedral_in_degree { p.dihedral } else { (p.dihedral / p.span.max(1e-9)).atan().to_degrees() };
        let vals = [
            format!("{:.1}  /{:.0}", deg, p.dihedral_mm()),
            format!("{:.1}", pm),
            format!("{:.2}", p.area_dm2()),
            format!("{:.0}", cr),
            format!("{:.0}", ct),
            format!("{:.0}", p.span),
            format!("{}", i + 1),
        ];
        let mut wmax: f32 = 0.0;
        let mut galleys = Vec::new();
        for (k, v) in vals.iter().enumerate() {
            let col = if md {
                if i == project.current { pal.accent_hover } else { pal.text }
            } else if i == project.current {
                Color32::from_rgb(170, 0, 0)
            } else {
                NAVY
            };
            let g = painter.layout_no_wrap(v.clone(), tf.clone(), col);
            wmax = wmax.max(g.size().x);
            galleys.push((k, g, col));
        }
        // modern: numbers right-aligned in their column so the digits line up
        for (k, g, col) in galleys {
            let dx = if md { wmax.max(40.0) - g.size().x } else { 0.0 };
            painter.galley(Pos2::new(x + dx, ty + k as f32 * line_h), g, col);
        }
        next_free = x + wmax.max(40.0) + 16.0;
    }
    // front view
    let base = if beside { top + top_h + 40.0 + (max_y as f32) * scale } else { ty + 7.0 * line_h + 6.0 + (max_y as f32) * scale };
    let fy = |v: f64| base - v as f32 * scale;
    for (i, q) in qs.iter().enumerate() {
        for &sd in &sides {
            let zx = |zz: f64| cx + sd * zz as f32 * scale;
            let blk = vec![
                Pos2::new(zx(q.z0), fy(q.y0)),
                Pos2::new(zx(q.z1), fy(q.y1)),
                Pos2::new(zx(q.z1), fy(q.y1 + q.foam)),
                Pos2::new(zx(q.z0), fy(q.y0 + q.foam)),
            ];
            let fill = if md {
                if i == project.current { pal.accent.gamma_multiply(if crate::theme::is_dark() { 0.13 } else { 0.18 }) } else { pal.surface_alt }
            } else if i == project.current {
                Color32::from_rgb(232, 238, 255)
            } else {
                Color32::WHITE
            };
            if md && i == project.current {
                selected.push(blk.clone());
            }
            painter.add(Shape::convex_polygon(blk, fill, blue));
            let (up_s, lo_s) = if md {
                (Stroke::new(1.5_f32, pal.upper), Stroke::new(1.5_f32, pal.lower))
            } else {
                (Stroke::new(1.0_f32, Color32::RED), Stroke::new(1.0_f32, Color32::from_rgb(0, 170, 0)))
            };
            painter.line_segment([Pos2::new(zx(q.z0), fy(q.y0 + q.up0)), Pos2::new(zx(q.z1), fy(q.y1 + q.up1))], up_s);
            painter.line_segment([Pos2::new(zx(q.z0), fy(q.y0 + q.lo0)), Pos2::new(zx(q.z1), fy(q.y1 + q.lo1))], lo_s);
        }
    }
    for blk in selected.drain(..) {
        painter.add(Shape::closed_line(blk, Stroke::new(2.0_f32, pal.accent_hover)));
    }
    (resp, clicked)
}

/// LitCut-like preview of a trajectory: left side purple, right side grey; progress marker.
pub fn trajectory_view(ui: &mut egui::Ui, traj: &Trajectory, progress: Option<f64>, size: Vec2) -> egui::Response {
    let (resp, painter) = ui.allocate_painter(size, Sense::hover());
    let rect = resp.rect;
    let md = crate::theme::is_modern();
    let pal = crate::theme::modern();
    if md {
        painter.rect_filled(rect, 8.0, pal.canvas);
        faint_grid(&painter, rect, 32.0);
        painter.rect_stroke(rect, 8.0, Stroke::new(1.0_f32, pal.border), StrokeKind::Inside);
    } else {
        painter.rect_filled(rect, 0.0, Color32::from_rgb(236, 233, 216));
    }
    let pos = traj.positions();
    let (lo, hi) = traj.bounds();
    let w = (hi[0] - lo[0]).max(1.0);
    let h = (hi[1] - lo[1]).max(1.0);
    let scale = ((rect.width() - 30.0) as f64 / w).min((rect.height() - 30.0) as f64 / h) as f32;
    let m = |x: f64, y: f64| Pos2::new(rect.left() + 15.0 + (x - lo[0]) as f32 * scale, rect.bottom() - 15.0 - (y - lo[1]) as f32 * scale);
    let right: Vec<Pos2> = pos.iter().map(|p| m(p[2], p[3])).collect();
    let left: Vec<Pos2> = pos.iter().map(|p| m(p[0], p[1])).collect();
    if md {
        painter.add(Shape::line(right, Stroke::new(1.5_f32, pal.text_muted.gamma_multiply(0.8))));
        painter.add(Shape::line(left, Stroke::new(1.5_f32, pal.accent_hover)));
    } else {
        painter.add(Shape::line(right, Stroke::new(1.0_f32, Color32::from_rgb(120, 120, 120))));
        painter.add(Shape::line(left, Stroke::new(1.0_f32, PURPLE)));
    }
    // zero marker
    let z = m(0.0, 0.0);
    painter.circle_stroke(z, 3.0, Stroke::new(1.0_f32, if md { pal.canvas_ink } else { Color32::BLACK }));
    if let Some(t) = progress {
        // find the position at time t
        let mut acc = 0.0;
        let mut prev = [0.0; 4];
        let mut cur = None;
        for s in &traj.segs {
            if let crate::cut::Seg::Move { t: dt, xg, yg, xd, yd } = s {
                let np = [*xg, *yg, *xd, *yd];
                if acc + dt >= t && cur.is_none() {
                    let f = if *dt > 1e-9 { (t - acc) / dt } else { 1.0 };
                    let q: Vec<f64> = (0..4).map(|i| prev[i] + (np[i] - prev[i]) * f).collect();
                    cur = Some([q[0], q[1], q[2], q[3]]);
                }
                acc += dt;
                prev = np;
            }
        }
        let q = cur.unwrap_or(prev);
        if md {
            for (c, col) in [(m(q[0], q[1]), pal.upper), (m(q[2], q[3]), pal.lower)] {
                painter.circle_filled(c, 5.5, pal.canvas);
                painter.circle_filled(c, 4.0, col);
                painter.circle_stroke(c, 5.5, Stroke::new(1.0_f32, pal.canvas_ink.gamma_multiply(0.6)));
            }
        } else {
            painter.circle_filled(m(q[0], q[1]), 4.0, Color32::RED);
            painter.circle_filled(m(q[2], q[3]), 4.0, Color32::from_rgb(0, 140, 0));
        }
    }
    if let Some(hp) = resp.hover_pos() {
        let x = lo[0] + ((hp.x - rect.left() - 15.0) / scale) as f64;
        let y = lo[1] + ((rect.bottom() - 15.0 - hp.y) / scale) as f64;
        let txt = format!("X: {:.1} Y: {:.2}", x, y);
        if md {
            let g = painter.layout_no_wrap(txt, FontId::proportional(12.0), pal.text);
            let br = Rect::from_min_size(hp + Vec2::new(10.0, 10.0), g.size()).expand2(Vec2::new(5.0, 3.0));
            painter.rect(br, 5.0, pal.surface_raised, Stroke::new(1.0_f32, pal.border_strong), StrokeKind::Inside);
            painter.galley(br.min + Vec2::new(5.0, 3.0), g, pal.text);
        } else {
            painter.text(hp + Vec2::new(10.0, 10.0), Align2::LEFT_TOP, txt, FontId::proportional(12.0), Color32::BLACK);
        }
    }
    resp
}

/// Panel cut dialog: front view (wire supports, block) and top view (block on the table).
pub fn table_views(
    ui: &mut egui::Ui,
    panel: &Panel,
    table: &crate::config::Table,
    opt: &crate::cut::CutOptions,
    size: Vec2,
) {
    let d = table.wire_distance.max(1.0);
    let span = panel.span;
    let block_left = if opt.centered {
        (d - span) / 2.0
    } else if opt.right_wing {
        opt.root_axis_offset
    } else {
        // a left wing is placed from the right axis (0x43dec0)
        d - span - opt.root_axis_offset
    };
    // front view
    ui.label(egui::RichText::new(tr("Front View")).strong());
    let (r, painter) = ui.allocate_painter(Vec2::new(size.x, size.y * 0.45), Sense::hover());
    let rect = r.rect;
    let md = crate::theme::is_modern();
    let pal = crate::theme::modern();
    let wire = if md { Stroke::new(1.5_f32, pal.text_muted) } else { Stroke::new(1.0_f32, Color32::BLACK) };
    let floor = rect.bottom() - 25.0;
    if md {
        painter.rect_filled(rect, 8.0, pal.canvas);
        faint_grid(&painter, Rect::from_min_max(rect.min, Pos2::new(rect.right(), floor)), 28.0);
        let cr = egui::CornerRadius { nw: 0, ne: 0, sw: 8, se: 8 };
        painter.rect_filled(Rect::from_min_max(Pos2::new(rect.left(), floor), rect.right_bottom()), cr, pal.surface_alt);
        painter.hline(rect.x_range(), floor, Stroke::new(1.0_f32, pal.border_strong));
        painter.rect_stroke(rect, 8.0, Stroke::new(1.0_f32, pal.border), StrokeKind::Inside);
    } else {
        painter.rect_filled(rect, 0.0, Color32::from_rgb(200, 200, 240));
        painter.rect_filled(Rect::from_min_max(Pos2::new(rect.left(), floor), rect.right_bottom()), 0.0, Color32::from_rgb(245, 220, 170));
    }
    let sx = (rect.width() - 20.0) / d as f32;
    let sy = sx.max(0.2).min((floor - rect.top() - 10.0) / (panel.foam_thickness as f32 * 1.6 + 10.0));
    let x0 = rect.left() + 10.0;
    painter.line_segment([Pos2::new(x0, rect.top()), Pos2::new(x0, floor)], wire);
    painter.line_segment([Pos2::new(x0 + d as f32 * sx, rect.top()), Pos2::new(x0 + d as f32 * sx, floor)], wire);
    let b = Rect::from_min_max(
        Pos2::new(x0 + block_left as f32 * sx, floor - (panel.foam_thickness + opt.wedge_y0) as f32 * sy),
        Pos2::new(x0 + (block_left + span) as f32 * sx, floor - opt.wedge_y0 as f32 * sy),
    );
    if md {
        painter.rect_filled(b, 3.0, pal.accent.gamma_multiply(0.16));
        painter.rect_stroke(b, 3.0, Stroke::new(1.5_f32, pal.accent_hover), StrokeKind::Middle);
    } else {
        painter.rect_filled(b, 0.0, Color32::WHITE);
        painter.rect_stroke(b, 0.0, Stroke::new(1.0_f32, Color32::BLACK), StrokeKind::Middle);
    }
    for i in 0..=10 {
        let x = x0 + i as f32 * d as f32 * sx / 10.0;
        let c = if md {
            if i % 2 == 0 { pal.upper } else { pal.lower }
        } else if i % 2 == 0 {
            Color32::RED
        } else {
            Color32::from_rgb(0, 160, 0)
        };
        painter.line_segment([Pos2::new(x, floor), Pos2::new(x, floor + 8.0)], Stroke::new(1.0_f32, c));
    }
    // top view
    ui.label(egui::RichText::new(tr("Top View")).strong());
    let (r2, p2) = ui.allocate_painter(Vec2::new(size.x, size.y * 0.5), Sense::hover());
    let rect2 = r2.rect;
    if md {
        p2.rect_filled(rect2, 8.0, pal.surface_alt);
        faint_grid(&p2, rect2, 28.0);
        p2.rect_stroke(rect2, 8.0, Stroke::new(1.0_f32, pal.border), StrokeKind::Inside);
    } else {
        p2.rect_filled(rect2, 0.0, Color32::from_rgb(245, 220, 170));
    }
    let tx = rect2.width() - 20.0;
    let s2 = (tx / d as f32).min((rect2.height() - 20.0) / (table.x_travel as f32).max(1.0));
    let ox = rect2.left() + 10.0;
    let oy = rect2.bottom() - 10.0;
    p2.line_segment([Pos2::new(ox, rect2.top()), Pos2::new(ox, oy)], wire);
    p2.line_segment([Pos2::new(ox + d as f32 * s2, rect2.top()), Pos2::new(ox + d as f32 * s2, oy)], wire);
    let bx = panel.block_x();
    let blk = Rect::from_min_max(
        Pos2::new(ox + block_left as f32 * s2, oy - (opt.offset_x0 + bx) as f32 * s2),
        Pos2::new(ox + (block_left + span) as f32 * s2, oy - opt.offset_x0 as f32 * s2),
    );
    if md {
        p2.rect_filled(blk, 3.0, pal.accent.gamma_multiply(0.16));
        p2.rect_stroke(blk, 3.0, Stroke::new(1.5_f32, pal.accent_hover), StrokeKind::Middle);
    } else {
        p2.rect_filled(blk, 0.0, Color32::WHITE);
        p2.rect_stroke(blk, 0.0, Stroke::new(1.0_f32, Color32::BLACK), StrokeKind::Middle);
    }
    // wire at zero
    p2.line_segment([Pos2::new(ox, oy), Pos2::new(ox + d as f32 * s2, oy)], if md { Stroke::new(1.5_f32, pal.warning) } else { Stroke::new(1.0_f32, Color32::from_rgb(0, 0, 200)) });
    // planform inside the block
    let (front, _) = panel.block_span_x();
    let le_r = -front;
    let le_t = panel.tip_offset() - front;
    let (zr, zt) = if opt.right_wing { (block_left, block_left + span) } else { (block_left + span, block_left) };
    let yv = |bxx: f64| oy - (opt.offset_x0 + bx - bxx) as f32 * s2;
    let pts = vec![
        Pos2::new(ox + zr as f32 * s2, yv(le_r)),
        Pos2::new(ox + zt as f32 * s2, yv(le_t)),
        Pos2::new(ox + zt as f32 * s2, yv(le_t + panel.tip_section().chord)),
        Pos2::new(ox + zr as f32 * s2, yv(le_r + panel.root.chord)),
        Pos2::new(ox + zr as f32 * s2, yv(le_r)),
    ];
    p2.add(Shape::dashed_line(&pts, Stroke::new(1.0_f32, if md { pal.accent_hover } else { Color32::from_rgb(0, 0, 160) }), 4.0, 3.0));
}
