//! Interface look: "Classic" (the look of the original program, unchanged) or "Modern".
//!
//! How to use it from other files:
//! * Classic code paths stay as they are, with their literal colours and sizes.
//! * Modern code goes in a branch or a function of its own: `if theme::is_modern() { ... }`.
//! * Modern code takes every colour and radius from `theme::modern()` (the tokens below)
//!   and builds on the helpers at the end of this file.
//! * `apply` sets the whole egui style, so plain egui widgets (buttons, combo boxes, check
//!   boxes, windows, menus) already follow the mode without any extra code.

// parts of this API are for the dialogs and views, which adopt them separately
#![allow(dead_code)]

use egui::{Color32, CornerRadius, FontId, Margin, Stroke, StrokeKind};
use std::cell::{Cell, RefCell};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
pub enum UiMode {
    #[default]
    Classic,
    Modern,
}

// The interface runs on one thread (same pattern as `i18n::lang`).
thread_local! {
    static MODE: Cell<UiMode> = const { Cell::new(UiMode::Classic) };
    /// the variant of Modern: dark (the default) or light
    static DARK: Cell<bool> = const { Cell::new(true) };
    /// font definitions of each mode, built once (the files are read only the first time)
    static FONTS: RefCell<Option<ModeFonts>> = const { RefCell::new(None) };
}

/// The current interface mode.
pub fn mode() -> UiMode {
    MODE.with(|c| c.get())
}

/// Only stores the mode. Use `apply` to change the look of the running interface.
pub fn set_mode(m: UiMode) {
    MODE.with(|c| c.set(m));
}

pub fn is_modern() -> bool {
    mode() == UiMode::Modern
}

/// True only when the interface is Modern and its dark variant is active.
pub fn is_dark() -> bool {
    is_modern() && DARK.with(|c| c.get())
}

/// The stored variant of Modern (true = dark), whatever the current mode is.
pub fn dark_variant() -> bool {
    DARK.with(|c| c.get())
}

/// Only stores the variant of Modern. Use `set_dark` to change the running interface.
pub fn set_dark_variant(dark: bool) {
    DARK.with(|c| c.set(dark));
}

/// Stores the variant of Modern (dark or light) and sets the style again.
pub fn set_dark(ctx: &egui::Context, dark: bool) {
    set_dark_variant(dark);
    apply(ctx, mode());
}

/// Stores the mode and sets the whole egui style and the fonts for it. The style is rebuilt
/// from a fresh default style each time, so going back from Modern restores every Classic
/// value. Modern builds on `Visuals::dark()` or `Visuals::light()` as its variant asks.
pub fn apply(ctx: &egui::Context, m: UiMode) {
    set_mode(m);
    let dark = is_dark();
    let visuals = if dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    let mut style = egui::Style { visuals, ..Default::default() };
    match m {
        UiMode::Classic => classic_style(&mut style),
        UiMode::Modern => modern_style(&mut style),
    }
    ctx.set_fonts(fonts_for(m));
    ctx.set_style(style);
    // the title bar of the window follows the variant; Classic leaves it to the system
    let chrome = match (m, dark) {
        (UiMode::Classic, _) => egui::SystemTheme::SystemDefault,
        (UiMode::Modern, true) => egui::SystemTheme::Dark,
        (UiMode::Modern, false) => egui::SystemTheme::Light,
    };
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(chrome));
}

// ---------------------------------------------------------------- fonts

struct ModeFonts {
    classic: egui::FontDefinitions,
    modern: egui::FontDefinitions,
    /// file of the modern interface font, when one loaded
    ui_file: Option<String>,
    /// true when a semibold file loaded (family `SEMIBOLD`)
    semibold: bool,
}

/// Name of the font family for the semibold weight of the modern interface font.
const SEMIBOLD: &str = "ui-semibold";

