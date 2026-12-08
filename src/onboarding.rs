//! First start: a welcome card, then a short tour of the window that points at its parts.
//! Both can be skipped, and the tour can be started again from Help / Show me around.
//!
//! The tour does not change the window it explains. It draws on top of it: the part in
//! question stays clear, the rest is dimmed, and a note beside it says what it is for.

use crate::app::HotWingApp;
use crate::i18n::{tr, trd};

/// A part of the main window that a tour step points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Anchor {
    /// the menu bar
    Menus,
    /// the tool bar with the project buttons
    ToolBar,
    /// the bar with the panel and edge buttons
    PanelBar,
    /// the wing drawing
    Wing,
    /// the profile drawing
    Profile,
    /// the wing and the profile drawings together
    Drawings,
    /// the Classic / Modern switch
    Switch,
    /// nothing: the note stands in the middle of the window
    None,
}

/// One step of the tour: where it points, its title and its text (English; shown through `tr`).
pub struct Step {
    pub anchor: Anchor,
    pub title: &'static str,
    pub text: &'static str,
}

pub const STEPS: &[Step] = &[
    Step { anchor: Anchor::Menus, title: "Menus", text: "Every command is here. File opens and saves projects, Project sets up the wing and its panels, Cut makes the cut files, HotWing holds the machine tables and the foams." },
    Step { anchor: Anchor::ToolBar, title: "Tool bar", text: "The commands you use most, as buttons: new, open, save, the virtual cut, the zoom and what the drawings show." },
    Step { anchor: Anchor::PanelBar, title: "Panels and edges", text: "A wing is made of panels. Add or remove panels here, and choose how the leading edge and the trailing edge are cut." },
    Step { anchor: Anchor::Wing, title: "Wing", text: "The whole wing, from above and from the front. Click a panel to select it, double-click to change its size." },
    Step { anchor: Anchor::Profile, title: "Profile", text: "The root and tip profiles of the selected panel inside the foam block. The upper surface is red, the lower surface is green." },
    Step { anchor: Anchor::Drawings, title: "Moving around", text: "Turn the mouse wheel to zoom, drag with the middle button to move, double-click the middle button to see the whole drawing." },
    Step { anchor: Anchor::Menus, title: "Cutting", text: "When the wing is ready, open Cut / Panel cut. Choose the foam, watch the virtual cut, then save a .cut script or G-code for your machine." },
    Step { anchor: Anchor::Switch, title: "Look and language", text: "Switch between the classic and the modern look here. The language is under View / Language." },
    Step { anchor: Anchor::None, title: "Before the first cut", text: "Enter your machine in HotWing / Table configuration and your foam in HotWing / Foam management. Then you are ready." },
];

/// Texts of the welcome card and of the tour buttons (English; shown through `tr` / `trd`).
pub const WELCOME_TITLE: &str = "Welcome to HotWing";
pub const WELCOME_TEXT: &str = "Design a wing, check the cut on the screen, then cut it from foam with your hot-wire machine.";
pub const WELCOME_AGAIN: &str = "You can start the tour again from Help.";
pub const SHOW_ME_AROUND: &str = "Show me around";
pub const SKIP: &str = "Skip";
pub const BACK: &str = "Back";
pub const NEXT: &str = "Next";
pub const DONE: &str = "Done";
pub const LANGUAGE: &str = "Language";
/// `{}` and `{}`: the number of the step and the number of steps.
pub const STEP_OF: &str = "Step {} of {}";

/// Where the first-start guide is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Stage {
    /// not shown
    #[default]
    Off,
    /// the welcome card
    Welcome,
    /// the tour, at this step of `STEPS`
    Tour(usize),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Onboarding {
    pub stage: Stage,
}

/// Remember where a part of the window is, for the tour. Called by the code that draws the part.
pub fn mark(ctx: &egui::Context, anchor: Anchor, rect: egui::Rect) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(("onboarding_anchor", anchor)), (rect, pass)));
}

