//! Tool bar icons, drawn as vectors (own drawings that carry the same meaning as the
//! original's bitmaps: same subject, colours and order, redrawn in a flat modern style).

use egui::{epaint::CubicBezierShape, Color32, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    New,
    Open,
    Save,
    Print,
    About,
    Help,
    LitCut,
    AlignMode,
    NumOrig,
    NumCut,
    Superpose,
    NoSweep,
    Legend,
    ProfileWin,
    WingWin,
    LeTop,
    FullWing,
    // panel bar
    AlignUpper,
    AlignLower,
    AlignMiddle,
    AddPanel,
    DelPanel,
    AlignPanels,
    // profile bar
    LeNone,
    LeHoriz,
    LeX,
    TeUpper,
    TeMean,
    TeBoth,
    TeHoriz,
    Spline,
}

pub const RED: Color32 = Color32::from_rgb(220, 40, 40);
pub const GREEN: Color32 = Color32::from_rgb(30, 160, 60);
pub const BLUE: Color32 = Color32::from_rgb(30, 60, 200);
pub const MAGENTA: Color32 = Color32::from_rgb(190, 50, 200);
pub const INK: Color32 = Color32::from_rgb(45, 50, 60);
pub const FOLDER: Color32 = Color32::from_rgb(235, 180, 60);

// Colours of the classic icons (the original constants and literals). The modern interface
// has its own drawing path (`paint_modern`) and takes its colours from the modern palette.
fn white() -> Color32 {
    Color32::WHITE
}
fn red() -> Color32 {
    RED
}
fn green() -> Color32 {
    GREEN
}
fn blue() -> Color32 {
    BLUE
}
fn magenta() -> Color32 {
    MAGENTA
}
fn ink() -> Color32 {
    INK
}
fn folder() -> Color32 {
    FOLDER
}
fn amber_dark() -> Color32 {
    Color32::from_rgb(160, 110, 20)
}
fn folder_light() -> Color32 {
    Color32::from_rgb(250, 210, 100)
}
fn save_blue() -> Color32 {
    Color32::from_rgb(60, 90, 160)
}
fn paper_light() -> Color32 {
    Color32::from_rgb(230, 235, 245)
}
fn screen() -> Color32 {
    Color32::from_rgb(245, 245, 250)
}
fn print_grey() -> Color32 {
    Color32::from_rgb(110, 115, 125)
}
fn about_amber() -> Color32 {
    Color32::from_rgb(200, 150, 0)
}
fn ring_dark() -> Color32 {
    Color32::from_rgb(120, 0, 0)
}
fn wing_fill() -> Color32 {
    Color32::from_rgb(225, 230, 250)
}
fn amber() -> Color32 {
    Color32::from_rgb(230, 170, 0)
}
fn teal() -> Color32 {
    Color32::from_rgb(0, 170, 200)
}

fn grey(c: Color32) -> Color32 {
    let l = ((c.r() as u32 * 3 + c.g() as u32 * 6 + c.b() as u32) / 10) as u8;
    let l = 150 + l / 3;
    Color32::from_rgb(l, l, l)
}

/// Small profile shape (upper red, lower green) inside `r`.
fn airfoil(p: &Painter, r: Rect, up: Color32, lo: Color32, w: f32) {
    let le = Pos2::new(r.left(), r.center().y);
    let te = Pos2::new(r.right(), r.center().y);
    let h = r.height() / 2.0;
    p.add(CubicBezierShape::from_points_stroke(
        [le, Pos2::new(r.left(), r.center().y - h * 1.3), Pos2::new(r.left() + r.width() * 0.45, r.center().y - h), te],
        false,
        Color32::TRANSPARENT,
        Stroke::new(w, up),
    ));
    p.add(CubicBezierShape::from_points_stroke(
        [le, Pos2::new(r.left(), r.center().y + h * 0.6), Pos2::new(r.left() + r.width() * 0.4, r.center().y + h * 0.4), te],
        false,
        Color32::TRANSPARENT,
        Stroke::new(w, lo),
    ));
}

