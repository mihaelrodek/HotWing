//! The modern shell of the main window: tool bars, status bar and the central area.
//! Every command of the classic shell is here too, with the same behaviour, tooltips and
//! status-bar hints; only the arrangement and the look differ. Classic code is in `app.rs`.

use super::{HotWingApp, View};
use crate::i18n::{tr, trd};
use crate::icons::{self, Icon};
use crate::model::{LeCut, TeCut};
use crate::theme;
use egui::{RichText, Stroke, StrokeKind};

impl HotWingApp {
    /// One icon button of a modern tool bar: a quiet 32 x 32 ghost button around a 20 x 20
    /// line icon. Hover gives a soft fill; the selected state is filled with the accent tint.
    pub(super) fn icon_btn_modern(&mut self, ui: &mut egui::Ui, icon: Icon, tip: &str, selected: bool, enabled: bool) -> bool {
        let p = theme::modern();
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), if enabled { egui::Sense::click() } else { egui::Sense::hover() });
        let hot = resp.hovered() && enabled;
        let radius = (p.radius - 1) as f32;
        if selected {
            ui.painter().rect_filled(rect, radius, p.accent_soft);
            if hot {
                ui.painter().rect_stroke(rect, radius, Stroke::new(1.0_f32, p.accent), StrokeKind::Inside);
            }
        } else if hot {
            ui.painter().rect_filled(rect, radius, if resp.is_pointer_button_down_on() { p.border } else { p.hover });
        }
        icons::paint(ui.painter(), rect.shrink(6.0), icon, enabled);
        let resp = resp.on_hover_text(tip);
        if resp.hovered() {
            self.hint = tip.to_string();
        }
        enabled && resp.clicked()
    }

    /// Space between two groups of a tool bar (no line: the gap alone separates them).
    fn group_sep(ui: &mut egui::Ui) {
        ui.add_space(14.0);
    }

    /// A combo box of a tool bar with a muted caption in front of it.
    fn labelled_combo<T: PartialEq + Copy>(&mut self, ui: &mut egui::Ui, id: &str, caption: &str, width: f32, value: &mut T, choices: &[T], text: impl Fn(T) -> String, tip: &str) {
        ui.add_space(6.0);
        ui.label(theme::muted(caption).size(12.0));
        ui.add_space(4.0);
        let resp = egui::ComboBox::from_id_salt(id)
            .width(width)
            .selected_text(text(*value))
            .show_ui(ui, |ui| {
                for &z in choices {
                    ui.selectable_value(value, z, text(z));
                }
            })
            .response
            .on_hover_text(tip);
        if resp.hovered() {
            self.hint = tip.to_string();
        }
    }

    pub(super) fn toolbars_modern(&mut self, ctx: &egui::Context) {
        if self.show_toolbar {
            egui::TopBottomPanel::top("toolbar").frame(theme::bar_frame(3)).show_separator_line(false).show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(2.0, 4.0);
                    // file
                    if self.icon_btn(ui, Icon::New, tr("Create a new HotWing project"), false, true) {
                        self.new_project();
                    }
                    if self.icon_btn(ui, Icon::Open, tr("Open an existing project"), false, true) {
                        self.open_dialog();
                    }
                    if self.icon_btn(ui, Icon::Save, tr("Save the current project"), false, true) {
                        self.save(false);
                    }
                    if self.icon_btn(ui, Icon::Print, tr("Print the HotWing project"), false, true) {
                        self.print();
                    }
                    Self::group_sep(ui);
                    // tools
                    if self.icon_btn(ui, Icon::LitCut, tr("Run the LitCut viewer (last cut, or a .cut file)"), self.dlg.preview.is_some(), true) {
                        self.litcut();
                    }
                    if self.icon_btn(ui, Icon::AlignMode, tr("Enter / leave the radial alignment mode"), self.dlg.align.is_some(), true) {
                        self.dlg.align = if self.dlg.align.is_some() { None } else { Some(crate::dialogs::AlignState::new(self.project.panel())) };
                    }
                    Self::group_sep(ui);
                    // what the profile window shows
                    if self.icon_btn(ui, Icon::NumOrig, tr("Show point numbering of the original profile"), self.flags.numbers_orig, true) {
                        self.flags.numbers_orig = !self.flags.numbers_orig;
                    }
                    if self.icon_btn(ui, Icon::NumCut, tr("Show point numbering of the computed profile to be cut"), self.flags.numbers_cut, true) {
                        self.flags.numbers_cut = !self.flags.numbers_cut;
                    }
                    if self.icon_btn(ui, Icon::Superpose, tr("Superimpose profiles at root and tip"), self.flags.superposed, true) {
                        self.flags.superposed = !self.flags.superposed;
                    }
                    if self.icon_btn(ui, Icon::NoSweep, tr("Show profiles without sweep-back"), self.flags.no_sweep, true) {
                        self.flags.no_sweep = !self.flags.no_sweep;
                    }
                    if self.icon_btn(ui, Icon::Legend, tr("Show / mask profile legend"), self.flags.legends, true) {
                        self.flags.legends = !self.flags.legends;
                    }
                    Self::group_sep(ui);
                    // what the wing window shows
                    if self.icon_btn(ui, Icon::LeTop, tr("Toggle the display of the leading edge at the top of the window"), self.flags.le_on_top, true) {
                        self.flags.le_on_top = !self.flags.le_on_top;
                    }
                    if self.icon_btn(ui, Icon::FullWing, tr("Toggle the display of the complete / half wing"), self.flags.full_wing, true) {
                        self.flags.full_wing = !self.flags.full_wing;
                    }
                    Self::group_sep(ui);
                    // display ratios
                    let zoom = |z: f32| if z <= 0.0 { tr("Fit").to_string() } else { format!("{:.0}%", z * 100.0) };
                    let mut zp = self.zoom_profile;
                    self.labelled_combo(ui, "zp", tr("Profile"), 72.0, &mut zp, &[0.0, 0.25, 0.5, 1.0, 1.2, 1.5, 2.0, 5.0, 10.0, 20.0], zoom, tr("Display ratio of the profile window (real size)"));
                    self.zoom_profile = zp;
                    let mut zw = self.zoom_wing;
                    self.labelled_combo(ui, "zw", tr("Wing"), 72.0, &mut zw, &[0.0, 0.05, 0.1, 0.12, 0.25, 0.5, 1.0], zoom, tr("Display ratio of the wing window (real size)"));
                    self.zoom_wing = zw;
                    let mut iv = self.flags.interval;
                    self.labelled_combo(ui, "pi", tr("Points"), 44.0, &mut iv, &[1usize, 2, 5, 10, 20], |z| format!("{z}"), tr("Point numbering interval"));
                    self.flags.interval = iv;
                    Self::group_sep(ui);
                    // help
                    if self.icon_btn(ui, Icon::About, tr("Information regarding the current version of HotWing"), false, true) {
                        self.dlg.about = true;
                    }
                    if self.icon_btn(ui, Icon::Help, tr("Open the online documentation"), false, true) {
                        self.dlg.help = true;
                    }
                });
            });
        }
        if self.show_panel_bar || self.show_profile_bar {
            egui::TopBottomPanel::top("bars2").frame(theme::bar_frame(3).inner_margin(egui::Margin { left: 12, right: 12, top: 3, bottom: 7 })).show_separator_line(false).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    // fixed row height, so that everything is centred on one line
                    ui.set_height(36.0);
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let captions = ui.available_width() >= 900.0;
                    if self.show_panel_bar {
                        let n = self.project.panels.len();
                        let many = n > 1;
                        ui.add_space(6.0);
                        ui.label(theme::muted(tr("Panel")).size(12.0));
                        ui.add_space(6.0);
                        let mut cur = self.project.current;
                        egui::ComboBox::from_id_salt("cur_panel").width(52.0).selected_text(format!("{} / {}", cur + 1, n)).show_ui(ui, |ui| {
                            for i in 0..n {
                                ui.selectable_value(&mut cur, i, format!("{}", i + 1));
                            }
                        });
                        if cur != self.project.current {
                            self.project.current = cur;
                            self.last_cut = None;
                        }
                        ui.add_space(4.0);
                        if self.icon_btn(ui, Icon::AddPanel, tr("Add a new panel after the current one"), false, true) {
                            self.panel_new(1);
                        }
                        if self.icon_btn(ui, Icon::DelPanel, tr("Delete the current panel"), false, many) {
                            self.panel_delete();
                        }
                        Self::group_sep(ui);
                        if self.icon_btn(ui, Icon::AlignUpper, tr("Align panels on the upper surfaces"), false, true) {
                            self.project.align_surfaces(0);
                            self.changed();
                        }
                        if self.icon_btn(ui, Icon::AlignLower, tr("Align panels on the lower surfaces"), false, true) {
                            self.project.align_surfaces(1);
                            self.changed();
                        }
                        if self.icon_btn(ui, Icon::AlignMiddle, tr("Align panels on the middle"), false, true) {
                            self.project.align_surfaces(2);
                            self.changed();
                        }
                        if self.icon_btn(ui, Icon::AlignPanels, tr("Align panels: the root of panel n+1 is copied on the tip of panel n"), false, many) {
                            self.project.align();
                            self.changed();
                        }
                    }
                    if self.show_profile_bar {
                        // greyed while the wing window is the active one, as in Classic
                        let on = self.view == View::Profile || (self.view == View::Tile && self.active == View::Profile);
                        // right to left: the items are added in reverse order
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            let smooth = self.project.panel().smooth;
                            if self.icon_btn(ui, Icon::Spline, tr("Smooth the original profile (splines)"), smooth, on) {
                                self.project.panel_mut().smooth = !smooth;
                                self.changed();
                            }
                            ui.add_space(10.0);
                            let te = self.project.panel().te_cut;
                            let mut set_te = None;
                            theme::segmented_frame().show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    for (ic, t, tip) in [
                                        (Icon::TeHoriz, TeCut::Horizontal, tr("Cut the trailing edge horizontally")),
                                        (Icon::TeBoth, TeCut::Both, tr("Trailing edge as a prolongation of both upper and lower surfaces")),
                                        (Icon::TeMean, TeCut::Mean, tr("Trailing edge as a prolongation of the mean line")),
                                        (Icon::TeUpper, TeCut::Upper, tr("Trailing edge as a prolongation of the upper surface")),
                                    ] {
                                        if self.icon_btn(ui, ic, tip, te == t, on) {
                                            set_te = Some(t);
                                        }
                                    }
                                });
                            });
                            if let Some(t) = set_te {
                                self.project.panel_mut().te_cut = t;
                                self.changed();
                            }
                            if captions {
                                ui.add_space(8.0);
                                ui.label(theme::muted(tr("Trailing edge")).size(12.0));
                            }
                            ui.add_space(16.0);
                            let le = self.project.panel().le_cut;
                            let mut set_le = None;
                            theme::segmented_frame().show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 2.0;
                                    for (ic, l, tip) in [
                                        (Icon::LeX, LeCut::X, tr("Cut the leading edge in a X shape")),
                                        (Icon::LeHoriz, LeCut::Horizontal, tr("Horizontal cut at leading edge")),
                                        (Icon::LeNone, LeCut::None, tr("No cut at leading edge")),
                                    ] {
                                        if self.icon_btn(ui, ic, tip, le == l, on) {
                                            set_le = Some(l);
                                        }
                                    }
                                });
                            });
                            if let Some(l) = set_le {
                                self.project.panel_mut().le_cut = l;
                                if l == LeCut::X {
                                    let p = self.project.panel();
                                    self.dlg.xle = Some((p.root.xle.clone(), p.tip_section().xle.clone()));
                                }
                                self.changed();
                            }
                            if captions {
                                ui.add_space(8.0);
                                ui.label(theme::muted(tr("Leading edge")).size(12.0));
                            }
                        });
                    }
                });
            });
        }
        if self.show_inch {
            egui::TopBottomPanel::top("inch").frame(theme::bar_frame(5)).show_separator_line(false).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(theme::muted(tr("Inch -> mm")));
                    ui.add(egui::DragValue::new(&mut self.inch).speed(0.01).max_decimals(4).suffix(tr(" in")));
                    let mm = self.inch * 25.4;
                    ui.label(RichText::new(format!("= {:.3} mm", mm)).strong());
                    if ui.button(tr("Copy")).clicked() {
                        ui.ctx().copy_text(format!("{:.3}", mm));
                    }
                });
            });
        }
    }

    /// Status bar: a slim strip with the hint on the left, the table and the heat as quiet
    /// text on the right.
    pub(super) fn status_modern(&mut self, ctx: &egui::Context) {
        let p = theme::modern();
        egui::TopBottomPanel::bottom("status").frame(theme::bar_frame(2)).show_separator_line(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(20.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.add_space(2.0);
                    if let Some(c) = self.last_cut.as_ref().filter(|c| c.errors.is_empty()) {
                        ui.label(RichText::new(trd(&format!("Heat {:.0} %", c.heat))).size(11.5).color(p.text));
                        let (dot, _) = ui.allocate_exact_size(egui::vec2(8.0, 8.0), egui::Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.0, p.warning);
                        ui.add_space(10.0);
                    }
                    ui.label(RichText::new(trd(&format!("Table: {}", self.settings.table().name))).size(11.5).color(p.text_muted));
                    ui.add_space(10.0);
                    self.update_notice(ui, 11.5);
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add_space(2.0);
                        ui.add(egui::Label::new(theme::muted(self.hint.clone()).size(11.5)).truncate());
                    });
                });
            });
        });
    }

    /// "Wing | Profile | Both" in the top bar: replaces the window buttons of the classic
    /// tool bar and the maximize buttons of the classic pane headers. It sits in the centre
    /// of `bar` (the whole top bar), on the line `mid_y`, when the menus and the controls on the right leave that
    /// place free, else as near to it as it fits. Call it last in the right-to-left part.
    pub(super) fn view_selector(&mut self, ui: &mut egui::Ui, bar: egui::Rect, mid_y: f32) {
        let options = [
            (View::Wing, tr("Wing"), tr("Show the wing window")),
            (View::Profile, tr("Profile"), tr("Show the profile window")),
            (View::Tile, tr("Both"), tr("Show the wing and profile windows together")),
        ];
        // width of the control: segments (text + 22) with 2 pt gaps, 2 pt margin each side
        let text_w = |t: &str| ui.painter().layout_no_wrap(t.to_string(), egui::FontId::proportional(13.0), egui::Color32::WHITE).size().x;
        let width = options.iter().map(|(_, t, _)| text_w(t) + 22.0).sum::<f32>() + 2.0 * 2.0 + 4.0;
        let free = ui.available_rect_before_wrap();
        let lo = free.left() + 12.0;
        let hi = (free.right() - width).max(lo);
        let x = (bar.center().x - width / 2.0).clamp(lo, hi);
        let rect = egui::Rect::from_min_size(egui::pos2(x, mid_y - 13.0), egui::vec2(width, 26.0));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            theme::segmented_frame().show(ui, |ui| {
                // the row is exactly as high as its segments
                ui.spacing_mut().interact_size.y = 22.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (v, text, tip) in options {
                        let resp = theme::segment(ui, self.view == v, text).on_hover_text(tip);
                        if resp.hovered() {
                            self.hint = tip.to_string();
                        }
                        if resp.clicked() {
                            self.view = v;
                            if v != View::Tile {
                                self.active = v;
                            }
                        }
                    }
                });
            });
        });
    }

    /// One document pane in a card: a quiet caption, then the drawing.
    fn pane_card(&mut self, ui: &mut egui::Ui, which: View, width: f32, height: f32) {
        let p = theme::modern();
        // the pane that has the focus when both are shown (it decides what the profile bar does)
        let active = self.view == View::Tile && self.active == which;
        let mut card = theme::card_frame().inner_margin(egui::Margin::same(4));
        if active {
            card = card.stroke(Stroke::new(1.0_f32, if theme::is_dark() { p.accent } else { p.accent_hover }));
        }
        card.show(ui, |ui| {
            ui.set_width(width);
            ui.set_height(height);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let head = ui
                    .horizontal(|ui| {
                        ui.set_height(22.0);
                        ui.add_space(10.0);
                        // a small dot marks the pane that has the focus
                        if self.view == View::Tile {
                            let (dot, _) = ui.allocate_exact_size(egui::vec2(6.0, 6.0), egui::Sense::hover());
                            ui.painter().circle_filled(dot.center(), 3.0, if active { p.accent } else { p.border_strong });
                            ui.add_space(-1.0);
                        }
                        let what = if which == View::Wing { tr("Wing") } else { tr("Profile") };
                        let mut text = RichText::new(what).font(theme::semibold(12.0)).color(if active { p.text } else { p.text_muted });
                        if !theme::has_semibold() {
                            text = text.strong();
                        }
                        ui.label(text);
                    })
                    .response;
                if head.interact(egui::Sense::click()).clicked() {
                    self.active = which;
                }
                self.pane_body(ui, which);
            });
        });
    }

    pub(super) fn central_modern(&mut self, ctx: &egui::Context) {
        let p = theme::modern();
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(p.bg).inner_margin(egui::Margin::symmetric(12, 10))).show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            // hairlines between the bars and the work area (the bars have no lines of their own)
            let area = ui.max_rect().expand2(egui::vec2(12.0, 10.0));
            let line = Stroke::new(1.0_f32, p.border);
            ui.painter().hline(area.x_range(), area.top() + 0.5, line);
            if self.show_status {
                ui.painter().hline(area.x_range(), area.bottom() - 0.5, line);
            }
            // a card takes 5 pt on each side besides its content (margin 4 + outline 1)
            let w = ui.available_width() - 10.0;
            match self.view {
                View::Tile => {
                    let total = ui.available_height();
                    let wing_h = (total * 0.45).max(120.0);
                    self.pane_card(ui, View::Wing, w, wing_h - 10.0);
                    ui.add_space(10.0);
                    let h = ui.available_height() - 11.0;
                    self.pane_card(ui, View::Profile, w, h);
                }
                v => {
                    let h = ui.available_height() - 11.0;
                    self.pane_card(ui, v, w, h);
                }
            }
        });
    }
}