/// Where a part of the window was drawn in the last frame; `None` when it is not shown.
pub fn anchor_rect(ctx: &egui::Context, anchor: Anchor) -> Option<egui::Rect> {
    let panel = |name: &str| egui::containers::panel::PanelState::load(ctx, egui::Id::new(name)).map(|s| s.rect);
    // a mark counts only when the part was drawn in this frame or the one before (a drawing
    // that is not shown any more keeps its old mark)
    let now = ctx.cumulative_pass_nr();
    let marked = |a: Anchor| {
        ctx.data(|d| d.get_temp::<(egui::Rect, u64)>(egui::Id::new(("onboarding_anchor", a))))
            .and_then(|(r, pass)| (pass + 1 >= now).then_some(r))
    };
    match anchor {
        Anchor::Menus => panel("menu"),
        Anchor::ToolBar => panel("toolbar"),
        Anchor::PanelBar => panel("bars2"),
        Anchor::Drawings => match (marked(Anchor::Wing), marked(Anchor::Profile)) {
            (Some(a), Some(b)) => Some(a.union(b)),
            (a, b) => a.or(b),
        },
        Anchor::None => None,
        a => marked(a),
    }
}

impl Onboarding {
    /// Start with the welcome card (first start) or straight with the tour (Help menu).
    pub fn start(&mut self, welcome: bool) {
        self.stage = if welcome { Stage::Welcome } else { Stage::Tour(0) };
    }

    pub fn is_open(&self) -> bool {
        self.stage != Stage::Off
    }
}

/// Draw the welcome card or the current tour step over the window. Called last in a frame.
/// Ends the guide, and remembers in the settings that it was seen, when the user skips or
/// finishes it.
///
/// Layers: a blocker at `Order::Foreground` (above the window and its dialogs) takes every
/// pointer event and paints the dimming; the card or note sits at `Order::Tooltip`, above
/// the blocker. Nothing is drawn while the guide is off.
pub fn show(app: &mut HotWingApp, ctx: &egui::Context) {
    let stage = app.onboarding.stage;
    if stage == Stage::Off {
        return;
    }
    let look = Look::current();
    let next = match stage {
        Stage::Welcome => {
            block_and_dim(ctx, None, &look);
            welcome(app, ctx, &look)
        }
        Stage::Tour(i) => {
            let i = i.min(STEPS.len() - 1);
            let hole = target(app, ctx, STEPS[i].anchor).map(|r| r.expand(PAD).intersect(ctx.screen_rect())).filter(|r| r.is_positive());
            block_and_dim(ctx, hole, &look);
            callout(ctx, i, hole, &look)
        }
        Stage::Off => None,
    };
    let next = next.or_else(|| keys(ctx, stage));
    if let Some(next) = next {
        set_stage(app, next);
    }
}

/// Width of the tour note, in points.
const CALLOUT_W: f32 = 340.0;
/// Width of the welcome card, in points.
const WELCOME_W: f32 = 480.0;
/// Space between the lit part and the note.
const GAP: f32 = 14.0;
/// Least space between the note and the edge of the window.
const EDGE: f32 = 12.0;
/// The lit area is this much larger than the part on each side.
const PAD: f32 = 6.0;
/// Accent of the classic look (the one of the Classic / Modern switch).
const CLASSIC_ACCENT: egui::Color32 = egui::Color32::from_rgb(60, 110, 200);

/// Colours and frames of the guide in the current look.
struct Look {
    modern: bool,
    dim: egui::Color32,
    accent: egui::Color32,
    text: egui::Color32,
    muted: egui::Color32,
}