/// The font definitions of the classic interface: the built-in fonts, plus the "serif" and
/// "serif-bold" families of the drawings (the original drew its views in a Times-like serif).
/// A system serif is used when one is found; otherwise the default font stands in.
fn classic_fonts() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    let candidates: &[(&str, &[&str])] = &[
        ("serif", &["C:\\Windows\\Fonts\\times.ttf", "/System/Library/Fonts/Supplemental/Times New Roman.ttf", "/usr/share/fonts/truetype/liberation/LiberationSerif-Regular.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSerif.ttf"]),
        ("serif-bold", &["C:\\Windows\\Fonts\\timesbd.ttf", "/System/Library/Fonts/Supplemental/Times New Roman Bold.ttf", "/usr/share/fonts/truetype/liberation/LiberationSerif-Bold.ttf", "/usr/share/fonts/truetype/dejavu/DejaVuSerif-Bold.ttf"]),
    ];
    let base = fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
    for (family, paths) in candidates {
        let mut list = base.clone();
        if let Some(bytes) = paths.iter().find_map(|p| std::fs::read(p).ok()) {
            fonts.font_data.insert(family.to_string(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
            list.insert(0, family.to_string());
        }
        fonts.families.insert(egui::FontFamily::Name((*family).into()), list);
    }
    fonts
}

/// The interface font of the platform, regular weight. First file that exists and parses.
const UI_FONT_FILES: &[&str] = &[
    "/System/Library/Fonts/SFNS.ttf",
    "C:\\Windows\\Fonts\\segoeui.ttf",
    "/usr/share/fonts/truetype/inter/Inter-Regular.ttf",
    "/usr/share/fonts/opentype/inter/Inter-Regular.otf",
    "/usr/share/fonts/inter/Inter-Regular.ttf",
    "/usr/share/fonts/TTF/Inter-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/google-noto/NotoSans-Regular.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/TTF/DejaVuSans.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans.ttf",
];

/// Semibold (or the nearest heavier) weight of the same fonts. macOS ships SF Pro only as
/// one variable file, so there the list holds the separately installed static files.
const UI_SEMIBOLD_FILES: &[&str] = &[
    "/Library/Fonts/SF-Pro-Text-Semibold.otf",
    "C:\\Windows\\Fonts\\seguisb.ttf",
    "/usr/share/fonts/truetype/inter/Inter-SemiBold.ttf",
    "/usr/share/fonts/opentype/inter/Inter-SemiBold.otf",
    "/usr/share/fonts/inter/Inter-SemiBold.ttf",
    "/usr/share/fonts/TTF/Inter-SemiBold.ttf",
    "/usr/share/fonts/truetype/noto/NotoSans-SemiBold.ttf",
    "/usr/share/fonts/noto/NotoSans-SemiBold.ttf",
    "/usr/share/fonts/google-noto/NotoSans-SemiBold.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
    "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
];

/// Letters the interface needs from its font: Latin and the Croatian letters.
const NEEDED_GLYPHS: &str = "AaBbGgMmQq0189čćđšžČĆĐŠŽ";

/// Reads the first file of `paths` that is a font with outlines for every needed letter.
fn load_font(paths: &[&str]) -> Option<(String, Vec<u8>)> {
    use egui::epaint::text::FontData;
    paths.iter().find_map(|p| {
        let bytes = std::fs::read(p).ok()?;
        let usable = font_has_glyphs(&FontData::from_owned(bytes.clone()));
        usable.then(|| (p.to_string(), bytes))
    })
}

/// Checks a font the way egui will use it: it must parse, and lay out every needed letter
/// with a real width (a missing glyph falls to the replacement character of the fallback).
fn font_has_glyphs(data: &egui::FontData) -> bool {
    let mut defs = egui::FontDefinitions::empty();
    defs.font_data.insert("probe".into(), std::sync::Arc::new(data.clone()));
    defs.families.insert(egui::FontFamily::Proportional, vec!["probe".into()]);
    defs.families.insert(egui::FontFamily::Monospace, vec!["probe".into()]);
    // a font that egui cannot parse makes it panic, so the probe runs behind catch_unwind
    std::panic::catch_unwind(|| {
        let fonts = egui::epaint::text::Fonts::new(1.0, 1024, defs);
        let id = FontId::proportional(14.0);
        NEEDED_GLYPHS.chars().all(|c| fonts.has_glyph(&id, c) && fonts.glyph_width(&id, c) > 1.0)
    })
    .unwrap_or(false)
}

fn build_fonts() -> ModeFonts {
    let mut classic = classic_fonts();
    let mut modern = classic.clone();
    // New fonts take effect one frame after `set_fonts`. In the frame of a switch from Classic
    // to Modern, modern code already asks for the semibold family while the classic fonts are
    // still in use, so the family must exist there too (as the regular font; Classic never
    // draws with it).
    let regular = classic.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
    classic.families.insert(egui::FontFamily::Name(SEMIBOLD.into()), regular);
    let mut ui_file = None;
    let mut semibold = false;
    if let Some((path, bytes)) = load_font(UI_FONT_FILES) {
        modern.font_data.insert("ui".into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        // in front of the built-in fonts, which stay as the fallback for symbols and emoji
        modern.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "ui".into());
        ui_file = Some(path);
        if let Some((_, bytes)) = load_font(UI_SEMIBOLD_FILES) {
            modern.font_data.insert(SEMIBOLD.into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
            semibold = true;
        }
    }
    // the semibold family always exists in Modern: without a file it is the regular font
    let mut list = modern.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default();
    if semibold {
        list.insert(0, SEMIBOLD.into());
    }
    modern.families.insert(egui::FontFamily::Name(SEMIBOLD.into()), list);
    ModeFonts { classic, modern, ui_file, semibold }
}

fn with_fonts<R>(f: impl FnOnce(&ModeFonts) -> R) -> R {
    FONTS.with(|c| f(c.borrow_mut().get_or_insert_with(build_fonts)))
}

/// The font definitions of a mode. Classic: exactly the definitions the program always had.
/// Modern: the same, with the platform interface font in front of the proportional family.
pub fn fonts_for(m: UiMode) -> egui::FontDefinitions {
    with_fonts(|f| if m == UiMode::Modern { f.modern.clone() } else { f.classic.clone() })
}

/// File of the interface font that Modern uses; None when the built-in font stands in.
pub fn ui_font_file() -> Option<String> {
    with_fonts(|f| f.ui_file.clone())
}

/// Font for headings and section labels of the modern interface: the semibold weight when
/// the platform has a file for it, else the regular interface font. Modern code paths only
/// (in Classic it gives the plain proportional font).
pub fn semibold(size: f32) -> FontId {
    if is_modern() {
        FontId::new(size, egui::FontFamily::Name(SEMIBOLD.into()))
    } else {
        FontId::proportional(size)
    }
}

/// True when `semibold` really is a heavier font (else callers may want `.strong()`).
pub fn has_semibold() -> bool {
    with_fonts(|f| f.semibold)
}

/// The style of the classic interface (what `HotWingApp::new` always set).
fn classic_style(style: &mut egui::Style) {
    style.spacing.item_spacing = egui::vec2(6.0, 5.0);
    style.spacing.button_padding = egui::vec2(8.0, 3.0);
    style.spacing.interact_size.y = 22.0;
    let v = &mut style.visuals;
    v.panel_fill = Color32::from_rgb(243, 244, 247);
    v.window_fill = Color32::from_rgb(248, 249, 251);
    v.window_corner_radius = egui::CornerRadius::same(8);
    v.menu_corner_radius = egui::CornerRadius::same(6);
    v.window_stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(190, 196, 208));
    v.selection.bg_fill = Color32::from_rgb(196, 218, 248);
    v.selection.stroke = egui::Stroke::new(1.0_f32, Color32::from_rgb(30, 70, 150));
    v.hyperlink_color = Color32::from_rgb(30, 80, 180);
    for w in [&mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active, &mut v.widgets.open] {
        w.corner_radius = egui::CornerRadius::same(4);
    }
    v.widgets.inactive.weak_bg_fill = Color32::from_rgb(232, 234, 239);
    v.widgets.inactive.bg_fill = Color32::from_rgb(232, 234, 239);
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(220, 229, 244);
    v.widgets.hovered.bg_fill = Color32::from_rgb(220, 229, 244);
}

/// Modern design tokens. Classic has no palette: classic call sites keep their literals.
/// There are two sets of values, dark and light; `modern()` gives the active one.
pub struct Palette {
    /// app background behind cards (the lowest level)
    pub bg: Color32,
    /// cards, windows, menus, tool bars (one step above `bg`)
    pub surface: Color32,
    /// subtle fills on a surface: table header, striped row, read-only box
    pub surface_alt: Color32,
    /// one step above `surface`: popups, cards on cards, buttons at rest, selected segment
    pub surface_raised: Color32,
    /// fill of a quiet (ghost) button or a row while the pointer is over it
    pub hover: Color32,
    /// inset track of segmented controls (sits below `surface`)
    pub track: Color32,
    /// background of text boxes, number boxes and other inputs
    pub input_bg: Color32,
    /// hairline outline of cards, windows, inputs; also separators
    pub border: Color32,
    /// stronger outline: buttons, hovered widgets, the off track of switches
    pub border_strong: Color32,
    /// main text
    pub text: Color32,
    /// secondary text: captions, units, hints, section labels
    pub text_muted: Color32,
    /// the one accent colour: primary buttons, selected state, focus
    pub accent: Color32,
    /// accent for hovered or pressed things and for strokes; also the text colour on `accent_soft`
    pub accent_hover: Color32,
    /// tinted background for selected things (selected row, pressed tool button)
    pub accent_soft: Color32,
    /// text and icons on `accent`
    pub on_accent: Color32,
    /// positive result (cut possible, value in range)
    pub success: Color32,
    /// warning text and marks
    pub warning: Color32,
    /// error text, destructive actions
    pub danger: Color32,
    /// default colour of line icons
    pub icon: Color32,
    /// line icons of disabled or secondary commands
    pub icon_muted: Color32,
    /// airfoil upper surface in drawings and icons (red family)
    pub upper: Color32,
    /// airfoil lower surface in drawings and icons (green family)
    pub lower: Color32,
    /// drawing area background (same as `surface`, so drawings sit flush in a card)
    pub canvas: Color32,
    /// faint guide lines, grids and frames in drawings
    pub canvas_grid: Color32,
    /// main outline colour in drawings (planform, block, axes, drawing text)
    pub canvas_ink: Color32,
    /// shadow colour (with alpha) of cards; windows and popups use a stronger one
    pub shadow: Color32,
    /// corner radius of widgets (buttons, inputs, chips)
    pub radius: u8,
    /// corner radius of cards and windows
    pub radius_lg: u8,
}

/// Dark variant: near-black blue-tinted neutrals in clear steps, hairlines lighter than
/// the surfaces. Contrast on `surface`: text 14.5:1, muted text 7.0:1.
static DARK_PALETTE: Palette = Palette {
    bg: Color32::from_rgb(13, 15, 19),
    surface: Color32::from_rgb(21, 23, 28),
    surface_alt: Color32::from_rgb(28, 31, 38),
    surface_raised: Color32::from_rgb(35, 38, 47),
    hover: Color32::from_rgb(39, 43, 53),
    track: Color32::from_rgb(11, 12, 16),
    input_bg: Color32::from_rgb(14, 16, 20),
    border: Color32::from_rgb(44, 48, 58),
    border_strong: Color32::from_rgb(64, 69, 83),
    text: Color32::from_rgb(229, 231, 236),
    text_muted: Color32::from_rgb(156, 162, 175),
    accent: Color32::from_rgb(61, 104, 245),
    accent_hover: Color32::from_rgb(146, 173, 255),
    accent_soft: Color32::from_rgb(31, 43, 86),
    on_accent: Color32::from_rgb(255, 255, 255),
    success: Color32::from_rgb(74, 201, 126),
    warning: Color32::from_rgb(238, 178, 72),
    danger: Color32::from_rgb(246, 112, 112),
    icon: Color32::from_rgb(198, 203, 214),
    icon_muted: Color32::from_rgb(112, 118, 133),
    upper: Color32::from_rgb(255, 110, 110),
    lower: Color32::from_rgb(64, 208, 138),
    canvas: Color32::from_rgb(21, 23, 28),
    canvas_grid: Color32::from_rgb(40, 44, 54),
    canvas_ink: Color32::from_rgb(214, 218, 227),
    shadow: Color32::from_black_alpha(96),
    radius: 8,
    radius_lg: 14,
};

/// Light variant: the same design on cool white. Contrast on `surface`: text 17.7:1,
/// muted text 6.2:1.
static LIGHT_PALETTE: Palette = Palette {
    bg: Color32::from_rgb(242, 243, 247),
    surface: Color32::from_rgb(255, 255, 255),
    surface_alt: Color32::from_rgb(245, 246, 249),
    surface_raised: Color32::from_rgb(255, 255, 255),
    hover: Color32::from_rgb(237, 239, 244),
    track: Color32::from_rgb(232, 234, 240),
    input_bg: Color32::from_rgb(255, 255, 255),
    border: Color32::from_rgb(227, 229, 236),
    border_strong: Color32::from_rgb(203, 207, 217),
    text: Color32::from_rgb(22, 24, 31),
    text_muted: Color32::from_rgb(92, 97, 112),
    accent: Color32::from_rgb(61, 104, 245),
    accent_hover: Color32::from_rgb(40, 78, 212),
    accent_soft: Color32::from_rgb(226, 234, 255),
    on_accent: Color32::from_rgb(255, 255, 255),
    success: Color32::from_rgb(20, 125, 62),
    warning: Color32::from_rgb(172, 80, 6),
    danger: Color32::from_rgb(200, 34, 40),
    icon: Color32::from_rgb(56, 61, 74),
    icon_muted: Color32::from_rgb(150, 155, 168),
    upper: Color32::from_rgb(214, 48, 49),
    lower: Color32::from_rgb(22, 148, 72),
    canvas: Color32::from_rgb(255, 255, 255),
    canvas_grid: Color32::from_rgb(231, 233, 239),
    canvas_ink: Color32::from_rgb(34, 38, 48),
    shadow: Color32::from_black_alpha(20),
    radius: 8,
    radius_lg: 14,
};

/// The modern palette of the active variant (dark or light). Call it only on modern code
/// paths.
pub fn modern() -> &'static Palette {
    if DARK.with(|c| c.get()) {
        &DARK_PALETTE
    } else {
        &LIGHT_PALETTE
    }
}