pub fn paint(p: &Painter, rect: Rect, icon: Icon, enabled: bool) {
    if crate::theme::is_modern() {
        paint_modern(p, rect, icon, enabled);
        return;
    }
    let c = |col: Color32| if enabled { col } else { grey(col) };
    let s = rect.width() / 20.0;
    let o = rect.min;
    let at = |x: f32, y: f32| Pos2::new(o.x + x * s, o.y + y * s);
    let rr = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(at(x0, y0), at(x1, y1));
    let st = |w: f32, col: Color32| Stroke::new(w * s.max(0.8), c(col));
    let line = |pts: &[(f32, f32)], w: f32, col: Color32| {
        p.add(Shape::line(pts.iter().map(|(x, y)| at(*x, *y)).collect(), st(w, col)));
    };
    let dots = |y: f32, col: Color32| {
        for x in [4.0, 8.0, 12.0, 16.0] {
            p.circle_stroke(at(x, y), 1.3 * s, st(1.0, col));
        }
    };
    match icon {
        Icon::New => {
            let pts = vec![at(5.0, 2.5), at(12.0, 2.5), at(15.5, 6.0), at(15.5, 17.5), at(5.0, 17.5)];
            p.add(Shape::convex_polygon(pts, c(white()), st(1.2, ink())));
            line(&[(12.0, 2.5), (12.0, 6.0), (15.5, 6.0)], 1.2, ink());
        }
        Icon::Open => {
            p.rect(rr(2.5, 5.0, 15.0, 16.0), 1.5 * s, c(folder()), st(1.0, amber_dark()), StrokeKind::Middle);
            let pts = vec![at(5.0, 9.0), at(18.0, 9.0), at(15.0, 16.0), at(2.5, 16.0)];
            p.add(Shape::convex_polygon(pts, c(folder_light()), st(1.0, amber_dark())));
        }
        Icon::Save => {
            p.rect(rr(3.0, 3.0, 17.0, 17.0), 2.0 * s, c(save_blue()), Stroke::NONE, StrokeKind::Middle);
            p.rect_filled(rr(6.0, 3.0, 14.0, 8.0), 0.5 * s, c(paper_light()));
            p.rect_filled(rr(5.5, 11.0, 14.5, 17.0), 0.5 * s, c(white()));
        }
        Icon::Print => {
            p.rect_filled(rr(6.0, 2.5, 14.0, 8.0), 0.5 * s, c(white()));
            p.rect_stroke(rr(6.0, 2.5, 14.0, 8.0), 0.5 * s, st(1.0, ink()), StrokeKind::Middle);
            p.rect(rr(2.5, 7.0, 17.5, 14.0), 2.0 * s, c(print_grey()), Stroke::NONE, StrokeKind::Middle);
            p.rect_filled(rr(6.0, 12.0, 14.0, 17.5), 0.5 * s, c(white()));
            p.rect_stroke(rr(6.0, 12.0, 14.0, 17.5), 0.5 * s, st(1.0, ink()), StrokeKind::Middle);
            p.circle_filled(at(15.0, 9.3), 0.9 * s, c(green()));
        }
        Icon::About | Icon::Help => {
            let col = if icon == Icon::About { about_amber() } else { blue() };
            if icon == Icon::Help {
                let pts = vec![at(2.5, 3.0), at(2.5, 14.0), at(5.0, 11.5), at(7.0, 16.0), at(8.6, 15.2), at(6.7, 10.8), at(10.0, 10.8)];
                p.add(Shape::closed_line(pts, st(1.1, ink())));
            }
            let cx = if icon == Icon::Help { 13.5 } else { 10.0 };
            p.add(CubicBezierShape::from_points_stroke(
                [at(cx - 3.0, 6.0), at(cx - 3.0, 1.5), at(cx + 3.5, 1.5), at(cx + 3.0, 6.0)],
                false,
                Color32::TRANSPARENT,
                st(2.0, col),
            ));
            line(&[(cx + 3.0, 6.0), (cx, 9.0), (cx, 12.0)], 2.0, col);
            p.circle_filled(at(cx, 15.5), 1.3 * s, c(col));
        }
        Icon::LitCut => {
            // trajectory viewer: screen with a cut path and the wire
            p.rect(rr(2.0, 3.0, 18.0, 15.0), 1.5 * s, c(screen()), st(1.2, ink()), StrokeKind::Middle);
            line(&[(5.0, 12.0), (5.0, 7.0), (9.0, 6.0), (15.0, 8.5), (9.5, 11.0), (5.0, 12.0)], 1.4, magenta());
            p.circle_filled(at(15.0, 8.5), 1.5 * s, c(red()));
            line(&[(7.0, 17.5), (13.0, 17.5)], 1.5, ink());
        }
        Icon::AlignMode => {
            let pts = vec![at(10.0, 1.5), at(18.5, 10.0), at(10.0, 18.5), at(1.5, 10.0)];
            p.add(Shape::convex_polygon(pts, c(red()), Stroke::NONE));
            p.circle(at(10.0, 10.0), 3.5 * s, c(white()), st(1.2, ring_dark()));
        }
        Icon::NumOrig => {
            line(&[(2.0, 10.0), (18.0, 10.0)], 1.0, ink());
            for x in [4.0, 8.0, 12.0, 16.0] {
                line(&[(x, 7.5), (x, 12.5)], 1.6, red());
            }
            p.text(at(10.0, 5.0), egui::Align2::CENTER_CENTER, "0 1 2", egui::FontId::proportional(5.0 * s), c(ink()));
        }
        Icon::NumCut => {
            line(&[(2.0, 10.0), (18.0, 10.0)], 1.0, red());
            dots(10.0, red());
            p.text(at(10.0, 5.0), egui::Align2::CENTER_CENTER, "0 1 2", egui::FontId::proportional(5.0 * s), c(ink()));
        }
        Icon::Superpose => {
            airfoil(p, rr(2.0, 4.0, 18.0, 9.0), c(red()), c(green()), 1.3 * s);
            airfoil(p, rr(4.0, 7.0, 16.0, 11.0), c(amber()), c(teal()), 1.3 * s);
            line(&[(10.0, 18.0), (10.0, 13.0)], 1.5, blue());
            line(&[(8.0, 15.0), (10.0, 13.0), (12.0, 15.0)], 1.5, blue());
        }
        Icon::NoSweep => {
            airfoil(p, rr(2.0, 3.0, 15.0, 8.0), c(red()), c(green()), 1.3 * s);
            airfoil(p, rr(5.0, 12.0, 18.0, 17.0), c(red()), c(green()), 1.3 * s);
            line(&[(2.0, 1.5), (2.0, 18.5)], 1.0, blue());
            line(&[(8.0, 14.5), (3.5, 14.5)], 1.5, blue());
            line(&[(5.0, 13.0), (3.5, 14.5), (5.0, 16.0)], 1.5, blue());
        }
        Icon::Legend => {
            line(&[(4.0, 4.0), (16.0, 4.0)], 2.2, ink());
            line(&[(10.0, 4.0), (10.0, 17.0)], 2.2, ink());
            p.text(at(10.0, 12.0), egui::Align2::CENTER_CENTER, "abc", egui::FontId::proportional(6.5 * s), c(blue()));
        }
        Icon::ProfileWin => {
            p.rect(rr(2.0, 3.0, 18.0, 17.0), 1.5 * s, c(white()), st(1.2, blue()), StrokeKind::Middle);
            p.rect_filled(rr(2.0, 3.0, 18.0, 6.0), 1.0 * s, c(blue()));
            airfoil(p, rr(4.0, 9.0, 16.0, 14.0), c(red()), c(green()), 1.3 * s);
        }
        Icon::WingWin => {
            p.rect(rr(2.0, 3.0, 18.0, 17.0), 1.5 * s, c(white()), st(1.2, blue()), StrokeKind::Middle);
            p.rect_filled(rr(2.0, 3.0, 18.0, 6.0), 1.0 * s, c(blue()));
            let pts = vec![at(4.0, 8.5), at(16.0, 9.5), at(16.0, 13.0), at(4.0, 15.0)];
            p.add(Shape::convex_polygon(pts, c(wing_fill()), st(1.1, magenta())));
        }
        Icon::LeTop => {
            p.add(CubicBezierShape::from_points_stroke(
                [at(15.5, 12.0), at(17.5, 4.0), at(6.0, 2.0), at(4.0, 9.0)],
                false,
                Color32::TRANSPARENT,
                st(1.6, blue()),
            ));
            line(&[(2.0, 6.5), (4.0, 9.5), (6.8, 7.0)], 1.6, blue());
            p.rect_stroke(rr(9.0, 12.0, 17.5, 17.5), 0.5 * s, st(1.0, ink()), StrokeKind::Middle);
            line(&[(9.0, 12.0), (17.5, 12.0)], 1.6, red());
        }
        Icon::FullWing => {
            p.rect_stroke(rr(2.0, 3.0, 9.0, 8.5), 0.5 * s, st(1.2, blue()), StrokeKind::Middle);
            p.rect_stroke(rr(11.0, 11.5, 18.0, 17.0), 0.5 * s, st(1.2, blue()), StrokeKind::Middle);
            line(&[(10.0, 6.0), (15.0, 6.0), (15.0, 9.5)], 1.3, ink());
            line(&[(13.5, 8.0), (15.0, 9.8), (16.5, 8.0)], 1.3, ink());
        }
        Icon::AlignUpper | Icon::AlignLower | Icon::AlignMiddle => {
            line(&[(4.0, 2.0), (4.0, 18.0)], 1.3, blue());
            line(&[(16.0, 2.0), (16.0, 18.0)], 1.3, blue());
            let (a, b) = match icon {
                Icon::AlignUpper => ((6.0, 6.0), (11.0, 14.0)),
                Icon::AlignLower => ((11.0, 6.0), (14.0, 14.0)),
                _ => ((8.0, 6.0), (12.0, 14.0)),
            };
            line(&[(2.0, a.0), (18.0, a.0)], 1.6, red());
            line(&[(2.0, b.0), (18.0, b.1)], 1.6, green());
            if icon == Icon::AlignMiddle {
                for x in [5.5, 8.0, 10.5, 13.0] {
                    line(&[(x, 10.0), (x + 1.2, 10.0)], 1.3, ink());
                }
            }
        }
        Icon::AddPanel | Icon::DelPanel => {
            line(&[(3.0, 3.0), (10.0, 3.0)], 1.3, magenta());
            line(&[(3.0, 17.0), (10.0, 17.0)], 1.3, magenta());
            line(&[(3.0, 3.0), (3.0, 17.0)], 1.3, blue());
            line(&[(8.0, 3.0), (8.0, 17.0)], 1.3, blue());
            if icon == Icon::AddPanel {
                line(&[(11.0, 10.0), (18.0, 10.0)], 2.4, ink());
                line(&[(14.5, 6.5), (14.5, 13.5)], 2.4, ink());
            } else {
                line(&[(10.5, 5.5), (17.5, 14.5)], 2.4, red());
                line(&[(17.5, 5.5), (10.5, 14.5)], 2.4, red());
            }
        }
        Icon::AlignPanels => {
            line(&[(2.0, 4.0), (10.0, 4.0), (18.0, 8.0)], 1.4, magenta());
            line(&[(2.0, 16.0), (10.0, 16.0), (18.0, 14.0)], 1.4, magenta());
            line(&[(2.0, 4.0), (2.0, 16.0)], 1.3, blue());
            line(&[(10.0, 4.0), (10.0, 16.0)], 2.0, blue());
            line(&[(18.0, 8.0), (18.0, 14.0)], 1.3, blue());
        }
        Icon::LeNone | Icon::LeHoriz | Icon::LeX => {
            p.rect_stroke(rr(2.0, 3.0, 19.0, 17.0), 0.5 * s, st(1.1, blue()), StrokeKind::Middle);
            p.add(CubicBezierShape::from_points_stroke(
                [at(19.0, 6.0), at(9.0, 6.0), at(8.0, 9.0), at(8.0, 10.0)],
                false,
                Color32::TRANSPARENT,
                st(1.4, red()),
            ));
            p.add(CubicBezierShape::from_points_stroke(
                [at(8.0, 10.0), at(8.0, 12.0), at(11.0, 13.0), at(19.0, 13.0)],
                false,
                Color32::TRANSPARENT,
                st(1.4, green()),
            ));
            match icon {
                Icon::LeHoriz => line(&[(2.0, 10.0), (8.0, 10.0)], 1.4, ink()),
                Icon::LeX => line(&[(2.0, 4.5), (8.0, 10.0), (2.0, 15.5)], 1.4, ink()),
                _ => {}
            }
        }
        Icon::TeUpper | Icon::TeMean | Icon::TeBoth | Icon::TeHoriz => {
            p.rect_stroke(rr(1.0, 3.0, 18.0, 17.0), 0.5 * s, st(1.1, blue()), StrokeKind::Middle);
            line(&[(1.0, 6.0), (12.0, 10.0)], 1.4, red());
            line(&[(1.0, 14.0), (12.0, 11.0)], 1.4, green());
            match icon {
                Icon::TeUpper => line(&[(12.0, 10.0), (18.0, 12.2)], 1.4, ink()),
                Icon::TeMean => line(&[(12.0, 10.5), (18.0, 11.0)], 1.4, ink()),
                Icon::TeBoth => {
                    line(&[(12.0, 10.0), (18.0, 12.2)], 1.4, ink());
                    line(&[(12.0, 11.0), (18.0, 9.4)], 1.4, ink());
                }
                _ => line(&[(12.0, 10.5), (18.0, 10.5)], 1.4, ink()),
            }
        }
        Icon::Spline => {
            p.add(CubicBezierShape::from_points_stroke(
                [at(2.5, 16.0), at(6.0, 2.0), at(12.0, 18.0), at(17.5, 4.0)],
                false,
                Color32::TRANSPARENT,
                st(1.5, blue()),
            ));
            for (x, y) in [(2.5, 16.0), (8.5, 9.5), (17.5, 4.0)] {
                p.rect_filled(Rect::from_center_size(at(x, y), Vec2::splat(3.0 * s)), 0.5 * s, c(red()));
            }
        }
    }
}