/// A window with one of each plain egui widget, for checking the global style of a mode in
/// a screenshot (`--dialog widgets --screenshot file.png`). Not reachable from the menus.
pub(super) fn widget_gallery(ctx: &egui::Context) {
    egui::Window::new("Widgets").collapsible(true).default_pos([60.0, 150.0]).default_width(520.0).show(ctx, |ui| {
        let mut text = String::from("Širina žice đ č ć");
        let mut number = 12.5_f64;
        let (mut on, mut off) = (true, false);
        ui.horizontal(|ui| {
            ui.label("Text");
            let out = egui::TextEdit::singleline(&mut text).desired_width(160.0).show(ui);
            // select a part of the text, to show the selection colour
            let mut state = out.state;
            state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(6))));
            state.store(ui.ctx(), out.response.id);
            out.response.request_focus();
            ui.add(egui::TextEdit::singleline(&mut String::new()).hint_text("Hint text").desired_width(100.0));
            ui.add(egui::DragValue::new(&mut number).suffix(" mm"));
        });
        ui.horizontal(|ui| {
            let _ = ui.button("Button");
            let _ = ui.add(theme::primary_button("Primary"));
            ui.add_enabled(false, egui::Button::new("Disabled"));
            ui.checkbox(&mut on, "Checked");
            ui.checkbox(&mut off, "Unchecked");
            let _ = ui.radio(true, "Radio");
            let _ = ui.radio(false, "Radio");
        });
        ui.horizontal(|ui| {
            ui.add(egui::Slider::new(&mut number, 0.0..=50.0));
            ui.hyperlink_to("Link", "https://example.com");
            ui.label(theme::muted("Muted"));
            ui.colored_label(ui.visuals().warn_fg_color, "Warning");
            ui.colored_label(ui.visuals().error_fg_color, "Error");
            ui.weak("Weak");
            ui.monospace("mono 0.125");
        });
        ui.separator();
        ui.horizontal_top(|ui| {
            // an open combo box
            let mut choice = 1;
            let id = ui.make_persistent_id(egui::Id::new("gallery_combo")).with("popup");
            ui.memory_mut(|m| m.open_popup(id));
            egui::ComboBox::from_id_salt("gallery_combo").width(120.0).selected_text("Second").show_ui(ui, |ui| {
                for (i, t) in ["First", "Second", "Third", "Fourth"].iter().enumerate() {
                    ui.selectable_value(&mut choice, i, *t);
                }
            });
            // what a menu looks like
            egui::Frame::menu(ui.style()).show(ui, |ui| {
                ui.set_width(150.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().button_padding = egui::vec2(2.0, 0.0);
                    let w = &mut ui.visuals_mut().widgets;
                    w.inactive.weak_bg_fill = egui::Color32::TRANSPARENT;
                    w.inactive.bg_stroke = Stroke::NONE;
                    let _ = ui.add(egui::Button::new("Menu item").shortcut_text("Ctrl+N"));
                    let _ = ui.button("Another item");
                    ui.separator();
                    let _ = ui.radio(true, "Chosen");
                    let _ = ui.checkbox(&mut on, "Shown");
                });
            });
            // scroll bars
            egui::Frame::NONE.stroke(ui.visuals().widgets.noninteractive.bg_stroke).show(ui, |ui| {
                egui::ScrollArea::both().max_height(110.0).max_width(150.0).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible).show(ui, |ui| {
                    ui.vertical(|ui| {
                        for i in 0..12 {
                            ui.add(egui::Label::new(format!("Row {i} of a list that is wider than its box")).extend());
                        }
                    });
                });
            });
        });
        ui.add_space(110.0);
        let at = ui.max_rect().right_top() + egui::vec2(-150.0, 8.0);
        egui::show_tooltip_at(ui.ctx(), ui.layer_id(), egui::Id::new("gallery_tip"), at, |ui| {
            ui.label("A tooltip of a tool-bar button");
        });
    });
}