/// Modern text sizes (points): body and buttons 13.5, small 11, heading 19, monospace 12.5.
pub const BODY_SIZE: f32 = 13.5;
pub const SMALL_SIZE: f32 = 11.0;

/// The style of the modern interface, built from the tokens.
fn modern_style(style: &mut egui::Style) {
    use egui::{FontFamily, TextStyle};
    let p = modern();
    style.text_styles = [
        (TextStyle::Small, FontId::new(SMALL_SIZE, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(BODY_SIZE, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(BODY_SIZE, FontFamily::Proportional)),
        (TextStyle::Heading, FontId::new(19.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
    ]
    .into();
    let s = &mut style.spacing;
    s.item_spacing = egui::vec2(8.0, 6.0);
    s.button_padding = egui::vec2(12.0, 5.0);
    s.interact_size = egui::vec2(40.0, 28.0);
    s.window_margin = Margin::same(16);
    s.menu_margin = Margin::same(6);
    s.icon_width = 16.0;
    s.icon_width_inner = 9.0;
    s.icon_spacing = 6.0;
    s.indent = 20.0;
    s.combo_height = 320.0;
    s.scroll.bar_width = 8.0;

    let dark = DARK.with(|c| c.get());
    let r = CornerRadius::same(p.radius);
    let v = &mut style.visuals;
    v.panel_fill = p.surface;
    v.window_fill = p.surface;
    v.window_stroke = Stroke::new(1.0_f32, if dark { p.border_strong } else { p.border });
    v.window_corner_radius = CornerRadius::same(p.radius_lg);
    v.menu_corner_radius = CornerRadius::same(10);
    let (win, pop) = if dark { (150, 120) } else { (36, 28) };
    v.window_shadow = egui::epaint::Shadow { offset: [0, 12], blur: 36, spread: 0, color: Color32::from_black_alpha(win) };
    v.popup_shadow = egui::epaint::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(pop) };
    v.extreme_bg_color = p.input_bg; // text boxes
    v.faint_bg_color = p.surface_alt; // striped rows
    v.code_bg_color = p.surface_alt;
    v.hyperlink_color = if dark { p.accent_hover } else { p.accent };
    v.warn_fg_color = p.warning;
    v.error_fg_color = p.danger;
    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = Stroke::new(1.0_f32, p.accent_hover);
    v.text_cursor.stroke = Stroke::new(2.0_f32, if dark { p.accent_hover } else { p.accent });
    v.slider_trailing_fill = true;
    v.window_highlight_topmost = false;
    v.striped = false;

    let w = &mut v.widgets;
    // labels, separators, frames
    w.noninteractive.bg_fill = p.surface;
    w.noninteractive.weak_bg_fill = p.surface;
    w.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    w.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.noninteractive.corner_radius = r;
    // a button, combo box or number box at rest: one step above the surface, soft outline
    w.inactive.weak_bg_fill = p.surface_raised;
    w.inactive.bg_fill = if dark { p.border_strong } else { p.track }; // check box, slider rail
    w.inactive.bg_stroke = Stroke::new(1.0_f32, if dark { p.border } else { p.border_strong });
    w.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.inactive.corner_radius = r;
    w.inactive.expansion = 0.0;
    w.hovered.weak_bg_fill = p.hover;
    w.hovered.bg_fill = if dark { p.border_strong } else { p.border_strong };
    w.hovered.bg_stroke = Stroke::new(1.0_f32, if dark { p.border_strong } else { p.text_muted });
    w.hovered.fg_stroke = Stroke::new(1.5_f32, p.text);
    w.hovered.corner_radius = r;
    w.hovered.expansion = 0.0;
    w.active.weak_bg_fill = p.accent_soft;
    w.active.bg_fill = p.accent_soft;
    w.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    w.active.fg_stroke = Stroke::new(1.5_f32, p.accent_hover);
    w.active.corner_radius = r;
    w.active.expansion = 0.0;
    w.open.weak_bg_fill = p.hover;
    w.open.bg_fill = p.hover;
    w.open.bg_stroke = Stroke::new(1.0_f32, p.accent);
    w.open.fg_stroke = Stroke::new(1.0_f32, p.text);
    w.open.corner_radius = r;
    w.open.expansion = 0.0;
}

// ---------------------------------------------------------------- modern helpers
// Call these only when `is_modern()`.

/// A card: surface fill, hairline outline, large radius, soft shadow, 12 pt inner margin.
/// Change the margin with `.inner_margin(..)` where a card needs another one.
pub fn card_frame() -> egui::Frame {
    let p = modern();
    egui::Frame::NONE
        .fill(p.surface)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(CornerRadius::same(p.radius_lg))
        .shadow(egui::epaint::Shadow { offset: [0, 2], blur: 10, spread: 0, color: p.shadow })
        .inner_margin(Margin::same(12))
}

/// A flat bar (tool bar, status bar): surface fill, no outline; `margin_y` is the top and
/// bottom padding in points.
pub fn bar_frame(margin_y: i8) -> egui::Frame {
    egui::Frame::NONE.fill(modern().surface).inner_margin(Margin::symmetric(12, margin_y))
}

/// The one main action of a window: accent fill, text in `on_accent`.
pub fn primary_button(text: impl Into<egui::WidgetText>) -> egui::Button<'static> {
    let p = modern();
    let text: egui::WidgetText = text.into();
    egui::Button::new(text.color(p.on_accent)).fill(p.accent).stroke(Stroke::NONE)
}

/// Small, strong, muted heading above a group of controls.
pub fn section_label(ui: &mut egui::Ui, text: &str) {
    let mut t = egui::RichText::new(text).font(semibold(SMALL_SIZE)).color(modern().text_muted);
    if !has_semibold() {
        t = t.strong();
    }
    ui.label(t);
}

/// Secondary text in the muted colour (captions, units, hints).
pub fn muted(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).color(modern().text_muted)
}

/// A painted pill switch (34 x 18 pt). Click toggles `on`; the response is marked changed.
pub fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let p = modern();
    let (rect, mut resp) = ui.allocate_exact_size(egui::vec2(34.0, 18.0), egui::Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_responsive(resp.id, *on);
        let off = if resp.hovered() { p.text_muted } else { p.border_strong };
        let track = lerp_color(off, if resp.hovered() { p.accent_hover } else { p.accent }, t);
        paint_pill(ui.painter(), rect, t, track, p.on_accent);
    }
    resp
}