// ---------------------------------------------------------------------------------------
// Modern icon set: monochrome line icons on a 20-unit grid (about 2 units of padding), one
// stroke weight, round caps and joins. Colour comes from the modern palette: `icon` for the
// outline, and one restrained coloured detail only where the colour is the meaning (upper
// and lower surface, alignment reference).
// ---------------------------------------------------------------------------------------

/// Drawing state of one modern icon: maps grid units to the screen, snaps straight strokes
/// to the pixel grid and knows the single stroke weight.
struct Pen<'a> {
    p: &'a Painter,
    o: Pos2,
    /// points per grid unit
    s: f32,
    /// stroke width in points (a whole number of pixels)
    w: f32,
    ppp: f32,
    /// true when the centre of a straight stroke belongs on a pixel centre, false when on
    /// a pixel edge. The tessellator draws a stroke as a solid core one pixel narrower than
    /// its width with a half-pixel fade on both sides, so it is the core that must cover
    /// whole pixels.
    odd: bool,
    /// `None` when enabled, else the one colour every stroke of a disabled icon takes
    off: Option<Color32>,
}

impl Pen<'_> {
    fn col(&self, c: Color32) -> Color32 {
        self.off.unwrap_or(c)
    }
    fn snap(&self, v: f32) -> f32 {
        let px = v * self.ppp;
        (if self.odd { (px - 0.5).round() + 0.5 } else { px.round() }) / self.ppp
    }
    /// Grid position, not snapped (control points, curve samples).
    fn raw(&self, x: f32, y: f32) -> Pos2 {
        Pos2::new(self.o.x + x * self.s, self.o.y + y * self.s)
    }
    /// Grid position snapped so that a horizontal or vertical stroke through it is crisp.
    fn pt(&self, x: f32, y: f32) -> Pos2 {
        let q = self.raw(x, y);
        Pos2::new(self.snap(q.x), self.snap(q.y))
    }
    fn dot_at(&self, c: Pos2, r: f32, col: Color32) {
        self.p.circle_filled(c, r, self.col(col));
    }
    /// Filled dot, radius in grid units.
    fn dot(&self, x: f32, y: f32, r: f32, col: Color32) {
        self.dot_at(self.raw(x, y), r * self.s, col);
    }
    /// Circle outline, radius in grid units.
    fn ring(&self, x: f32, y: f32, r: f32, col: Color32) {
        self.p.circle_stroke(self.raw(x, y), r * self.s, Stroke::new(self.w, self.col(col)));
    }
    /// Open path through screen points, with round caps.
    fn open(&self, pts: Vec<Pos2>, col: Color32) {
        if pts.len() < 2 {
            return;
        }
        self.dot_at(pts[0], self.w / 2.0, col);
        self.dot_at(pts[pts.len() - 1], self.w / 2.0, col);
        self.p.add(Shape::line(pts, Stroke::new(self.w, self.col(col))));
    }
    /// Closed path through screen points (smooth all the way round).
    fn closed(&self, pts: Vec<Pos2>, col: Color32) {
        self.p.add(Shape::closed_line(pts, Stroke::new(self.w, self.col(col))));
    }
    /// Straight line between two grid positions.
    fn seg(&self, a: (f32, f32), b: (f32, f32), col: Color32) {
        self.open(vec![self.pt(a.0, a.1), self.pt(b.0, b.1)], col);
    }
    /// Polyline or polygon through grid positions `(x, y, corner radius)`. A corner with
    /// radius 0 gets a round join, any other one is rounded off by that radius.
    fn poly(&self, v: &[(f32, f32, f32)], closed: bool, col: Color32) {
        let n = v.len();
        if n < 2 {
            return;
        }
        let pos: Vec<Pos2> = v.iter().map(|q| self.pt(q.0, q.1)).collect();
        // start a closed outline on a sharp corner if it has one
        let start = if closed { v.iter().position(|q| q.2 <= 0.0) } else { Some(0) };
        let first = start.unwrap_or(0);
        let count = if closed { n + 1 } else { n };
        let mut runs: Vec<Vec<Pos2>> = vec![Vec::new()];
        for k in 0..count {
            let i = (first + k) % n;
            let end = !closed && (k == 0 || k == n - 1);
            let wrap = closed && start.is_some() && (k == 0 || k == n);
            let r = v[i].2 * self.s;
            if end || wrap || r <= 0.0 {
                let run = runs.last_mut().unwrap();
                run.push(pos[i]);
                if !(end || wrap) {
                    runs.push(vec![pos[i]]);
                }
                continue;
            }
            if closed && start.is_none() && k == n {
                break;
            }
            let a = pos[(i + n - 1) % n];
            let b = pos[(i + 1) % n];
            let da = a - pos[i];
            let db = b - pos[i];
            let r = r.min(da.length() / 2.0).min(db.length() / 2.0);
            let p0 = pos[i] + da.normalized() * r;
            let p1 = pos[i] + db.normalized() * r;
            let run = runs.last_mut().unwrap();
            for j in 0..=8 {
                let t = j as f32 / 8.0;
                let u = 1.0 - t;
                run.push((p0.to_vec2() * (u * u) + pos[i].to_vec2() * (2.0 * u * t) + p1.to_vec2() * (t * t)).to_pos2());
            }
        }
        if closed && start.is_none() {
            self.closed(runs.remove(0), col);
        } else {
            for run in runs {
                self.open(run, col);
            }
        }
    }
    /// Polyline with round joins through grid positions.
    fn line(&self, v: &[(f32, f32)], col: Color32) {
        let q: Vec<(f32, f32, f32)> = v.iter().map(|a| (a.0, a.1, 0.0)).collect();
        self.poly(&q, false, col);
    }
    /// Rectangle outline with rounded corners.
    fn rrect(&self, x0: f32, y0: f32, x1: f32, y1: f32, r: f32, col: Color32) {
        self.poly(&[(x0, y0, r), (x1, y0, r), (x1, y1, r), (x0, y1, r)], true, col);
    }
    /// Samples of a cubic Bezier curve; the end points are snapped, the control points not.
    fn cubic(&self, a: (f32, f32), c1: (f32, f32), c2: (f32, f32), b: (f32, f32)) -> Vec<Pos2> {
        let (a, c1, c2, b) = (self.pt(a.0, a.1).to_vec2(), self.raw(c1.0, c1.1).to_vec2(), self.raw(c2.0, c2.1).to_vec2(), self.pt(b.0, b.1).to_vec2());
        (0..=28)
            .map(|j| {
                let t = j as f32 / 28.0;
                let u = 1.0 - t;
                (a * (u * u * u) + c1 * (3.0 * u * u * t) + c2 * (3.0 * u * t * t) + b * (t * t * t)).to_pos2()
            })
            .collect()
    }
    /// Samples of a circular arc, angles in degrees (0 = right, 90 = down).
    fn arc(&self, cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> Vec<Pos2> {
        (0..=32)
            .map(|j| {
                let a = (a0 + (a1 - a0) * j as f32 / 32.0).to_radians();
                self.raw(cx + r * a.cos(), cy + r * a.sin())
            })
            .collect()
    }
    /// Draws a sampled curve but leaves it out inside circles of radius `r` (grid units)
    /// around `holes`, so that node rings stay open.
    fn open_around(&self, pts: &[Pos2], holes: &[(f32, f32)], r: f32, col: Color32) {
        let centres: Vec<Pos2> = holes.iter().map(|h| self.raw(h.0, h.1)).collect();
        let mut run: Vec<Pos2> = Vec::new();
        for q in pts {
            if centres.iter().any(|c| c.distance(*q) < r * self.s) {
                self.open(std::mem::take(&mut run), col);
            } else {
                run.push(*q);
            }
        }
        self.open(run, col);
    }
    /// Closed profile outline: leading edge at `(x0, y)`, trailing edge at `(x1, y)`, `up`
    /// and `lo` set the bulge of the upper and lower surface.
    fn airfoil(&self, x0: f32, x1: f32, y: f32, up: f32, lo: f32, col: Color32) {
        let w = x1 - x0;
        let mut pts = self.cubic((x0, y), (x0, y - up * 1.3), (x0 + w * 0.45, y - up * 1.15), (x1, y));
        let low = self.cubic((x1, y), (x0 + w * 0.45, y + lo * 1.1), (x0, y + lo * 1.3), (x0, y));
        // the trailing edge is a sharp corner: two runs, round join
        self.open(low, col);
        pts.dedup();
        self.open(pts, col);
    }
}

