use eframe::egui::{self, Align2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use winimate_core::EffectStyle;

// Matte dark hardware palette matching the uploaded Linux Hyprimate screenshots.
pub const BG_CANVAS: Color32 = Color32::from_rgb(17, 17, 18);
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(22, 22, 24);
pub const BG_SURFACE: Color32 = Color32::from_rgb(29, 29, 31);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(43, 43, 46);
pub const BG_TILE_ACTIVE: Color32 = Color32::from_rgb(20, 20, 22);
pub const BG_TRACK: Color32 = Color32::from_rgb(46, 46, 50);
pub const BORDER: Color32 = Color32::from_rgb(48, 48, 51);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(242, 242, 242);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(161, 161, 166);
pub const ACCENT: Color32 = Color32::from_rgb(229, 28, 35);

#[derive(Clone, Copy, Debug)]
pub enum IconKind {
    Science,
    Fluid,
    Spark,
    Cloth,
    Swarm,
    Smoke,
    Burn,
    Tune,
    Open,
    Close,
    Minimize,
    Restore,
    Layers,
    Shield,
    Gauge,
    Check,
    Cross,
    Minus,
    Plus,
}

pub fn paint_icon(painter: &egui::Painter, center: Pos2, size: f32, kind: IconKind, color: Color32) {
    let r = size * 0.42;
    let stroke = Stroke::new((size * 0.11).clamp(1.2, 2.0), color);
    let thin = Stroke::new((size * 0.09).clamp(1.1, 1.6), color);
    match kind {
        IconKind::Science => {
            let pts = vec![
                Pos2::new(center.x - r * 0.35, center.y - r * 0.85),
                Pos2::new(center.x + r * 0.35, center.y - r * 0.85),
                Pos2::new(center.x + r * 0.25, center.y - r * 0.25),
                Pos2::new(center.x + r * 0.85, center.y + r * 0.80),
                Pos2::new(center.x - r * 0.85, center.y + r * 0.80),
                Pos2::new(center.x - r * 0.25, center.y - r * 0.25),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
            painter.line_segment(
                [
                    Pos2::new(center.x - r * 0.45, center.y + r * 0.3),
                    Pos2::new(center.x + r * 0.45, center.y + r * 0.3),
                ],
                thin,
            );
        }
        IconKind::Fluid | IconKind::Spark => {
            let d = r * 0.9;
            let pts = vec![
                Pos2::new(center.x, center.y - d),
                Pos2::new(center.x + d * 0.26, center.y - d * 0.26),
                Pos2::new(center.x + d, center.y),
                Pos2::new(center.x + d * 0.26, center.y + d * 0.26),
                Pos2::new(center.x, center.y + d),
                Pos2::new(center.x - d * 0.26, center.y + d * 0.26),
                Pos2::new(center.x - d, center.y),
                Pos2::new(center.x - d * 0.26, center.y - d * 0.26),
            ];
            painter.add(egui::Shape::closed_line(pts, thin));
        }
        IconKind::Cloth => {
            let rect = Rect::from_center_size(center, Vec2::new(r * 1.6, r * 1.55));
            painter.rect_stroke(rect, CornerRadius::same(2), stroke, StrokeKind::Inside);
            for dx in [-0.3, 0.0, 0.3] {
                painter.line_segment(
                    [
                        Pos2::new(center.x + dx * r, rect.top() + 1.0),
                        Pos2::new(center.x + dx * r * 1.4, rect.bottom() - 1.0),
                    ],
                    thin,
                );
            }
        }
        IconKind::Swarm => {
            painter.circle_stroke(center, r * 0.48, stroke);
            painter.circle_filled(Pos2::new(center.x, center.y - r * 0.58), r * 0.22, color);
            for sy in [-0.25, 0.1, 0.45] {
                painter.line_segment(
                    [
                        Pos2::new(center.x - r * 0.45, center.y + sy * r),
                        Pos2::new(center.x - r * 0.9, center.y + (sy - 0.18) * r),
                    ],
                    thin,
                );
                painter.line_segment(
                    [
                        Pos2::new(center.x + r * 0.45, center.y + sy * r),
                        Pos2::new(center.x + r * 0.9, center.y + (sy - 0.18) * r),
                    ],
                    thin,
                );
            }
        }
        IconKind::Smoke => {
            for (dy, w) in [(-0.45, 0.95), (0.0, 0.72), (0.45, 0.85)] {
                let y = center.y + dy * r;
                let pts = vec![
                    Pos2::new(center.x - w * r, y),
                    Pos2::new(center.x - w * r * 0.3, y - r * 0.18),
                    Pos2::new(center.x + w * r * 0.3, y + r * 0.16),
                    Pos2::new(center.x + w * r, y - r * 0.06),
                ];
                painter.add(egui::Shape::line(pts, stroke));
            }
        }
        IconKind::Burn => {
            let pts = vec![
                Pos2::new(center.x, center.y - r * 0.95),
                Pos2::new(center.x + r * 0.55, center.y - r * 0.1),
                Pos2::new(center.x + r * 0.65, center.y + r * 0.45),
                Pos2::new(center.x, center.y + r * 0.88),
                Pos2::new(center.x - r * 0.65, center.y + r * 0.45),
                Pos2::new(center.x - r * 0.45, center.y - r * 0.15),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        IconKind::Tune => {
            for (dy, kx) in [(-0.5, 0.25), (0.0, -0.35), (0.5, 0.1)] {
                let y = center.y + dy * r;
                painter.line_segment([Pos2::new(center.x - r, y), Pos2::new(center.x + r, y)], thin);
                painter.circle_filled(Pos2::new(center.x + kx * r, y), r * 0.22, color);
            }
        }
        IconKind::Open => {
            let rect = Rect::from_center_size(Pos2::new(center.x - r * 0.1, center.y + r * 0.1), Vec2::splat(r * 1.45));
            painter.rect_stroke(rect, CornerRadius::same(2), thin, StrokeKind::Inside);
            painter.line_segment([Pos2::new(center.x, center.y), Pos2::new(center.x + r * 0.85, center.y - r * 0.85)], stroke);
            painter.line_segment([Pos2::new(center.x + r * 0.3, center.y - r * 0.85), Pos2::new(center.x + r * 0.85, center.y - r * 0.85)], stroke);
            painter.line_segment([Pos2::new(center.x + r * 0.85, center.y - r * 0.3), Pos2::new(center.x + r * 0.85, center.y - r * 0.85)], stroke);
        }
        IconKind::Close | IconKind::Cross => {
            let d = r * 0.68;
            painter.line_segment([Pos2::new(center.x - d, center.y - d), Pos2::new(center.x + d, center.y + d)], stroke);
            painter.line_segment([Pos2::new(center.x + d, center.y - d), Pos2::new(center.x - d, center.y + d)], stroke);
        }
        IconKind::Minimize | IconKind::Minus => {
            painter.line_segment([Pos2::new(center.x - r * 0.72, center.y), Pos2::new(center.x + r * 0.72, center.y)], stroke);
        }
        IconKind::Restore => {
            let r1 = Rect::from_center_size(Pos2::new(center.x - r * 0.15, center.y + r * 0.15), Vec2::splat(r * 1.15));
            painter.rect_stroke(r1, CornerRadius::same(1), thin, StrokeKind::Inside);
            let r2 = Rect::from_center_size(Pos2::new(center.x + r * 0.2, center.y - r * 0.2), Vec2::splat(r * 1.05));
            painter.rect_stroke(r2, CornerRadius::same(1), thin, StrokeKind::Inside);
        }
        IconKind::Layers => {
            for dy in [-0.4, 0.05, 0.5] {
                let y = center.y + dy * r;
                let pts = vec![
                    Pos2::new(center.x, y - r * 0.26),
                    Pos2::new(center.x + r * 0.85, y),
                    Pos2::new(center.x, y + r * 0.26),
                    Pos2::new(center.x - r * 0.85, y),
                ];
                painter.add(egui::Shape::closed_line(pts, thin));
            }
        }
        IconKind::Shield => {
            let pts = vec![
                Pos2::new(center.x, center.y - r * 0.9),
                Pos2::new(center.x + r * 0.78, center.y - r * 0.55),
                Pos2::new(center.x + r * 0.6, center.y + r * 0.35),
                Pos2::new(center.x, center.y + r * 0.95),
                Pos2::new(center.x - r * 0.6, center.y + r * 0.35),
                Pos2::new(center.x - r * 0.78, center.y - r * 0.55),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        IconKind::Gauge => {
            painter.circle_stroke(center, r * 0.82, thin);
            painter.line_segment([center, Pos2::new(center.x + r * 0.48, center.y - r * 0.42)], stroke);
        }
        IconKind::Check => {
            let pts = vec![
                Pos2::new(center.x - r * 0.68, center.y + r * 0.05),
                Pos2::new(center.x - r * 0.16, center.y + r * 0.56),
                Pos2::new(center.x + r * 0.72, center.y - r * 0.46),
            ];
            painter.add(egui::Shape::line(pts, stroke));
        }
        IconKind::Plus => {
            painter.line_segment([Pos2::new(center.x - r * 0.7, center.y), Pos2::new(center.x + r * 0.7, center.y)], stroke);
            painter.line_segment([Pos2::new(center.x, center.y - r * 0.7), Pos2::new(center.x, center.y + r * 0.7)], stroke);
        }
    }
}

pub fn section_header(ui: &mut egui::Ui, icon: IconKind, title: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        paint_icon(ui.painter(), rect.center(), 15.0, icon, ACCENT);
        ui.add_space(4.0);
        ui.label(
            egui::RichText::new(title)
                .font(FontId::proportional(14.0))
                .color(ACCENT)
                .strong(),
        );
    });
    ui.add_space(4.0);
}

pub fn pill_switch(ui: &mut egui::Ui, on: &mut bool) -> bool {
    let desired = Vec2::new(44.0, 24.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let clicked = resp.clicked();
    if clicked {
        *on = !*on;
    }

    let p = ui.painter();
    let track_fill = if *on { ACCENT } else { Color32::from_rgb(38, 38, 41) };
    let track_stroke = if *on {
        Stroke::NONE
    } else {
        Stroke::new(1.5_f32, Color32::from_rgb(120, 120, 126))
    };
    p.rect(rect, CornerRadius::same(12), track_fill, track_stroke, StrokeKind::Inside);

    let knob_r = if *on { 9.0 } else { 7.5 };
    let knob_x = if *on {
        rect.right() - 12.0
    } else {
        rect.left() + 12.0
    };
    let knob_center = Pos2::new(knob_x, rect.center().y);
    let knob_color = if *on { Color32::WHITE } else { Color32::from_rgb(138, 138, 144) };
    p.circle_filled(knob_center, knob_r, knob_color);
    if *on {
        paint_icon(p, knob_center, 10.0, IconKind::Check, ACCENT);
    } else {
        paint_icon(p, knob_center, 8.5, IconKind::Cross, BG_SURFACE);
    }
    clicked
}

pub fn toggle_row(
    ui: &mut egui::Ui,
    icon: IconKind,
    title: &str,
    description: Option<&str>,
    value: &mut bool,
) -> bool {
    let mut changed = false;
    egui::Frame::new()
        .fill(BG_SURFACE)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(14, 11))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
                paint_icon(ui.painter(), icon_rect.center(), 18.0, icon, TEXT_PRIMARY);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.label(
                        egui::RichText::new(title)
                            .font(FontId::proportional(14.0))
                            .color(TEXT_PRIMARY)
                            .strong(),
                    );
                    if let Some(desc) = description {
                        ui.label(
                            egui::RichText::new(desc)
                                .font(FontId::proportional(11.5))
                                .color(TEXT_MUTED),
                        );
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if pill_switch(ui, value) {
                        changed = true;
                    }
                });
            });
        });
    changed
}