impl Look {
    fn current() -> Self {
        if crate::theme::is_modern() {
            let p = crate::theme::modern();
            let dark = crate::theme::dark_variant();
            // stronger than the dialog scrim, so the lit part stands out
            let dim = if dark { egui::Color32::from_black_alpha(165) } else { egui::Color32::from_rgba_unmultiplied(p.text.r(), p.text.g(), p.text.b(), 92) };
            Look { modern: true, dim, accent: crate::theme::accent_ink(), text: p.text, muted: p.text_muted }
        } else {
            Look { modern: false, dim: egui::Color32::from_black_alpha(110), accent: CLASSIC_ACCENT, text: egui::Color32::from_rgb(30, 40, 70), muted: egui::Color32::from_rgb(105, 112, 126) }
        }
    }

    /// The card around the welcome text and the tour notes.
    fn card(&self, ctx: &egui::Context, margin: i8) -> egui::Frame {
        if self.modern {
            crate::theme::sheet_frame(&ctx.style()).inner_margin(egui::Margin::same(margin))
        } else {
            egui::Frame::window(&ctx.style()).corner_radius(egui::CornerRadius::same(8)).inner_margin(egui::Margin::same(margin))
        }
    }

    /// The main button of the card.
    fn primary(&self, text: &str) -> egui::Button<'static> {
        if self.modern {
            crate::theme::primary_button(text.to_string())
        } else {
            egui::Button::new(egui::RichText::new(text.to_string()).color(egui::Color32::WHITE)).fill(CLASSIC_ACCENT).stroke(egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(40, 85, 170)))
        }
    }

    fn title(&self, text: &str, size: f32) -> egui::RichText {
        let t = egui::RichText::new(text.to_string()).color(self.text);
        if self.modern {
            let t = t.font(crate::theme::semibold(size));
            if crate::theme::has_semibold() {
                t
            } else {
                t.strong()
            }
        } else {
            t.size(size).strong()
        }
    }

    fn section(&self, ui: &mut egui::Ui, text: &str) {
        if self.modern {
            crate::theme::section_label(ui, text);
        } else {
            ui.label(egui::RichText::new(text).strong().color(self.text));
        }
    }

    fn corner(&self) -> f32 {
        if self.modern {
            6.0
        } else {
            3.0
        }
    }
}

/// Where the part of a step is, or `None` when it is not on the screen: the tool bars are
/// asked from the settings too, since a hidden panel keeps its last place in egui's memory.
fn target(app: &HotWingApp, ctx: &egui::Context, anchor: Anchor) -> Option<egui::Rect> {
    let shown = match anchor {
        Anchor::ToolBar => app.show_toolbar,
        Anchor::PanelBar => app.show_panel_bar,
        _ => true,
    };
    shown.then(|| anchor_rect(ctx, anchor)).flatten()
}

/// Takes every pointer event over the window and dims it, except `hole` (the lit part),
/// which gets an accent outline.
fn block_and_dim(ctx: &egui::Context, hole: Option<egui::Rect>, look: &Look) {
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("onboarding_block")).order(egui::Order::Foreground).fixed_pos(screen.min).constrain(false).show(ctx, |ui| {
        ui.set_clip_rect(screen);
        let _ = ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
        let painter = ui.painter();
        let Some(h) = hole else {
            painter.rect_filled(screen, 0.0, look.dim);
            return;
        };
        for r in spotlight(screen, h) {
            painter.rect_filled(r, 0.0, look.dim);
        }
        let r = look.corner();
        painter.rect_stroke(h, r, egui::Stroke::new(2.0_f32, look.accent), egui::StrokeKind::Inside);
        painter.rect_stroke(h, r, egui::Stroke::new(4.0_f32, look.accent.gamma_multiply(0.35)), egui::StrokeKind::Outside);
    });
}

/// The four rectangles of `screen` around `hole` (above, below, left, right of it).
fn spotlight(screen: egui::Rect, hole: egui::Rect) -> [egui::Rect; 4] {
    use egui::{pos2, Rect};
    [
        Rect::from_min_max(screen.min, pos2(screen.max.x, hole.min.y)),
        Rect::from_min_max(pos2(screen.min.x, hole.max.y), screen.max),
        Rect::from_min_max(pos2(screen.min.x, hole.min.y), pos2(hole.min.x, hole.max.y)),
        Rect::from_min_max(pos2(hole.max.x, hole.min.y), pos2(screen.max.x, hole.max.y)),
    ]
}