/// A quiet rounded tag for a status value (for example "Table: Default").
pub fn chip(ui: &mut egui::Ui, text: impl Into<String>) -> egui::Response {
    let p = modern();
    let galley = ui.painter().layout_no_wrap(text.into(), FontId::proportional(12.0), p.text_muted);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(galley.size().x + 18.0, 22.0), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter().rect(rect, 11.0, p.surface_alt, Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, p.text_muted);
    }
    resp
}

/// The inset track that holds the segments of a segmented control. Put `segment` buttons
/// (or icon buttons) inside it, in one `ui.horizontal`, with `item_spacing.x = 2`.
pub fn segmented_frame() -> egui::Frame {
    let p = modern();
    egui::Frame::NONE.fill(p.track).corner_radius(CornerRadius::same(p.radius + 1)).inner_margin(Margin::same(2))
}

/// One text segment of a segmented control: the selected one is a raised tile.
pub fn segment(ui: &mut egui::Ui, selected: bool, text: &str) -> egui::Response {
    let p = modern();
    let color = if selected { p.text } else { p.text_muted };
    let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(13.0), color);
    let size = egui::vec2(galley.size().x + 22.0, SEGMENT_H);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let r = CornerRadius::same(p.radius.saturating_sub(1));
        if selected {
            ui.painter().rect(rect, r, p.surface_raised, Stroke::new(1.0_f32, p.border_strong), StrokeKind::Inside);
        } else if resp.hovered() {
            ui.painter().rect_filled(rect, r, p.hover);
        }
        let color = if resp.hovered() && !selected { p.text } else { color };
        let pos = rect.center() - galley.size() / 2.0;
        ui.painter().galley_with_override_text_color(pos, galley, color);
    }
    resp
}

