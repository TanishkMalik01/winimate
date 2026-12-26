use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Pos2, Rect, Sense, Stroke,
    StrokeKind, Vec2,
};
use winimate_core::EffectStyle;

// Matte dark hardware palette refined to match the Hyprimate settings aesthetic cleanly on Windows.
pub const BG_CANVAS: Color32 = Color32::from_rgb(18, 18, 19);
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(23, 23, 25);
pub const BG_SURFACE: Color32 = Color32::from_rgb(30, 30, 32);
pub const BG_SURFACE_HOVER: Color32 = Color32::from_rgb(37, 37, 40);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(44, 44, 48);
pub const BG_TILE_INACTIVE: Color32 = Color32::from_rgb(24, 24, 26);
pub const BG_TILE_ACTIVE: Color32 = Color32::from_rgb(19, 19, 21);
pub const BG_TRACK: Color32 = Color32::from_rgb(46, 46, 51);
pub const BORDER: Color32 = Color32::from_rgb(48, 48, 53);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(72, 72, 80);
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(244, 244, 246);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(158, 158, 166);
pub const ACCENT: Color32 = Color32::from_rgb(229, 28, 35);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(242, 46, 52);

pub fn bold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("ui_bold".into()))
}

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
    Drag,
}

fn cubic_pts(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, steps: usize) -> Vec<Pos2> {
    let mut out = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let u = 1.0 - t;
        let x = u * u * u * p0.x + 3.0 * u * u * t * p1.x + 3.0 * u * t * t * p2.x + t * t * t * p3.x;
        let y = u * u * u * p0.y + 3.0 * u * u * t * p1.y + 3.0 * u * t * t * p2.y + t * t * t * p3.y;
        out.push(Pos2::new(x, y));
    }
    out
}