/// Mix of two opaque colours (`t` = share of `b`).
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// The modern drawing of `icon` inside `rect` (see the notes above `Pen`).
fn paint_modern(p: &Painter, rect: Rect, icon: Icon, enabled: bool) {
    let pal = crate::theme::modern();
    let dark = crate::theme::is_dark();
    let s = rect.width() / 20.0;
    let ppp = p.pixels_per_point();
    let wpx = (1.5 * s * ppp).round().max(1.0);
    // disabled: the muted icon colour at reduced strength; kept opaque so that caps and
    // joins that overlap do not show
    let off = if enabled { None } else { Some(mix(pal.icon_muted, pal.surface, if dark { 0.3 } else { 0.25 })) };
    let g = Pen { p, o: rect.min, s, w: wpx / ppp, ppp, odd: wpx as i32 % 2 == 0, off };
    let ink = pal.icon;
    // accent that reads as a stroke on the surface of either variant
    let acc = if dark { pal.accent_hover } else { pal.accent };
    let (up, lo) = (pal.upper, pal.lower);
    match icon {
        Icon::New => {
            // sheet with a folded corner and a plus
            g.poly(&[(4.5, 2.0, 1.5), (11.5, 2.0, 0.0), (15.5, 6.0, 0.0), (15.5, 18.0, 1.5), (4.5, 18.0, 1.5)], true, ink);
            g.poly(&[(11.5, 2.0, 0.0), (11.5, 6.0, 0.8), (15.5, 6.0, 0.0)], false, ink);
            g.seg((10.0, 9.5), (10.0, 14.5), ink);
            g.seg((7.5, 12.0), (12.5, 12.0), ink);
        }
        Icon::Open => {
            // open folder: back with a tab, slanted front flap
            g.poly(
                &[(15.5, 9.0, 0.0), (15.5, 7.5, 1.2), (9.5, 7.5, 0.6), (7.75, 4.5, 0.6), (2.0, 4.5, 1.5), (2.0, 16.0, 1.5), (4.0, 16.0, 0.0)],
                false,
                ink,
            );
            g.poly(&[(4.0, 16.0, 0.6), (6.5, 9.0, 1.2), (18.0, 9.0, 1.2), (15.5, 16.0, 1.5)], true, ink);
        }
        Icon::Save => {
            // floppy disk
            g.poly(&[(3.0, 3.0, 1.5), (13.5, 3.0, 0.8), (17.0, 6.5, 0.8), (17.0, 17.0, 1.5), (3.0, 17.0, 1.5)], true, ink);
            g.poly(&[(6.5, 3.0, 0.0), (6.5, 7.0, 0.8), (12.0, 7.0, 0.0)], false, ink);
            g.poly(&[(6.0, 17.0, 0.0), (6.0, 11.5, 0.8), (14.0, 11.5, 0.8), (14.0, 17.0, 0.0)], false, ink);
        }
        Icon::Print => {
            // printer: sheet going in, body, sheet coming out
            g.poly(&[(6.0, 6.5, 0.0), (6.0, 2.5, 0.8), (14.0, 2.5, 0.8), (14.0, 6.5, 0.0)], false, ink);
            g.poly(&[(6.0, 14.0, 0.0), (2.5, 14.0, 1.5), (2.5, 6.5, 1.5), (17.5, 6.5, 1.5), (17.5, 14.0, 1.5), (14.0, 14.0, 0.0)], false, ink);
            g.rrect(6.0, 11.5, 14.0, 17.5, 0.8, ink);
        }
        Icon::About => {
            // info circle
            g.ring(10.0, 10.0, 8.0, ink);
            g.seg((10.0, 9.5), (10.0, 14.0), ink);
            g.dot(10.0, 6.25, 1.0, ink);
        }
        Icon::Help => {
            // question mark in a circle
            g.ring(10.0, 10.0, 8.0, ink);
            let mut hook = g.arc(10.0, 8.0, 2.5, 190.0, 400.0);
            let a = *hook.last().unwrap();
            let (c, b) = (g.raw(10.0, 10.4), g.raw(10.0, 11.75));
            for j in 1..=8 {
                let t = j as f32 / 8.0;
                let u = 1.0 - t;
                hook.push((a.to_vec2() * (u * u) + c.to_vec2() * (2.0 * u * t) + b.to_vec2() * (t * t)).to_pos2());
            }
            g.open(hook, ink);
            g.dot(10.0, 14.4, 1.0, ink);
        }
        Icon::LitCut => {
            // viewer: a screen on a stand that plays the cut
            g.rrect(2.0, 3.0, 18.0, 14.0, 1.5, ink);
            g.seg((10.0, 14.0), (10.0, 17.5), ink);
            g.seg((6.5, 17.5), (13.5, 17.5), ink);
            g.poly(&[(8.25, 6.0, 0.5), (12.5, 8.5, 0.5), (8.25, 11.0, 0.5)], true, ink);
        }
        Icon::AlignMode => {
            // alignment mode: cross hair with its centre point
            g.ring(10.0, 10.0, 5.5, ink);
            g.seg((10.0, 2.0), (10.0, 6.0), ink);
            g.seg((10.0, 14.0), (10.0, 18.0), ink);
            g.seg((2.0, 10.0), (6.0, 10.0), ink);
            g.seg((14.0, 10.0), (18.0, 10.0), ink);
            g.dot(10.0, 10.0, 1.0, ink);
        }
        Icon::NumOrig | Icon::NumCut => {
            // numbered points: solid for the original profile, open accent rings for the
            // computed one
            g.p.text(g.raw(10.0, 6.0), egui::Align2::CENTER_CENTER, "123", crate::theme::semibold(8.5 * s), g.col(ink));
            for (x, y) in [(4.0, 15.0), (10.0, 13.5), (16.0, 15.0)] {
                if icon == Icon::NumOrig {
                    g.dot(x, y, 1.9, ink);
                } else {
                    g.ring(x, y, 1.6, acc);
                }
            }
        }
        Icon::Superpose => {
            // the tip profile (accent) laid on the root profile
            g.airfoil(2.0, 18.0, 11.25, 5.8, 2.7, ink);
            g.airfoil(4.5, 12.5, 10.75, 2.5, 1.0, acc);
        }
        Icon::NoSweep => {
            // two profiles with their leading edges on one line
            g.seg((3.0, 2.0), (3.0, 18.0), acc);
            g.airfoil(5.5, 18.0, 7.0, 3.6, 1.4, ink);
            g.airfoil(5.5, 13.5, 14.5, 2.6, 1.1, ink);
        }
        Icon::Legend => {
            // profile with two lines of caption under it
            g.airfoil(3.0, 17.0, 7.0, 3.6, 1.4, ink);
            g.seg((3.0, 12.5), (17.0, 12.5), ink);
            g.seg((3.0, 16.5), (11.0, 16.5), ink);
        }
        Icon::ProfileWin => {
            g.rrect(2.0, 3.0, 18.0, 17.0, 1.5, ink);
            g.seg((2.0, 7.0), (18.0, 7.0), ink);
            g.airfoil(5.0, 15.0, 12.5, 2.6, 1.0, ink);
        }
        Icon::WingWin => {
            g.rrect(2.0, 3.0, 18.0, 17.0, 1.5, ink);
            g.seg((2.0, 7.0), (18.0, 7.0), ink);
            g.poly(&[(5.0, 9.5, 0.5), (15.0, 10.75, 0.5), (15.0, 13.0, 0.5), (5.0, 14.25, 0.5)], true, ink);
        }
        Icon::LeTop => {
            // the leading edge (accent) at the top of the wing, arrow pointing up to it
            g.seg((3.0, 3.5), (17.0, 3.5), acc);
            g.poly(&[(3.0, 7.5, 0.0), (3.0, 16.5, 1.5), (17.0, 16.5, 1.5), (17.0, 7.5, 0.0)], false, ink);
            g.seg((10.0, 13.5), (10.0, 7.5), ink);
            g.line(&[(7.5, 10.0), (10.0, 7.5), (12.5, 10.0)], ink);
        }
        Icon::FullWing => {
            // wing seen from above: one half drawn, the mirrored half dashed
            g.poly(&[(10.0, 6.0, 0.0), (2.5, 7.5, 1.0), (2.5, 12.5, 1.0), (10.0, 14.0, 0.0)], true, ink);
            g.seg((12.25, 6.45), (13.25, 6.65), ink);
            g.poly(&[(15.75, 7.15, 0.0), (17.5, 7.5, 1.0), (17.5, 8.75, 0.0)], false, ink);
            g.poly(&[(17.5, 11.25, 0.0), (17.5, 12.5, 1.0), (15.75, 12.85, 0.0)], false, ink);
            g.seg((13.25, 13.35), (12.25, 13.55), ink);
        }
        Icon::AlignUpper | Icon::AlignLower | Icon::AlignMiddle => {
            // two sections of unequal thickness against the reference line
            let (x0, x1, x2, x3) = (4.75, 8.25, 11.75, 15.25);
            match icon {
                Icon::AlignUpper => {
                    g.seg((2.0, 3.5), (18.0, 3.5), up);
                    g.rrect(x0, 6.5, x1, 16.5, 1.0, ink);
                    g.rrect(x2, 6.5, x3, 12.0, 1.0, ink);
                }
                Icon::AlignLower => {
                    g.seg((2.0, 16.5), (18.0, 16.5), lo);
                    g.rrect(x0, 3.5, x1, 13.5, 1.0, ink);
                    g.rrect(x2, 8.0, x3, 13.5, 1.0, ink);
                }
                _ => {
                    // the line shows only outside the sections
                    g.seg((1.5, 10.0), (3.0, 10.0), acc);
                    g.seg((17.0, 10.0), (18.5, 10.0), acc);
                    g.dot(10.0, 10.0, 0.7, acc);
                    g.rrect(x0, 4.5, x1, 15.5, 1.0, ink);
                    g.rrect(x2, 7.0, x3, 13.0, 1.0, ink);
                }
            }
        }
        Icon::AddPanel | Icon::DelPanel => {
            // a wing panel with a plus / a cross beside it
            g.poly(&[(2.5, 3.5, 1.0), (9.5, 5.0, 1.0), (9.5, 15.0, 1.0), (2.5, 16.5, 1.0)], true, ink);
            if icon == Icon::AddPanel {
                g.seg((11.75, 10.0), (17.75, 10.0), ink);
                g.seg((14.75, 7.0), (14.75, 13.0), ink);
            } else {
                g.seg((12.5, 7.75), (17.0, 12.25), ink);
                g.seg((17.0, 7.75), (12.5, 12.25), ink);
            }
        }
        Icon::AlignPanels => {
            // two panels that share one section (accent): tip of n = root of n+1
            g.poly(&[(2.5, 4.0, 1.0), (10.0, 5.0, 0.0), (17.5, 7.0, 1.0), (17.5, 13.0, 1.0), (10.0, 15.0, 0.0), (2.5, 16.0, 1.0)], true, ink);
            g.seg((10.0, 5.0), (10.0, 15.0), acc);
        }
        Icon::LeNone | Icon::LeHoriz | Icon::LeX => {
            // face of the foam block on the left, nose of the profile, the cut between them
            g.seg((3.0, 4.0), (3.0, 16.0), ink);
            match icon {
                Icon::LeHoriz => g.seg((3.0, 10.0), (9.0, 10.0), ink),
                Icon::LeX => {
                    g.seg((3.0, 5.5), (9.0, 10.0), ink);
                    g.seg((3.0, 14.5), (9.0, 10.0), ink);
                }
                _ => {}
            }
            g.open(g.cubic((17.5, 5.5), (11.5, 5.5), (9.0, 7.5), (9.0, 10.0)), up);
            g.open(g.cubic((9.0, 10.0), (9.0, 12.0), (11.5, 13.5), (17.5, 13.5)), lo);
        }
        Icon::TeUpper | Icon::TeMean | Icon::TeBoth | Icon::TeHoriz => {
            // tail of the profile, face of the foam block on the right, the cut between them
            g.seg((17.5, 4.0), (17.5, 16.0), ink);
            match icon {
                Icon::TeUpper => g.seg((11.0, 10.0), (17.5, 14.2), ink),
                Icon::TeMean => g.seg((2.5, 8.25), (17.5, 11.35), ink),
                Icon::TeBoth => {
                    g.seg((11.0, 10.0), (17.5, 14.2), ink);
                    g.seg((11.0, 10.0), (17.5, 8.45), ink);
                }
                _ => g.seg((11.0, 10.0), (17.5, 10.0), ink),
            }
            g.seg((2.5, 4.5), (11.0, 10.0), up);
            g.seg((2.5, 12.0), (11.0, 10.0), lo);
        }
        Icon::Spline => {
            // smooth curve between two nodes
            let curve = g.cubic((4.0, 15.75), (6.5, 3.5), (13.5, 16.5), (16.0, 4.25));
            let nodes = [(4.0, 15.75), (16.0, 4.25)];
            g.open_around(&curve, &nodes, 1.9, ink);
            for (x, y) in nodes {
                g.ring(x, y, 1.9, ink);
            }
        }
    }
}