/// Height of one segment of a segmented control (the track adds 2 pt on each side).
const SEGMENT_H: f32 = 22.0;

/// A whole segmented control over `options` (value, text). Returns true when the value
/// changed. Works in left-to-right layouts.
pub fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, value: &mut T, options: &[(T, &str)]) -> bool {
    let mut changed = false;
    segmented_frame().show(ui, |ui| {
        // `ui.horizontal` is at least `interact_size.y` high (28 pt in Modern), which left
        // the track taller than its 22 pt segments; make the row exactly segment-high so the
        // track is a tight pill with the same 2 pt inset all round.
        ui.spacing_mut().interact_size.y = SEGMENT_H;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (v, text) in options {
                if segment(ui, *value == *v, text).clicked() && *value != *v {
                    *value = *v;
                    changed = true;
                }
            }
        });
    });
    changed
}

/// The accent for strokes, marks and text drawn straight on a surface or canvas: `accent`
/// in the light variant, the lighter `accent_hover` in the dark one (plain `accent` is too
/// dark to read on the dark surfaces). Modern only.
pub fn accent_ink() -> Color32 {
    let p = modern();
    if dark_variant() {
        p.accent_hover
    } else {
        p.accent
    }
}

/// `tone` laid over `base` at strength `t` (0 = base, 1 = tone): tinted panels such as a
/// result box in the success, warning or danger colour. Works on both variants because it
/// blends into the surface instead of using a fixed light tint.
pub fn tint(base: Color32, tone: Color32, t: f32) -> Color32 {
    lerp_color(base, tone, t.clamp(0.0, 1.0))
}