pub fn paint_icon(painter: &egui::Painter, center: Pos2, size: f32, kind: IconKind, color: Color32) {
    let r = size * 0.42;
    let stroke = Stroke::new((size * 0.115).clamp(1.3, 2.0), color);
    let thin = Stroke::new((size * 0.095).clamp(1.1, 1.65), color);
    match kind {
        IconKind::Science => {
            let pts = vec![
                Pos2::new(center.x - r * 0.36, center.y - r * 0.85),
                Pos2::new(center.x + r * 0.36, center.y - r * 0.85),
            ];
            painter.add(egui::Shape::line(pts, stroke));
            let flask = vec![
                Pos2::new(center.x - r * 0.24, center.y - r * 0.85),
                Pos2::new(center.x - r * 0.24, center.y - r * 0.22),
                Pos2::new(center.x - r * 0.78, center.y + r * 0.70),
                Pos2::new(center.x - r * 0.62, center.y + r * 0.88),
                Pos2::new(center.x + r * 0.62, center.y + r * 0.88),
                Pos2::new(center.x + r * 0.78, center.y + r * 0.70),
                Pos2::new(center.x + r * 0.24, center.y - r * 0.22),
                Pos2::new(center.x + r * 0.24, center.y - r * 0.85),
            ];
            painter.add(egui::Shape::line(flask, thin));
            painter.line_segment(
                [
                    Pos2::new(center.x - r * 0.42, center.y + r * 0.36),
                    Pos2::new(center.x + r * 0.42, center.y + r * 0.36),
                ],
                thin,
            );
        }
        IconKind::Fluid | IconKind::Spark => {
            let mut pts = Vec::with_capacity(16);
            for i in 0..8 {
                let ang = i as f32 * std::f32::consts::FRAC_PI_4 - std::f32::consts::FRAC_PI_2;
                let rad = if i % 2 == 0 { r * 0.92 } else { r * 0.28 };
                pts.push(Pos2::new(center.x + ang.cos() * rad, center.y + ang.sin() * rad));
            }
            painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
        }
        IconKind::Cloth => {
            let top = center.y - r * 0.78;
            let bot = center.y + r * 0.78;
            painter.line_segment(
                [Pos2::new(center.x - r * 0.85, top), Pos2::new(center.x + r * 0.85, top)],
                stroke,
            );
            for dx in [-0.55f32, -0.18, 0.18, 0.55] {
                let x = center.x + dx * r;
                let wave = cubic_pts(
                    Pos2::new(x, top),
                    Pos2::new(x + r * 0.22, center.y - r * 0.25),
                    Pos2::new(x - r * 0.22, center.y + r * 0.28),
                    Pos2::new(x + dx * r * 0.2, bot),
                    8,
                );
                painter.add(egui::Shape::line(wave, thin));
            }
        }
        IconKind::Swarm => {
            painter.circle_filled(Pos2::new(center.x, center.y + r * 0.12), r * 0.44, color);
            painter.circle_filled(Pos2::new(center.x, center.y - r * 0.48), r * 0.24, color);
            for (sy, tip_dy) in [(-0.18, -0.42), (0.12, 0.06), (0.42, 0.58)] {
                painter.line_segment(
                    [
                        Pos2::new(center.x - r * 0.34, center.y + sy * r),
                        Pos2::new(center.x - r * 0.88, center.y + tip_dy * r),
                    ],
                    thin,
                );
                painter.line_segment(
                    [
                        Pos2::new(center.x + r * 0.34, center.y + sy * r),
                        Pos2::new(center.x + r * 0.88, center.y + tip_dy * r),
                    ],
                    thin,
                );
            }
        }
        IconKind::Smoke => {
            for (dy, w) in [(-0.48, 0.88), (0.0, 0.68), (0.48, 0.82)] {
                let y = center.y + dy * r;
                let pts = cubic_pts(
                    Pos2::new(center.x - w * r, y + r * 0.06),
                    Pos2::new(center.x - w * r * 0.35, y - r * 0.34),
                    Pos2::new(center.x + w * r * 0.35, y + r * 0.34),
                    Pos2::new(center.x + w * r, y - r * 0.08),
                    10,
                );
                painter.add(egui::Shape::line(pts, stroke));
            }
        }
        IconKind::Burn => {
            let left = cubic_pts(
                Pos2::new(center.x, center.y + r * 0.88),
                Pos2::new(center.x - r * 0.92, center.y + r * 0.62),
                Pos2::new(center.x - r * 0.62, center.y - r * 0.32),
                Pos2::new(center.x, center.y - r * 0.92),
                8,
            );
            let mut right = cubic_pts(
                Pos2::new(center.x, center.y - r * 0.92),
                Pos2::new(center.x + r * 0.56, center.y - r * 0.25),
                Pos2::new(center.x + r * 0.92, center.y + r * 0.58),
                Pos2::new(center.x, center.y + r * 0.88),
                8,
            );
            let mut full = left;
            full.append(&mut right);
            painter.add(egui::Shape::line(full, stroke));
            painter.circle_filled(Pos2::new(center.x, center.y + r * 0.32), r * 0.22, color);
        }
        IconKind::Tune => {
            for (dy, kx) in [(-0.52, 0.28), (0.0, -0.32), (0.52, 0.14)] {
                let y = center.y + dy * r;
                painter.line_segment([Pos2::new(center.x - r * 0.9, y), Pos2::new(center.x + r * 0.9, y)], thin);
                painter.circle_filled(Pos2::new(center.x + kx * r, y), r * 0.21, color);
            }
        }
        IconKind::Drag => {
            painter.line_segment([Pos2::new(center.x - r * 0.82, center.y), Pos2::new(center.x + r * 0.82, center.y)], thin);
            painter.line_segment([Pos2::new(center.x, center.y - r * 0.82), Pos2::new(center.x, center.y + r * 0.82)], thin);
            for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                let tip = Pos2::new(center.x + dx * r * 0.85, center.y + dy * r * 0.85);
                let px = -dy;
                let py = dx;
                painter.line_segment([tip, Pos2::new(tip.x - dx * r * 0.26 + px * r * 0.2, tip.y - dy * r * 0.26 + py * r * 0.2)], thin);
                painter.line_segment([tip, Pos2::new(tip.x - dx * r * 0.26 - px * r * 0.2, tip.y - dy * r * 0.26 - py * r * 0.2)], thin);
            }
        }
        IconKind::Open => {
            let rect = Rect::from_center_size(Pos2::new(center.x - r * 0.12, center.y + r * 0.12), Vec2::splat(r * 1.4));
            painter.rect_stroke(rect, CornerRadius::same(3), thin, StrokeKind::Inside);
            painter.line_segment([Pos2::new(center.x, center.y), Pos2::new(center.x + r * 0.85, center.y - r * 0.85)], stroke);
            painter.line_segment([Pos2::new(center.x + r * 0.34, center.y - r * 0.85), Pos2::new(center.x + r * 0.85, center.y - r * 0.85)], stroke);
            painter.line_segment([Pos2::new(center.x + r * 0.85, center.y - r * 0.34), Pos2::new(center.x + r * 0.85, center.y - r * 0.85)], stroke);
        }
        IconKind::Close | IconKind::Cross => {
            let d = r * 0.64;
            painter.line_segment([Pos2::new(center.x - d, center.y - d), Pos2::new(center.x + d, center.y + d)], stroke);
            painter.line_segment([Pos2::new(center.x + d, center.y - d), Pos2::new(center.x - d, center.y + d)], stroke);
        }
        IconKind::Minimize | IconKind::Minus => {
            painter.line_segment([Pos2::new(center.x - r * 0.72, center.y), Pos2::new(center.x + r * 0.72, center.y)], stroke);
        }
        IconKind::Restore => {
            let r1 = Rect::from_center_size(Pos2::new(center.x - r * 0.16, center.y + r * 0.16), Vec2::splat(r * 1.15));
            painter.rect_stroke(r1, CornerRadius::same(2), thin, StrokeKind::Inside);
            let r2 = Rect::from_center_size(Pos2::new(center.x + r * 0.22, center.y - r * 0.22), Vec2::splat(r * 1.0));
            painter.rect_stroke(r2, CornerRadius::same(2), thin, StrokeKind::Inside);
        }
        IconKind::Layers => {
            for dy in [-0.42, 0.04, 0.50] {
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
                Pos2::new(center.x, center.y - r * 0.90),
                Pos2::new(center.x + r * 0.78, center.y - r * 0.55),
                Pos2::new(center.x + r * 0.62, center.y + r * 0.30),
                Pos2::new(center.x, center.y + r * 0.92),
                Pos2::new(center.x - r * 0.62, center.y + r * 0.30),
                Pos2::new(center.x - r * 0.78, center.y - r * 0.55),
            ];
            painter.add(egui::Shape::closed_line(pts, stroke));
        }
        IconKind::Gauge => {
            painter.circle_stroke(center, r * 0.82, thin);
            painter.line_segment([center, Pos2::new(center.x + r * 0.48, center.y - r * 0.42)], stroke);
            painter.circle_filled(center, r * 0.14, color);
        }
        IconKind::Check => {
            let pts = vec![
                Pos2::new(center.x - r * 0.66, center.y + r * 0.04),
                Pos2::new(center.x - r * 0.16, center.y + r * 0.54),
                Pos2::new(center.x + r * 0.70, center.y - r * 0.44),
            ];
            painter.add(egui::Shape::line(pts, stroke));
        }
        IconKind::Plus => {
            painter.line_segment([Pos2::new(center.x - r * 0.72, center.y), Pos2::new(center.x + r * 0.72, center.y)], stroke);
            painter.line_segment([Pos2::new(center.x, center.y - r * 0.72), Pos2::new(center.x, center.y + r * 0.72)], stroke);
        }
    }
}