/// Where the tour note of `size` goes for the lit part `target` (`None`: in the middle).
/// In this order, the first place that is inside the window and leaves the part clear:
/// below it, above it, right of it, left of it. A part too large for that (a drawing) gets
/// the note inside, in its lower right corner. The note never leaves the window.
fn place_callout(screen: egui::Rect, target: Option<egui::Rect>, size: egui::Vec2) -> egui::Rect {
    use egui::{pos2, Rect};
    let bounds = screen.shrink(EDGE);
    let clamp = |min: egui::Pos2| {
        let x = min.x.min(bounds.right() - size.x).max(bounds.left());
        let y = min.y.min(bounds.bottom() - size.y).max(bounds.top());
        Rect::from_min_size(pos2(x, y), size)
    };
    let centred = clamp(screen.center() - size / 2.0);
    let Some(t) = target.map(|t| t.intersect(screen)).filter(|t| t.is_positive()) else {
        return centred;
    };
    // under a long bar the note starts at its left end, where its first buttons are
    let x = if t.width() > 2.0 * size.x { t.left() + GAP } else { t.center().x - size.x / 2.0 };
    let candidates = [
        clamp(pos2(x, t.bottom() + GAP)),
        clamp(pos2(x, t.top() - GAP - size.y)),
        clamp(pos2(t.right() + GAP, t.top())),
        clamp(pos2(t.left() - GAP - size.x, t.top())),
    ];
    if let Some(r) = candidates.into_iter().find(|r| bounds.contains_rect(*r) && !r.intersects(t)) {
        return r;
    }
    let inner = t.shrink(GAP);
    if inner.width() >= size.x && inner.height() >= size.y {
        return clamp(inner.right_bottom() - size);
    }
    centred
}

/// The note of tour step `i` next to the lit part `hole`. Returns the stage a button asks for.
fn callout(ctx: &egui::Context, i: usize, hole: Option<egui::Rect>, look: &Look) -> Option<Stage> {
    let step = &STEPS[i];
    let last = i + 1 >= STEPS.len();
    // one area per step: a new one is measured in an invisible first frame, so the note is
    // placed with its real size from the first frame it shows
    let id = egui::Id::new(("onboarding_callout", i));
    let size = egui::AreaState::load(ctx, id).and_then(|s| s.size).unwrap_or(egui::vec2(CALLOUT_W, 180.0));
    let rect = place_callout(ctx.screen_rect(), hole, size);
    let mut next = None;
    egui::Area::new(id).order(egui::Order::Tooltip).fixed_pos(rect.min).constrain(false).show(ctx, |ui| {
        let margin = 16;
        look.card(ctx, margin).show(ui, |ui| {
            ui.set_width(CALLOUT_W - 2.0 * (margin as f32 + 1.0));
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(egui::RichText::new(trd(&format!("Step {} of {}", i + 1, STEPS.len()))).size(11.5).color(look.accent));
            ui.add(egui::Label::new(look.title(tr(step.title), 17.0)).wrap());
            ui.add(egui::Label::new(egui::RichText::new(tr(step.text)).color(look.text)).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if !last && ui.button(tr(SKIP)).clicked() {
                    next = Some(Stage::Off);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(look.primary(tr(if last { DONE } else { NEXT }))).clicked() {
                        next = Some(if last { Stage::Off } else { Stage::Tour(i + 1) });
                    }
                    if i > 0 && ui.button(tr(BACK)).clicked() {
                        next = Some(Stage::Tour(i - 1));
                    }
                });
            });
        });
    });
    next
}