pub fn choice_row<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    icon: IconKind,
    title: &str,
    options: &[(T, &str)],
    current: &mut T,
) -> bool {
    let mut changed = false;
    egui::Frame::new()
        .fill(BG_SURFACE)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                paint_icon(ui.painter(), icon_rect.center(), 16.0, icon, TEXT_PRIMARY);
                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(title)
                        .font(FontId::proportional(13.5))
                        .color(TEXT_PRIMARY)
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for &(val, label) in options.iter().rev() {
                        let active = *current == val;
                        let btn = egui::Button::new(
                            egui::RichText::new(label)
                                .font(FontId::proportional(12.0))
                                .color(if active { TEXT_PRIMARY } else { TEXT_MUTED }),
                        )
                        .fill(if active { ACCENT } else { BG_ELEVATED })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(14))
                        .min_size(Vec2::new(0.0, 26.0));
                        if ui.add(btn).on_hover_cursor(CursorIcon::PointingHand).clicked() && !active {
                            *current = val;
                            changed = true;
                        }
                    }
                });
            });
        });
    changed
}

pub fn style_icon(style: EffectStyle) -> IconKind {
    match style {
        EffectStyle::Cloth => IconKind::Cloth,
        EffectStyle::Swarm => IconKind::Swarm,
        EffectStyle::Smoke => IconKind::Smoke,
        EffectStyle::Burn => IconKind::Burn,
    }
}