/// Shadow of a modern window (dialog sheet): the `shadow` token, made stronger, since a
/// window floats higher than a card.
pub fn sheet_shadow() -> egui::epaint::Shadow {
    let c = modern().shadow;
    let a = (c.a() as f32 * 1.6).round().min(255.0) as u8;
    egui::epaint::Shadow { offset: [0, 16], blur: 40, spread: 0, color: Color32::from_black_alpha(a) }
}

/// Frame of a modern window (dialog sheet): window fill and outline of the style, `radius_lg`
/// corners, `sheet_shadow`, 16 pt inner margin.
pub fn sheet_frame(style: &egui::Style) -> egui::Frame {
    egui::Frame::window(style).corner_radius(CornerRadius::same(modern().radius_lg)).shadow(sheet_shadow()).inner_margin(Margin::same(16))
}

/// Translucent colour laid over the main window while a modern dialog is open, so the
/// dialog reads as the focus. Stronger in dark, where the surfaces are already low.
pub fn scrim() -> Color32 {
    if dark_variant() {
        Color32::from_black_alpha(120)
    } else {
        let t = modern().text;
        Color32::from_rgba_unmultiplied(t.r(), t.g(), t.b(), 64)
    }
}

// ---------------------------------------------------------------- the Classic / Modern switch