/// The program icon as a texture, made once.
fn icon_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::new("onboarding_icon");
    if let Some(t) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return t;
    }
    let icon = crate::icons::window_icon();
    let image = egui::ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
    let t = ctx.load_texture("onboarding_icon", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// The welcome card: icon, greeting, language and look, and the way into the tour.
fn welcome(app: &mut HotWingApp, ctx: &egui::Context, look: &Look) -> Option<Stage> {
    let mut next = None;
    let icon = icon_texture(ctx);
    egui::Area::new(egui::Id::new("onboarding_welcome")).order(egui::Order::Tooltip).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).show(ctx, |ui| {
        let margin = 24;
        look.card(ctx, margin).show(ui, |ui| {
            let w = WELCOME_W - 2.0 * (margin as f32 + 1.0);
            ui.set_width(w);
            ui.vertical_centered(|ui| {
                ui.add(egui::Image::new(egui::load::SizedTexture::new(icon.id(), [72.0, 72.0])));
                ui.add_space(6.0);
                ui.add(egui::Label::new(look.title(tr(WELCOME_TITLE), 22.0)).wrap());
                ui.add_space(2.0);
                ui.add(egui::Label::new(egui::RichText::new(tr(WELCOME_TEXT)).color(look.muted)).wrap());
            });
            ui.add_space(18.0);
            let sp = 6.0;
            let h = if look.modern { 28.0 } else { 24.0 };
            // language: four in a row
            look.section(ui, tr(LANGUAGE));
            let cell = (w - 3.0 * sp) / 4.0;
            for row in crate::i18n::Lang::ALL.chunks(4) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = sp;
                    for &l in row {
                        let b = egui::Button::new(l.name()).selected(app.settings.language == l).corner_radius(ui.visuals().widgets.inactive.corner_radius);
                        if ui.add_sized([cell, h], b).clicked() && app.settings.language != l {
                            app.settings.language = l;
                            crate::i18n::set_lang(l);
                            if app.screenshot.is_none() {
                                let _ = app.settings.save();
                            }
                        }
                    }
                });
            }
            ui.add_space(10.0);
            look.section(ui, tr("Interface"));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = sp;
                let half = (w - sp) / 2.0;
                use crate::theme::UiMode;
                for (m, name) in [(UiMode::Classic, tr("Classic")), (UiMode::Modern, tr("Modern"))] {
                    let b = egui::Button::new(name).selected(crate::theme::mode() == m).corner_radius(ui.visuals().widgets.inactive.corner_radius);
                    if ui.add_sized([half, h], b).clicked() && crate::theme::mode() != m {
                        app.set_ui_mode(ctx, m);
                    }
                }
            });
            // the theme belongs to the Modern interface only
            if crate::theme::is_modern() {
                ui.add_space(10.0);
                look.section(ui, tr("Theme"));
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = sp;
                    let half = (w - sp) / 2.0;
                    for (dark, name) in [(true, tr("Dark")), (false, tr("Light"))] {
                        let b = egui::Button::new(name).selected(app.settings.modern_dark == dark).corner_radius(ui.visuals().widgets.inactive.corner_radius);
                        if ui.add_sized([half, h], b).clicked() && app.settings.modern_dark != dark {
                            app.set_ui_dark(ctx, dark);
                        }
                    }
                });
            }
            ui.add_space(20.0);
            // The main action in the middle, the way out below it and smaller.
            ui.vertical_centered(|ui| {
                if ui.add(look.primary(tr(SHOW_ME_AROUND)).min_size(egui::vec2(0.0, h))).clicked() {
                    next = Some(Stage::Tour(0));
                }
                ui.add_space(6.0);
                let skip = egui::Button::new(egui::RichText::new(tr(SKIP)).size(12.0).color(look.muted)).frame(false);
                if ui.add(skip).clicked() {
                    next = Some(Stage::Off);
                }
            });
            ui.add_space(10.0);
            ui.vertical_centered(|ui| {
                ui.add(egui::Label::new(egui::RichText::new(tr(WELCOME_AGAIN)).size(11.5).color(look.muted)).wrap());
            });
        });
    });
    next
}