pub fn style_grid(ui: &mut egui::Ui, styles: &[EffectStyle], current: &mut EffectStyle) -> bool {
    let mut changed = false;
    let cols = styles.len().clamp(3, 4);
    let gap = 10.0;
    let total_w = ui.available_width();
    let card_w = ((total_w - gap * (cols as f32 - 1.0)) / cols as f32).max(120.0);
    let card_h = 112.0;

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
        for &style in styles {
            let selected = *current == style;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
            let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
            let hovered = resp.hovered();

            let fill = if hovered {
                BG_ELEVATED
            } else {
                BG_SURFACE
            };
            let stroke = if selected {
                Stroke::new(1.0_f32, Color32::from_rgb(70, 32, 34))
            } else if hovered {
                Stroke::new(1.0_f32, Color32::from_rgb(80, 80, 86))
            } else {
                Stroke::NONE
            };
            let p = ui.painter();
            p.rect(rect, CornerRadius::same(14), fill, stroke, StrokeKind::Inside);

            // Top-left icon circle badge (crimson when active, dark muted when inactive).
            let badge_center = Pos2::new(rect.left() + 30.0, rect.top() + 30.0);
            p.circle_filled(
                badge_center,
                18.0,
                if selected { ACCENT } else { Color32::from_rgb(47, 47, 51) },
            );
            paint_icon(
                p,
                badge_center,
                19.0,
                style_icon(style),
                if selected { Color32::WHITE } else { TEXT_PRIMARY },
            );

            // Top-right radio ring or solid crimson checkmark circle.
            let check_center = Pos2::new(rect.right() - 22.0, rect.top() + 24.0);
            if selected {
                p.circle_filled(check_center, 9.0, ACCENT);
                paint_icon(p, check_center, 10.0, IconKind::Check, Color32::WHITE);
            } else {
                p.circle_stroke(check_center, 8.5, Stroke::new(1.4_f32, Color32::from_rgb(130, 130, 136)));
            }

            // Title & concise 1-line subtitle.
            p.text(
                Pos2::new(rect.left() + 14.0, rect.bottom() - 38.0),
                Align2::LEFT_CENTER,
                style.label(),
                FontId::proportional(15.0),
                TEXT_PRIMARY,
            );
            p.text(
                Pos2::new(rect.left() + 14.0, rect.bottom() - 18.0),
                Align2::LEFT_CENTER,
                style.summary(),
                FontId::proportional(11.5),
                TEXT_MUTED,
            );

            if resp.clicked() && !selected {
                *current = style;
                changed = true;
            }
        }
    });
    changed
}