/// The switch of the menu bar: "Classic (o  ) Modern". It is 18 pt high so it fits the
/// classic menu bar without changing its height. Returns the mode the user asked for.
/// Classic draws it with fixed colours, Modern with the tokens.
pub fn mode_switch(ui: &mut egui::Ui, left: &str, right: &str) -> (egui::Response, Option<UiMode>) {
    let is_modern = is_modern();
    let (strong, weak, track_off, track_on, knob) = if is_modern {
        let p = modern();
        (p.text, p.text_muted, p.border_strong, p.accent, p.on_accent)
    } else {
        (Color32::from_rgb(30, 40, 70), Color32::from_rgb(120, 126, 138), Color32::from_rgb(168, 174, 186), Color32::from_rgb(60, 110, 200), Color32::WHITE)
    };
    let font = FontId::proportional(12.0);
    let gl = ui.painter().layout_no_wrap(left.to_string(), font.clone(), if is_modern { weak } else { strong });
    let gr = ui.painter().layout_no_wrap(right.to_string(), font, if is_modern { strong } else { weak });
    let (gap, pill_w, pill_h, h) = (6.0, 28.0, 14.0, 18.0);
    let size = egui::vec2(gl.size().x + gap + pill_w + gap + gr.size().x, h);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let pill = egui::Rect::from_min_size(egui::pos2(rect.left() + gl.size().x + gap, rect.center().y - pill_h / 2.0), egui::vec2(pill_w, pill_h));
    let mut want = None;
    if resp.clicked() {
        let x = resp.interact_pointer_pos().map(|p| p.x).unwrap_or(pill.center().x);
        let m = if x < pill.left() {
            UiMode::Classic
        } else if x > pill.right() {
            UiMode::Modern
        } else if is_modern {
            UiMode::Classic
        } else {
            UiMode::Modern
        };
        if m != mode() {
            want = Some(m);
        }
    }
    if ui.is_rect_visible(rect) {
        let t = if is_modern { 1.0 } else { 0.0 };
        let painter = ui.painter();
        painter.galley(egui::pos2(rect.left(), rect.center().y - gl.size().y / 2.0), gl, strong);
        paint_pill(painter, pill, t, if is_modern { track_on } else { track_off }, knob);
        painter.galley(egui::pos2(pill.right() + gap, rect.center().y - gr.size().y / 2.0), gr, strong);
    }
    (resp, want)
}