/// The application's own window icon: a foam block crossed by a hot wire over an airfoil.
pub fn window_icon() -> egui::IconData {
    // A "hot wing": a wing profile glazed like a chicken wing, with a bone at the trailing edge,
    // crossed by the glowing hot wire. Drawn from distances so the edges are smooth at every size.
    const N: usize = 256;
    const SS: usize = 2;
    let chord = 0.56f32;
    let (sin, cos) = 7.0f32.to_radians().sin_cos();
    // profile outline in tile units (0..1, y down), leading edge on the left
    let side = |upper: bool| -> Vec<(f32, f32)> {
        (0..=48)
            .map(|i| {
                let b = i as f32 / 48.0 * std::f32::consts::PI;
                let t = 0.5 * (1.0 - b.cos());
                let yt = 0.34 / 0.2 * (0.2969 * t.sqrt() - 0.126 * t - 0.3516 * t * t + 0.2843 * t.powi(3) - 0.1036 * t.powi(4));
                let (m, p) = (0.05, 0.4);
                let yc = if t < p { m / (p * p) * (2.0 * p * t - t * t) } else { m / ((1.0 - p) * (1.0 - p)) * (1.0 - 2.0 * p + 2.0 * p * t - t * t) };
                let (x, y) = ((t - 0.5) * chord, -(yc + if upper { yt } else { -yt }) * chord);
                (0.44 + x * cos - y * sin, 0.53 + x * sin + y * cos)
            })
            .collect()
    };
    let (up, lo) = (side(true), side(false));
    let dist = |line: &[(f32, f32)], px: f32, py: f32| -> f32 {
        line.windows(2)
            .map(|w| {
                let (ax, ay, bx, by) = (w[0].0, w[0].1, w[1].0, w[1].1);
                let (dx, dy) = (bx - ax, by - ay);
                let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy).max(1e-12)).clamp(0.0, 1.0);
                ((px - ax - t * dx).powi(2) + (py - ay - t * dy).powi(2)).sqrt()
            })
            .fold(f32::MAX, f32::min)
    };
    // closed outline for the inside test
    let poly: Vec<(f32, f32)> = up.iter().copied().chain(lo.iter().rev().copied()).collect();
    let inside = |px: f32, py: f32| -> bool {
        let mut c = false;
        let mut j = poly.len() - 1;
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[j]);
            if (a.1 > py) != (b.1 > py) && px < (b.0 - a.0) * (py - a.1) / (b.1 - a.1) + a.0 {
                c = !c;
            }
            j = i;
        }
        c
    };
    let mix = |a: [f32; 3], b: [f32; 3], k: f32| [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k];
    let edge = 1.5 / N as f32; // soft edge width
    let cover = |d: f32, w: f32| ((w - d) / edge + 0.5).clamp(0.0, 1.0);
    let (wire_x, wire_top, wire_bottom) = (0.665f32, 0.17f32, 0.83f32);
    let mut rgba = vec![0u8; N * N * 4];
    for py in 0..N {
        for px in 0..N {
            let (mut acc, mut alpha) = ([0.0f32; 3], 0.0f32);
            for sy in 0..SS {
                for sx in 0..SS {
                    let x = (px as f32 + (sx as f32 + 0.5) / SS as f32) / N as f32;
                    let y = (py as f32 + (sy as f32 + 0.5) / SS as f32) / N as f32;
                    // rounded tile with a small margin, as system icons have
                    let (hx, hy) = ((x - 0.5).abs() - 0.41 + 0.19, (y - 0.5).abs() - 0.41 + 0.19);
                    let d = (hx.max(0.0).powi(2) + hy.max(0.0).powi(2)).sqrt() + hx.max(hy).min(0.0) - 0.19;
                    let a = (0.5 - d / edge).clamp(0.0, 1.0);
                    if a <= 0.0 {
                        continue;
                    }
                    let mut c = mix([64.0, 34.0, 44.0], [22.0, 14.0, 26.0], ((x + 2.0 * y) / 3.0 - 0.1).clamp(0.0, 1.0) * 1.15);
                    // bone at the trailing edge: a stick and two knobs
                    let te = up[up.len() - 1];
                    let (ax, ay, bx, by) = (te.0 - 0.05 * cos, te.1 - 0.05 * sin, te.0 + 0.10 * cos, te.1 + 0.10 * sin);
                    let t = (((x - ax) * (bx - ax) + (y - ay) * (by - ay)) / ((bx - ax).powi(2) + (by - ay).powi(2))).clamp(0.0, 1.0);
                    let stick = ((x - ax - t * (bx - ax)).powi(2) + (y - ay - t * (by - ay)).powi(2)).sqrt() - 0.021;
                    let knob = |k: f32| ((x - bx + k * sin).powi(2) + (y - by - k * cos).powi(2)).sqrt() - 0.033;
                    let bone = stick.min(knob(0.026)).min(knob(-0.026));
                    c = mix(c, mix([255.0, 246.0, 226.0], [226.0, 206.0, 176.0], ((y - by) / 0.05 + 0.5).clamp(0.0, 1.0)), cover(bone, 0.0));
                    // the wing: glaze from orange to deep red, a highlight under the upper surface
                    if (0.10..0.80).contains(&x) && (0.28..0.78).contains(&y) {
                        let (du, dl) = (dist(&up, x, y), dist(&lo, x, y));
                        let edge_d = du.min(dl);
                        let a = if inside(x, y) { (edge_d / edge + 0.5).clamp(0.0, 1.0) } else { (0.5 - edge_d / edge).clamp(0.0, 1.0) };
                        let mut g = mix([255.0, 176.0, 64.0], [206.0, 44.0, 34.0], (du / (du + dl).max(1e-6)).powf(0.8));
                        g = mix(g, [255.0, 236.0, 170.0], 0.55 * (-((du - 0.045) / 0.016).powi(2)).exp() * (1.0 - ((x - 0.34) / 0.2).powi(2)).clamp(0.0, 1.0));
                        c = mix(c, g, a);
                        // upper surface red, lower surface green, as in the drawings
                        c = mix(c, [52.0, 200.0, 110.0], cover(dl, 0.014));
                        c = mix(c, [226.0, 38.0, 52.0], cover(du, 0.014));
                    }
                    // hot wire: glow, core, the two supports
                    let wy = y.clamp(wire_top, wire_bottom);
                    let wd = ((x - wire_x).powi(2) + (y - wy).powi(2)).sqrt();
                    c = mix(c, [255.0, 150.0, 30.0], 0.55 * (-(wd / 0.045).powi(2)).exp());
                    c = mix(c, [255.0, 214.0, 120.0], cover(wd, 0.013));
                    let sd = ((x - wire_x).powi(2) + (y - wire_top).powi(2)).sqrt().min(((x - wire_x).powi(2) + (y - wire_bottom).powi(2)).sqrt());
                    c = mix(c, [255.0, 236.0, 190.0], cover(sd, 0.030));
                    for k in 0..3 {
                        acc[k] += c[k] * a;
                    }
                    alpha += a;
                }
            }
            if alpha > 0.0 {
                let i = (py * N + px) * 4;
                for k in 0..3 {
                    rgba[i + k] = (acc[k] / alpha).round().clamp(0.0, 255.0) as u8;
                }
                rgba[i + 3] = (alpha / (SS * SS) as f32 * 255.0).round() as u8;
            }
        }
    }
    egui::IconData { rgba, width: N as u32, height: N as u32 }
}