pub struct MetricField<'a> {
    pub label: &'a str,
    pub display: String,
    pub value: f32,
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub hint: &'a str,
}

/// Matches Screenshot 2: clickable metric cards row + single crimson `- [bar | thumb] +` slider + hint.
pub fn metric_tuner(
    ui: &mut egui::Ui,
    fields: &mut [MetricField<'_>],
    selected_idx: &mut usize,
) -> Option<(usize, f32)> {
    if fields.is_empty() {
        return None;
    }
    if *selected_idx >= fields.len() {
        *selected_idx = 0;
    }
    let mut updated = None;

    egui::Frame::new()
        .fill(BG_SURFACE)
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            // Metric tabs (wrap cleanly onto rows of up to 4 when a style has many parameters).
            let per_row = fields.len().clamp(1, 4);
            let gap = 8.0;
            let tile_w = ((ui.available_width() - gap * (per_row as f32 - 1.0)) / per_row as f32).max(90.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                for (i, field) in fields.iter().enumerate() {
                    let active = i == *selected_idx;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(tile_w, 60.0), Sense::click());
                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                    let fill = if active {
                        BG_TILE_ACTIVE
                    } else if resp.hovered() {
                        BG_ELEVATED
                    } else {
                        Color32::from_rgb(25, 25, 27)
                    };
                    let stroke = if active {
                        Stroke::new(1.0_f32, Color32::from_rgb(66, 66, 72))
                    } else {
                        Stroke::NONE
                    };
                    ui.painter().rect(rect, CornerRadius::same(10), fill, stroke, StrokeKind::Inside);
                    ui.painter().text(
                        Pos2::new(rect.center().x, rect.top() + 18.0),
                        Align2::CENTER_CENTER,
                        field.label,
                        FontId::proportional(11.5),
                        if active { TEXT_PRIMARY } else { TEXT_MUTED },
                    );
                    ui.painter().text(
                        Pos2::new(rect.center().x, rect.bottom() - 20.0),
                        Align2::CENTER_CENTER,
                        &field.display,
                        FontId::proportional(18.0),
                        TEXT_PRIMARY,
                    );
                    if resp.clicked() {
                        *selected_idx = i;
                    }
                }
            });

            ui.add_space(12.0);
            let active = &fields[*selected_idx];
            let mut next_val = active.value;
            let min = active.min;
            let max = active.max.max(min + f32::EPSILON);
            let step = active.step;

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                // Minus circle button
                let (m_rect, m_resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
                let m_fill = if m_resp.hovered() { BG_ELEVATED } else { Color32::from_rgb(38, 38, 41) };
                ui.painter().circle_filled(m_rect.center(), 15.0, m_fill);
                paint_icon(ui.painter(), m_rect.center(), 13.0, IconKind::Minus, TEXT_PRIMARY);
                if m_resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    next_val = (next_val - step).clamp(min, max);
                }

                // Thick horizontal crimson slider bar with vertical thumb pill.
                let bar_w = (ui.available_width() - 40.0).max(80.0);
                let (bar_rect, bar_resp) = ui.allocate_exact_size(Vec2::new(bar_w, 26.0), Sense::click_and_drag());
                let bar_resp = bar_resp.on_hover_cursor(CursorIcon::PointingHand);
                if bar_resp.clicked() || bar_resp.dragged() {
                    if let Some(pos) = bar_resp.interact_pointer_pos() {
                        let t = ((pos.x - bar_rect.left()) / bar_rect.width().max(1.0)).clamp(0.0, 1.0);
                        next_val = min + t * (max - min);
                    }
                }
                let t = ((next_val - min) / (max - min)).clamp(0.0, 1.0);
                let track_rect = Rect::from_center_size(bar_rect.center(), Vec2::new(bar_w, 20.0));
                ui.painter().rect_filled(track_rect, CornerRadius::same(6), BG_TRACK);
                let thumb_x = track_rect.left() + t * track_rect.width();
                let filled_w = (thumb_x - track_rect.left() - 3.0).max(0.0);
                if filled_w > 0.0 {
                    let fill_rect = Rect::from_min_size(track_rect.min, Vec2::new(filled_w, track_rect.height()));
                    ui.painter().rect_filled(fill_rect, CornerRadius::same(6), ACCENT);
                }
                let thumb_rect = Rect::from_center_size(Pos2::new(thumb_x.clamp(track_rect.left() + 2.0, track_rect.right() - 2.0), track_rect.center().y), Vec2::new(4.0, 26.0));
                ui.painter().rect_filled(thumb_rect, CornerRadius::same(2), ACCENT);

                // Plus circle button
                let (p_rect, p_resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
                let p_fill = if p_resp.hovered() { BG_ELEVATED } else { Color32::from_rgb(38, 38, 41) };
                ui.painter().circle_filled(p_rect.center(), 15.0, p_fill);
                paint_icon(ui.painter(), p_rect.center(), 13.0, IconKind::Plus, TEXT_PRIMARY);
                if p_resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    next_val = (next_val + step).clamp(min, max);
                }
            });

            ui.add_space(6.0);
            ui.label(
                egui::RichText::new(active.hint)
                    .font(FontId::proportional(11.5))
                    .color(TEXT_MUTED),
            );

            if (next_val - active.value).abs() > 1e-5 {
                updated = Some((*selected_idx, next_val));
            }
        });

    updated
}