/// The dark / light button of the modern top bar (26 x 24 pt, painted by hand): a moon
/// while the dark variant is on, a sun while the light one is. Returns the variant the
/// user asked for (true = dark). Modern only.
pub fn variant_button(ui: &mut egui::Ui) -> (egui::Response, Option<bool>) {
    let p = modern();
    let dark = dark_variant();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(26.0, 24.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let back = if resp.hovered() { p.hover } else { p.surface };
        if resp.hovered() {
            painter.rect_filled(rect, (p.radius - 2) as f32, back);
        }
        let ink = if resp.hovered() { p.text } else { p.icon };
        let c = rect.center();
        if dark {
            // crescent: a disc with a second disc of the background colour cut out of it
            painter.circle_filled(c, 6.0, ink);
            painter.circle_filled(c + egui::vec2(3.2, -2.6), 5.2, back);
        } else {
            painter.circle_stroke(c, 3.2, Stroke::new(1.5_f32, ink));
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                let d = egui::vec2(a.cos(), a.sin());
                painter.line_segment([c + d * 5.6, c + d * 7.6], Stroke::new(1.5_f32, ink));
            }
        }
    }
    let want = resp.clicked().then_some(!dark);
    (resp, want)
}

/// Track and knob of a pill switch; `t` is 0 (off, knob left) to 1 (on, knob right).
fn paint_pill(painter: &egui::Painter, rect: egui::Rect, t: f32, track: Color32, knob: Color32) {
    let radius = rect.height() / 2.0;
    painter.rect_filled(rect, radius, track);
    let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
    painter.circle_filled(egui::pos2(x, rect.center().y), radius - 2.0, knob);
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}