/// Esc skips; Right or Enter goes on (or finishes); Left goes back.
fn keys(ctx: &egui::Context, stage: Stage) -> Option<Stage> {
    use egui::{Key, Modifiers};
    let key = |k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k));
    if key(Key::Escape) {
        return Some(Stage::Off);
    }
    let forward = key(Key::ArrowRight) | key(Key::Enter);
    let back = key(Key::ArrowLeft);
    match stage {
        Stage::Welcome if forward => Some(Stage::Tour(0)),
        Stage::Tour(i) if forward => Some(if i + 1 >= STEPS.len() { Stage::Off } else { Stage::Tour(i + 1) }),
        Stage::Tour(i) if back && i > 0 => Some(Stage::Tour(i - 1)),
        _ => None,
    }
}

/// Move to another stage; leaving the guide is remembered in the settings.
pub fn set_stage(app: &mut HotWingApp, next: Stage) {
    if next == app.onboarding.stage {
        return;
    }
    app.onboarding.stage = next;
    if next == Stage::Off && !app.settings.onboarding_done {
        app.settings.onboarding_done = true;
        // a picture of the window is taken with default settings: nothing to keep
        if app.screenshot.is_none() {
            let _ = app.settings.save();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2, Rect};

    const SIZE: egui::Vec2 = egui::Vec2 { x: CALLOUT_W, y: 190.0 };

    fn screen() -> Rect {
        Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 800.0))
    }

    #[test]
    fn callout_below_a_top_bar() {
        let bar = Rect::from_min_max(pos2(0.0, 0.0), pos2(1200.0, 26.0));
        let r = place_callout(screen(), Some(bar), SIZE);
        assert!(screen().contains_rect(r), "{r:?}");
        assert!(!r.intersects(bar), "{r:?} covers the bar");
        assert!(r.top() > bar.bottom());
    }

    #[test]
    fn callout_beside_a_part_in_the_middle() {
        let part = Rect::from_min_size(pos2(500.0, 350.0), vec2(200.0, 100.0));
        let r = place_callout(screen(), Some(part), SIZE);
        assert!(screen().contains_rect(r), "{r:?}");
        assert!(!r.intersects(part), "{r:?} covers the part");
    }

    #[test]
    fn callout_at_the_right_edge_stays_inside() {
        let switch = Rect::from_min_max(pos2(1100.0, 2.0), pos2(1198.0, 22.0));
        let r = place_callout(screen(), Some(switch), SIZE);
        assert!(screen().shrink(EDGE - 0.01).contains_rect(r), "{r:?}");
        assert!(!r.intersects(switch));
    }

    #[test]
    fn callout_inside_a_large_pane_and_centred_without_part() {
        let pane = Rect::from_min_max(pos2(0.0, 80.0), pos2(1200.0, 780.0));
        let r = place_callout(screen(), Some(pane), SIZE);
        assert!(pane.contains_rect(r) && screen().contains_rect(r), "{r:?}");
        let c = place_callout(screen(), None, SIZE);
        assert!(screen().contains_rect(c));
        assert!((c.center() - screen().center()).length() < 1.0);
    }

    #[test]
    fn callout_larger_than_the_window_starts_at_its_corner() {
        let small = Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 150.0));
        let r = place_callout(small, None, SIZE);
        assert_eq!(r.min, pos2(EDGE, EDGE));
    }

    #[test]
    fn spotlight_leaves_only_the_hole_clear() {
        let hole = Rect::from_min_size(pos2(100.0, 50.0), vec2(300.0, 40.0));
        let parts = spotlight(screen(), hole);
        let area: f32 = parts.iter().map(|r| r.area()).sum();
        assert!((area + hole.area() - screen().area()).abs() < 0.5);
        assert!(parts.iter().all(|r| !r.intersects(hole.shrink(0.5))));
    }

    #[test]
    fn nine_steps_and_the_last_in_the_middle() {
        assert_eq!(STEPS.len(), 9);
        assert!(STEPS.iter().any(|s| s.anchor == Anchor::None));
    }
}