pub fn section_header(ui: &mut egui::Ui, icon: IconKind, title: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        paint_icon(ui.painter(), rect.center(), 15.0, icon, ACCENT);
        ui.add_space(6.0);
        ui.label(
            egui::RichText::new(title)
                .font(bold_font(14.0))
                .color(ACCENT),
        );
    });
    ui.add_space(6.0);
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

pub fn pill_switch(ui: &mut egui::Ui, on: &mut bool) -> bool {
    let desired = Vec2::new(46.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
    let clicked = resp.clicked();
    if clicked {
        *on = !*on;
    }

    let t = ui.ctx().animate_bool(resp.id, *on);
    let p = ui.painter();
    let track_fill = lerp_color(Color32::from_rgb(42, 42, 46), ACCENT, t);
    let outline_alpha = ((1.0 - t) * 255.0).round() as u8;
    let track_stroke = if outline_alpha > 4 {
        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(126, 126, 134, outline_alpha))
    } else {
        Stroke::NONE
    };
    p.rect(rect, CornerRadius::same(13), track_fill, track_stroke, StrokeKind::Inside);

    let knob_r = 8.0 + 1.5 * t;
    let knob_x = rect.left() + 13.0 + t * (rect.width() - 26.0);
    let knob_center = Pos2::new(knob_x, rect.center().y);
    let knob_color = lerp_color(Color32::from_rgb(160, 160, 168), Color32::WHITE, t);
    p.circle_filled(knob_center, knob_r, knob_color);
    if t > 0.55 {
        paint_icon(p, knob_center, 10.5, IconKind::Check, ACCENT);
    } else if t < 0.45 {
        paint_icon(p, knob_center, 8.5, IconKind::Cross, Color32::from_rgb(38, 38, 42));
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
    let frame = egui::Frame::new()
        .fill(BG_SURFACE)
        .corner_radius(CornerRadius::same(13))
        .inner_margin(egui::Margin::symmetric(16, 12));
    let inner = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
            paint_icon(ui.painter(), icon_rect.center(), 18.0, icon, TEXT_PRIMARY);
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.label(
                    egui::RichText::new(title)
                        .font(bold_font(13.8))
                        .color(TEXT_PRIMARY),
                );
                if let Some(desc) = description {
                    ui.label(
                        egui::RichText::new(desc)
                            .font(FontId::proportional(11.8))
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
    if inner.response.hovered() {
        ui.painter().rect_stroke(
            inner.response.rect,
            CornerRadius::same(13),
            Stroke::new(1.0_f32, Color32::from_rgb(56, 56, 62)),
            StrokeKind::Inside,
        );
    }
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
        .corner_radius(CornerRadius::same(13))
        .inner_margin(egui::Margin::symmetric(16, 11))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                paint_icon(ui.painter(), icon_rect.center(), 17.0, icon, TEXT_PRIMARY);
                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(title)
                        .font(bold_font(13.5))
                        .color(TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    for &(val, label) in options.iter().rev() {
                        let active = *current == val;
                        let btn = egui::Button::new(
                            egui::RichText::new(label)
                                .font(if active { bold_font(12.2) } else { FontId::proportional(12.2) })
                                .color(if active { Color32::WHITE } else { TEXT_MUTED }),
                        )
                        .fill(if active { ACCENT } else { BG_ELEVATED })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(14))
                        .min_size(Vec2::new(0.0, 28.0));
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
    let gap = 12.0;
    let total_w = ui.available_width();
    let card_w = ((total_w - gap * (cols as f32 - 1.0)) / cols as f32).max(128.0);
    let card_h = 118.0;

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
        for &style in styles {
            let selected = *current == style;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
            let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
            let hovered = resp.hovered();

            let fill = if hovered { BG_SURFACE_HOVER } else { BG_SURFACE };
            let stroke = if hovered && !selected {
                Stroke::new(1.0_f32, BORDER_STRONG)
            } else {
                Stroke::NONE
            };
            let p = ui.painter();
            p.rect(rect, CornerRadius::same(16), fill, stroke, StrokeKind::Inside);

            // Top-left icon circle badge (vivid crimson when active, soft charcoal when inactive).
            let badge_center = Pos2::new(rect.left() + 34.0, rect.top() + 32.0);
            p.circle_filled(
                badge_center,
                19.0,
                if selected { ACCENT } else { BG_ELEVATED },
            );
            paint_icon(
                p,
                badge_center,
                20.0,
                style_icon(style),
                if selected { Color32::WHITE } else { TEXT_PRIMARY },
            );

            // Top-right radio ring or solid crimson checkmark circle.
            let check_center = Pos2::new(rect.right() - 24.0, rect.top() + 25.0);
            if selected {
                p.circle_filled(check_center, 9.5, ACCENT);
                paint_icon(p, check_center, 10.5, IconKind::Check, Color32::WHITE);
            } else {
                p.circle_stroke(check_center, 8.5, Stroke::new(1.5_f32, Color32::from_rgb(122, 122, 130)));
            }

            // Crisp bold title & calm 1-line subtitle.
            p.text(
                Pos2::new(rect.left() + 16.0, rect.bottom() - 40.0),
                Align2::LEFT_CENTER,
                style.label(),
                bold_font(15.5),
                TEXT_PRIMARY,
            );
            p.text(
                Pos2::new(rect.left() + 16.0, rect.bottom() - 19.0),
                Align2::LEFT_CENTER,
                style.summary(),
                FontId::proportional(12.0),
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

/// Clean metric-tabbed slider matching the Hyprimate settings aesthetic.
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
        .corner_radius(CornerRadius::same(16))
        .inner_margin(egui::Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            let per_row = fields.len().clamp(1, 4);
            let gap = 10.0;
            let tile_w = ((ui.available_width() - gap * (per_row as f32 - 1.0)) / per_row as f32).max(96.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(gap, gap);
                for (i, field) in fields.iter().enumerate() {
                    let active = i == *selected_idx;
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(tile_w, 64.0), Sense::click());
                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                    let fill = if active {
                        BG_TILE_ACTIVE
                    } else if resp.hovered() {
                        BG_ELEVATED
                    } else {
                        BG_TILE_INACTIVE
                    };
                    let stroke = if active {
                        Stroke::new(1.0_f32, BORDER_STRONG)
                    } else {
                        Stroke::NONE
                    };
                    ui.painter().rect(rect, CornerRadius::same(12), fill, stroke, StrokeKind::Inside);
                    ui.painter().text(
                        Pos2::new(rect.center().x, rect.top() + 20.0),
                        Align2::CENTER_CENTER,
                        field.label,
                        FontId::proportional(11.8),
                        if active { TEXT_PRIMARY } else { TEXT_MUTED },
                    );
                    ui.painter().text(
                        Pos2::new(rect.center().x, rect.bottom() - 21.0),
                        Align2::CENTER_CENTER,
                        &field.display,
                        bold_font(19.0),
                        TEXT_PRIMARY,
                    );
                    if resp.clicked() {
                        *selected_idx = i;
                    }
                }
            });

            ui.add_space(14.0);
            let active = &fields[*selected_idx];
            let mut next_val = active.value;
            let min = active.min;
            let max = active.max.max(min + f32::EPSILON);
            let step = active.step;

            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;

                // Minus circular button
                let (m_rect, m_resp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
                let m_fill = if m_resp.hovered() { BG_ELEVATED } else { Color32::from_rgb(38, 38, 42) };
                ui.painter().circle_filled(m_rect.center(), 17.0, m_fill);
                paint_icon(ui.painter(), m_rect.center(), 13.0, IconKind::Minus, TEXT_PRIMARY);
                if m_resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    next_val = (next_val - step).clamp(min, max);
                }

                // Crisp crimson bar slider with vertical gap and thumb marker.
                let bar_w = (ui.available_width() - 46.0).max(90.0);
                let (bar_rect, bar_resp) = ui.allocate_exact_size(Vec2::new(bar_w, 28.0), Sense::click_and_drag());
                let bar_resp = bar_resp.on_hover_cursor(CursorIcon::PointingHand);
                if bar_resp.clicked() || bar_resp.dragged() {
                    if let Some(pos) = bar_resp.interact_pointer_pos() {
                        let t = ((pos.x - bar_rect.left()) / bar_rect.width().max(1.0)).clamp(0.0, 1.0);
                        next_val = min + t * (max - min);
                    }
                }
                let t = ((next_val - min) / (max - min)).clamp(0.0, 1.0);
                let track_rect = Rect::from_center_size(bar_rect.center(), Vec2::new(bar_w, 22.0));
                let thumb_x = track_rect.left() + t * track_rect.width();
                let left_w = (thumb_x - track_rect.left() - 4.0).max(0.0);
                let right_x = (thumb_x + 4.0).min(track_rect.right());
                let right_w = (track_rect.right() - right_x).max(0.0);

                if left_w > 0.0 {
                    let fill_rect = Rect::from_min_size(track_rect.min, Vec2::new(left_w, track_rect.height()));
                    ui.painter().rect_filled(fill_rect, CornerRadius::same(6), ACCENT);
                }
                if right_w > 0.0 {
                    let rest_rect = Rect::from_min_size(Pos2::new(right_x, track_rect.top()), Vec2::new(right_w, track_rect.height()));
                    ui.painter().rect_filled(rest_rect, CornerRadius::same(6), BG_TRACK);
                }
                let thumb_rect = Rect::from_center_size(
                    Pos2::new(thumb_x.clamp(track_rect.left() + 2.0, track_rect.right() - 2.0), track_rect.center().y),
                    Vec2::new(3.5, 28.0),
                );
                ui.painter().rect_filled(thumb_rect, CornerRadius::same(2), ACCENT);

                // Plus circular button
                let (p_rect, p_resp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
                let p_fill = if p_resp.hovered() { BG_ELEVATED } else { Color32::from_rgb(38, 38, 42) };
                ui.painter().circle_filled(p_rect.center(), 17.0, p_fill);
                paint_icon(ui.painter(), p_rect.center(), 13.0, IconKind::Plus, TEXT_PRIMARY);
                if p_resp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                    next_val = (next_val + step).clamp(min, max);
                }
            });

            ui.add_space(8.0);
            ui.label(
                egui::RichText::new(active.hint)
                    .font(FontId::proportional(11.8))
                    .color(TEXT_MUTED),
            );

            if (next_val - active.value).abs() > 1e-5 {
                updated = Some((*selected_idx, next_val));
            }
        });

    updated
}
