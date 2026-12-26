use std::path::PathBuf;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId,
    Pos2, RichText, Sense, Stroke, Vec2,
};
use winimate_core::{BurnClosingStyle, BurnDebrisDirection, Config, EffectStyle, SwarmSprite};

use crate::ui_widgets::{
    bold_font, choice_row, metric_tuner, paint_icon, section_header, style_grid, toggle_row,
    IconKind, MetricField, ACCENT, ACCENT_HOVER, BG_CANVAS, BG_ELEVATED, BG_SIDEBAR, BG_SURFACE,
    BORDER, TEXT_MUTED, TEXT_PRIMARY,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum NavPage {
    Effects,
    Runtime,
    Exclusions,
}

fn make_window_icon() -> egui::IconData {
    let size = 32usize;
    let mut rgba = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let idx = (y * size + x) * 4;
            let dx = x as f32 - 15.5;
            let dy = y as f32 - 15.5;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= 14.2 {
                // Soft anti-aliased crimson disc with clean white stylized sparkle mark.
                let edge = ((14.2 - dist) * 1.4).clamp(0.0, 1.0);
                let ax = dx.abs();
                let ay = dy.abs();
                let star = (ax < 1.8 && ay < 8.5)
                    || (ay < 1.8 && ax < 8.5)
                    || ((ax - ay).abs() < 1.6 && ax < 5.5 && ay < 5.5);
                if star {
                    rgba[idx..idx + 4].copy_from_slice(&[248, 248, 250, (edge * 255.0) as u8]);
                } else {
                    rgba[idx..idx + 4].copy_from_slice(&[229, 28, 35, (edge * 255.0) as u8]);
                }
            }
        }
    }
    egui::IconData {
        rgba,
        width: size as u32,
        height: size as u32,
    }
}

fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    // Load crisp native UI fonts on Windows (falls back cleanly to egui built-ins elsewhere).
    #[cfg(windows)]
    let ui_regular_candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\SegUIVar.ttf",
    ];
    #[cfg(not(windows))]
    let ui_regular_candidates = [
        "/usr/share/fonts/TTF/Inter-Regular.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    ];

    #[cfg(windows)]
    let ui_bold_candidates = [
        r"C:\Windows\Fonts\seguisb.ttf",
        r"C:\Windows\Fonts\segoeuib.ttf",
        r"C:\Windows\Fonts\segoeui.ttf",
    ];
    #[cfg(not(windows))]
    let ui_bold_candidates = [
        "/usr/share/fonts/TTF/Inter-SemiBold.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
    ];

    #[cfg(windows)]
    let mono_candidates = [
        r"C:\Windows\Fonts\CascadiaMono.ttf",
        r"C:\Windows\Fonts\consola.ttf",
    ];
    #[cfg(not(windows))]
    let mono_candidates = ["/usr/share/fonts/TTF/JetBrainsMono-Regular.ttf"];

    let mut reg_key = None;
    for path in ui_regular_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("winimate_ui".to_owned(), FontData::from_owned(bytes).into());
            reg_key = Some("winimate_ui".to_owned());
            break;
        }
    }
    if let Some(ref key) = reg_key {
        if let Some(fam) = fonts.families.get_mut(&FontFamily::Proportional) {
            fam.insert(0, key.clone());
        }
    }

    let mut bold_key = None;
    for path in ui_bold_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("winimate_ui_bold".to_owned(), FontData::from_owned(bytes).into());
            bold_key = Some("winimate_ui_bold".to_owned());
            break;
        }
    }
    let mut bold_list = Vec::new();
    if let Some(k) = bold_key {
        bold_list.push(k);
    }
    if let Some(k) = reg_key {
        bold_list.push(k);
    }
    if let Some(fallback) = fonts.families.get(&FontFamily::Proportional) {
        bold_list.extend(fallback.iter().cloned());
    }
    fonts
        .families
        .insert(FontFamily::Name("ui_bold".into()), bold_list);

    for path in mono_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("winimate_mono".to_owned(), FontData::from_owned(bytes).into());
            if let Some(fam) = fonts.families.get_mut(&FontFamily::Monospace) {
                fam.insert(0, "winimate_mono".to_owned());
            }
            break;
        }
    }

    ctx.set_fonts(fonts);
}

pub fn run_settings_window(config_path: PathBuf) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("winimate")
            .with_icon(make_window_icon())
            .with_inner_size([920.0, 700.0])
            .with_min_inner_size([740.0, 540.0]),
        ..Default::default()
    };

    eframe::run_native(
        "winimate",
        options,
        Box::new(move |cc| {
            install_fonts(&cc.egui_ctx);
            apply_visual_theme(&cc.egui_ctx);
            Ok(Box::new(SettingsApp::new(config_path)))
        }),
    )
    .map_err(|e| e.to_string())
}

fn apply_visual_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG_CANVAS;
    visuals.window_fill = BG_CANVAS;
    visuals.extreme_bg_color = BG_SURFACE;
    visuals.faint_bg_color = BG_SURFACE;
    visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.bg_fill = BG_SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.bg_fill = BG_ELEVATED;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(76, 76, 84));
    visuals.widgets.active.bg_fill = ACCENT_HOVER;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.window_corner_radius = CornerRadius::same(12);
    style.visuals = visuals;
    style.spacing.button_padding = Vec2::new(14.0, 6.0);
    style.spacing.scroll.bar_width = 6.0;
    style.spacing.scroll.bar_inner_margin = 4.0;
    style.spacing.scroll.floating_allocated_width = 6.0;
    ctx.set_style(style);
}

struct SettingsApp {
    config_path: PathBuf,
    config: Config,
    page: NavPage,
    selected_metric: usize,
    last_metric_style: EffectStyle,
    runtime_metric: usize,
    autostart_enabled: bool,
    exclude_input: String,
    status_note: String,
}

impl SettingsApp {
    fn new(config_path: PathBuf) -> Self {
        let config = Config::load_or_default(&config_path);
        let eff = config.effective_style();
        Self {
            config_path,
            config,
            page: NavPage::Effects,
            selected_metric: 0,
            last_metric_style: eff,
            runtime_metric: 0,
            autostart_enabled: crate::platform::is_autostart_enabled(),
            exclude_input: String::new(),
            status_note: "Saved".to_string(),
        }
    }

    fn save(&mut self) {
        match self.config.save_to_path(&self.config_path) {
            Ok(()) => self.status_note = "Saved".to_string(),
            Err(err) => self.status_note = format!("Save failed: {err}"),
        }
    }

    fn trigger_preview(&mut self, mode: &str) {
        self.save();
        let trigger_path = self.config_path.with_file_name("preview.trigger");
        match std::fs::write(&trigger_path, mode) {
            Ok(()) => {
                let style = self.config.effective_style().label();
                self.status_note = format!("Previewing {style} ({mode})");
            }
            Err(err) => self.status_note = format!("Preview failed: {err}"),
        }
    }

    fn render_sidebar(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
            ui.painter().circle_filled(rect.center(), 18.0, ACCENT);
            paint_icon(ui.painter(), rect.center(), 17.0, IconKind::Spark, Color32::WHITE);
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new("winimate").font(bold_font(15.0)).color(TEXT_PRIMARY));
                ui.label(RichText::new("v0.2.3").font(FontId::monospace(10.8)).color(TEXT_MUTED));
            });
        });

        ui.add_space(22.0);
        ui.label(RichText::new("SETTINGS").font(bold_font(10.2)).color(Color32::from_rgb(112, 112, 120)));
        ui.add_space(8.0);

        for (page, icon, label) in [
            (NavPage::Effects, IconKind::Tune, "Effects"),
            (NavPage::Runtime, IconKind::Gauge, "Runtime"),
            (NavPage::Exclusions, IconKind::Shield, "Exclusions"),
        ] {
            let active = self.page == page;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 40.0), Sense::click());
            let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
            let fill = if active {
                ACCENT
            } else if resp.hovered() {
                BG_ELEVATED
            } else {
                Color32::TRANSPARENT
            };
            ui.painter().rect_filled(rect, CornerRadius::same(20), fill);
            paint_icon(
                ui.painter(),
                Pos2::new(rect.left() + 20.0, rect.center().y),
                17.0,
                icon,
                if active { Color32::WHITE } else { TEXT_PRIMARY },
            );
            ui.painter().text(
                Pos2::new(rect.left() + 40.0, rect.center().y),
                Align2::LEFT_CENTER,
                label,
                if active { bold_font(13.5) } else { FontId::proportional(13.5) },
                if active { Color32::WHITE } else { TEXT_PRIMARY },
            );
            if resp.clicked() {
                self.page = page;
            }
            ui.add_space(4.0);
        }

        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            ui.add_space(4.0);
            ui.label(
                RichText::new("Runs in tray when closed")
                    .font(FontId::proportional(11.0))
                    .color(Color32::from_rgb(112, 112, 120)),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                let dot_color = if self.status_note.starts_with("Save failed")
                    || self.status_note.starts_with("Preview failed")
                    || self.status_note.starts_with("Failed")
                {
                    ACCENT
                } else {
                    Color32::from_rgb(76, 198, 126)
                };
                ui.painter().circle_filled(dot.center(), 3.5, dot_color);
                ui.label(
                    RichText::new(&self.status_note)
                        .font(FontId::proportional(11.2))
                        .color(TEXT_MUTED),
                );
            });
        });
    }

    fn render_effects_page(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;

        section_header(ui, IconKind::Science, "Experimental");
        changed |= toggle_row(
            ui,
            IconKind::Science,
            "Show experimental styles",
            Some("Reveal work-in-progress window effects (Burn)."),
            &mut self.config.show_experimental,
        );
        if !self.config.show_experimental && self.config.style.is_experimental() {
            self.config.style = EffectStyle::Smoke;
            changed = true;
        }

        ui.add_space(16.0);
        section_header(ui, IconKind::Fluid, "Window animations");
        changed |= toggle_row(
            ui,
            IconKind::Spark,
            "Enable winimate window animations",
            Some("Applies GPU physics when windows open, drag, minimize, restore, and close."),
            &mut self.config.enabled,
        );

        ui.add_space(12.0);
        let styles: &[EffectStyle] = if self.config.show_experimental {
            &EffectStyle::ALL
        } else {
            &EffectStyle::STABLE
        };
        if style_grid(ui, styles, &mut self.config.style) {
            changed = true;
        }

        let eff = self.config.effective_style();
        if self.last_metric_style != eff {
            self.last_metric_style = eff;
            self.selected_metric = 0;
        }

        ui.add_space(18.0);
        section_header(ui, IconKind::Tune, "Window phases");
        changed |= toggle_row(ui, IconKind::Open, "Opening animation", None, &mut self.config.enable_open);
        ui.add_space(7.0);
        changed |= toggle_row(ui, IconKind::Close, "Closing animation", None, &mut self.config.enable_close);
        ui.add_space(7.0);
        changed |= toggle_row(
            ui,
            IconKind::Drag,
            "Drag & move physics",
            Some("Animate smoke wakes, cloth flutter, swarm chase, or embers while dragging windows."),
            &mut self.config.enable_move,
        );
        ui.add_space(7.0);
        changed |= toggle_row(ui, IconKind::Minimize, "Minimize animation", None, &mut self.config.enable_minimize);
        ui.add_space(7.0);
        changed |= toggle_row(ui, IconKind::Restore, "Restore animation", None, &mut self.config.enable_restore);

        ui.add_space(18.0);
        match eff {
            EffectStyle::Smoke => {
                section_header(ui, IconKind::Smoke, "Smoke parameters");
                let s = &mut self.config.smoke;
                let mut fields = [
                    MetricField {
                        label: "Strength",
                        display: format!("{:.2}", s.strength),
                        value: s.strength,
                        min: 0.0,
                        max: 1.5,
                        step: 0.05,
                        hint: "How readily a moving window unravels into billowing smoke.",
                    },
                    MetricField {
                        label: "Turbulence",
                        display: format!("{}%", (s.turbulence * 100.0).round() as i32),
                        value: s.turbulence,
                        min: 0.0,
                        max: 1.0,
                        step: 0.05,
                        hint: "Strength of rolling eddies, vortices, and curling wisps.",
                    },
                    MetricField {
                        label: "Trail",
                        display: format!("{}%", (s.trail * 100.0).round() as i32),
                        value: s.trail,
                        min: 0.0,
                        max: 1.0,
                        step: 0.05,
                        hint: "How long window-tinted smoke lingers before dissipating.",
                    },
                    MetricField {
                        label: "Density",
                        display: format!("{:.2}", s.density),
                        value: s.density,
                        min: 0.25,
                        max: 2.0,
                        step: 0.05,
                        hint: "Optical thickness and self-shadowing of the smoke plume.",
                    },
                ];
                if let Some((idx, val)) = metric_tuner(ui, &mut fields, &mut self.selected_metric) {
                    match idx {
                        0 => s.strength = val,
                        1 => s.turbulence = val,
                        2 => s.trail = val,
                        _ => s.density = val,
                    }
                    changed = true;
                }
            }
            EffectStyle::Cloth => {
                section_header(ui, IconKind::Cloth, "Cloth parameters");
                let c = &mut self.config.cloth;
                let mut fields = [
                    MetricField {
                        label: "Open time",
                        display: format!("{} ms", c.open_duration_ms),
                        value: c.open_duration_ms as f32,
                        min: 150.0,
                        max: 3000.0,
                        step: 50.0,
                        hint: "Duration of the opening Cloth curtain animation in milliseconds.",
                    },
                    MetricField {
                        label: "Close time",
                        display: format!("{} ms", c.close_duration_ms),
                        value: c.close_duration_ms as f32,
                        min: 150.0,
                        max: 3000.0,
                        step: 50.0,
                        hint: "Duration of the closing Cloth glide animation in milliseconds.",
                    },
                    MetricField {
                        label: "Flutter",
                        display: format!("{}%", (c.flutter * 100.0).round() as i32),
                        value: c.flutter,
                        min: 0.0,
                        max: 1.0,
                        step: 0.05,
                        hint: "Strength of wind gusts and traveling ripples across the 3D sheet.",
                    },
                    MetricField {
                        label: "Shading",
                        display: format!("{}%", (c.shading * 100.0).round() as i32),
                        value: c.shading,
                        min: 0.0,
                        max: 1.0,
                        step: 0.05,
                        hint: "Light and shadow contrast across folded fabric.",
                    },
                    MetricField {
                        label: "Shine",
                        display: format!("{}%", (c.shine * 100.0).round() as i32),
                        value: c.shine,
                        min: 0.0,
                        max: 1.0,
                        step: 0.05,
                        hint: "Specular highlight strength along fold crests.",
                    },
                    MetricField {
                        label: "Gravity",
                        display: format!("{:.2}", c.gravity),
                        value: c.gravity,
                        min: 0.2,
                        max: 3.0,
                        step: 0.1,
                        hint: "Downward pull on the hanging cloth.",
                    },
                ];
                if let Some((idx, val)) = metric_tuner(ui, &mut fields, &mut self.selected_metric) {
                    match idx {
                        0 => c.open_duration_ms = val.round() as u32,
                        1 => c.close_duration_ms = val.round() as u32,
                        2 => c.flutter = val,
                        3 => c.shading = val,
                        4 => c.shine = val,
                        _ => c.gravity = val,
                    }
                    changed = true;
                }
            }
            EffectStyle::Swarm => {
                section_header(ui, IconKind::Swarm, "Swarm options");
                changed |= choice_row(
                    ui,
                    IconKind::Swarm,
                    "Creature sprite",
                    &[
                        (SwarmSprite::Beetle, "Beetle"),
                        (SwarmSprite::Moth, "Moth"),
                        (SwarmSprite::Swift, "Swift"),
                    ],
                    &mut self.config.swarm.sprite,
                );
                ui.add_space(10.0);
                let sw = &mut self.config.swarm;
                let mut fields = [
                    MetricField {
                        label: "Creatures",
                        display: format!("{}", sw.count),
                        value: sw.count as f32,
                        min: 12.0,
                        max: 400.0,
                        step: 10.0,
                        hint: "Number of window pieces and creatures carrying each window.",
                    },
                    MetricField {
                        label: "Speed",
                        display: format!("{} px/s", sw.speed.round() as i32),
                        value: sw.speed,
                        min: 200.0,
                        max: 6000.0,
                        step: 100.0,
                        hint: "Travel speed in pixels per second.",
                    },
                    MetricField {
                        label: "Agility",
                        display: format!("{}%", (sw.agility * 100.0).round() as i32),
                        value: sw.agility,
                        min: 0.0,
                        max: 1.0,
                        step: 0.05,
                        hint: "How quickly creatures turn and accelerate toward their destination.",
                    },
                    MetricField {
                        label: "Settling",
                        display: format!("{}%", (sw.settling * 100.0).round() as i32),
                        value: sw.settling,
                        min: 0.0,
                        max: 1.0,
                        step: 0.05,
                        hint: "How smoothly creatures decelerate and snap pieces into place.",
                    },
                    MetricField {
                        label: "Wander",
                        display: format!("{}%", (sw.wander * 100.0).round() as i32),
                        value: sw.wander,
                        min: 0.0,
                        max: 1.0,
                        step: 0.05,
                        hint: "Organic weaving along creature flight paths.",
                    },
                    MetricField {
                        label: "Stagger",
                        display: format!("{:.2}", sw.stagger),
                        value: sw.stagger,
                        min: 0.0,
                        max: 0.85,
                        step: 0.05,
                        hint: "Spread between creature departures and arrivals.",
                    },
                ];
                if let Some((idx, val)) = metric_tuner(ui, &mut fields, &mut self.selected_metric) {
                    match idx {
                        0 => sw.count = val.round() as u32,
                        1 => sw.speed = val,
                        2 => sw.agility = val,
                        3 => sw.settling = val,
                        4 => sw.wander = val,
                        _ => sw.stagger = val,
                    }
                    changed = true;
                }
            }
            EffectStyle::Burn => {
                section_header(ui, IconKind::Burn, "Burn options");
                changed |= choice_row(
                    ui,
                    IconKind::Burn,
                    "Closing style",
                    &[
                        (BurnClosingStyle::Curl, "Curl"),
                        (BurnClosingStyle::Consume, "Consume"),
                    ],
                    &mut self.config.burn.closing_style,
                );
                ui.add_space(7.0);
                changed |= choice_row(
                    ui,
                    IconKind::Smoke,
                    "Debris direction",
                    &[
                        (BurnDebrisDirection::Natural, "Natural"),
                        (BurnDebrisDirection::Fall, "Fall"),
                        (BurnDebrisDirection::Rise, "Rise"),
                        (BurnDebrisDirection::Wind, "Wind"),
                    ],
                    &mut self.config.burn.debris_direction,
                );
                ui.add_space(10.0);
                let b = &mut self.config.burn;
                let mut fields = [
                    MetricField {
                        label: "Close time",
                        display: format!("{} ms", b.close_duration_ms),
                        value: b.close_duration_ms as f32,
                        min: 150.0,
                        max: 3000.0,
                        step: 50.0,
                        hint: "Duration of the closing Burn animation in milliseconds.",
                    },
                    MetricField {
                        label: "Asymmetry",
                        display: format!("{}%", (b.variation * 100.0).round() as i32),
                        value: b.variation,
                        min: 0.0,
                        max: 1.0,
                        step: 0.05,
                        hint: "How unevenly the fire front spreads across each window.",
                    },
                    MetricField {
                        label: "Embers",
                        display: format!("{}%", (b.ember_density * 100.0).round() as i32),
                        value: b.ember_density,
                        min: 0.0,
                        max: 1.0,
                        step: 0.05,
                        hint: "Amount of glowing embers emitted along the char line.",
                    },
                    MetricField {
                        label: "Fragments",
                        display: format!("{}%", (b.fragment_density * 100.0).round() as i32),
                        value: b.fragment_density,
                        min: 0.0,
                        max: 1.0,
                        step: 0.05,
                        hint: "Number of torn, charred window flakes breaking away.",
                    },
                ];
                if let Some((idx, val)) = metric_tuner(ui, &mut fields, &mut self.selected_metric) {
                    match idx {
                        0 => b.close_duration_ms = val.round() as u32,
                        1 => b.variation = val,
                        2 => b.ember_density = val,
                        _ => b.fragment_density = val,
                    }
                    changed = true;
                }
            }
        }
        changed
    }

    fn render_runtime_page(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        section_header(ui, IconKind::Spark, "Startup");
        let prev_auto = self.autostart_enabled;
        toggle_row(
            ui,
            IconKind::Spark,
            "Start winimate when Windows starts",
            Some("Launches silently in the system tray when you sign in (HKCU Run key)."),
            &mut self.autostart_enabled,
        );
        if self.autostart_enabled != prev_auto {
            match crate::platform::set_autostart_enabled(self.autostart_enabled) {
                Ok(()) => {
                    self.status_note = if self.autostart_enabled {
                        "Auto-start enabled".to_string()
                    } else {
                        "Auto-start disabled".to_string()
                    };
                }
                Err(err) => {
                    self.autostart_enabled = prev_auto;
                    self.status_note = err;
                }
            }
        }

        ui.add_space(16.0);
        section_header(ui, IconKind::Gauge, "Performance & compatibility");
        changed |= toggle_row(
            ui,
            IconKind::Layers,
            "Pause automatically for fullscreen games",
            Some("Skips animations when the foreground window fills a monitor."),
            &mut self.config.skip_fullscreen_games,
        );
        ui.add_space(7.0);
        changed |= toggle_row(
            ui,
            IconKind::Shield,
            "Best-effort hide real window during open",
            Some("Temporarily sets alpha=0 on non-elevated windows only; restored automatically."),
            &mut self.config.best_effort_hide_real_window,
        );

        ui.add_space(12.0);
        let mut fields = [
            MetricField {
                label: "FPS cap",
                display: format!("{} fps", self.config.fps_cap),
                value: self.config.fps_cap as f32,
                min: 30.0,
                max: 240.0,
                step: 15.0,
                hint: "Target frame pacing limit while animating (auto-capped to 60 fps on VMs/software GPUs).",
            },
            MetricField {
                label: "Snapshot cache",
                display: format!("{} MB", self.config.snapshot_cache_mb),
                value: self.config.snapshot_cache_mb as f32,
                min: 16.0,
                max: 512.0,
                step: 16.0,
                hint: "Memory budget for cached foreground window captures used on close/minimize.",
            },
        ];
        if let Some((idx, val)) = metric_tuner(ui, &mut fields, &mut self.runtime_metric) {
            match idx {
                0 => self.config.fps_cap = val.round() as u32,
                _ => self.config.snapshot_cache_mb = val.round() as u32,
            }
            changed = true;
        }

        ui.add_space(16.0);
        egui::Frame::new()
            .fill(BG_SURFACE)
            .corner_radius(CornerRadius::same(14))
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Config file").font(bold_font(13.0)).color(TEXT_PRIMARY));
                ui.add_space(4.0);
                ui.label(RichText::new(self.config_path.display().to_string()).font(FontId::monospace(11.0)).color(TEXT_MUTED));
                if let Ok(exe) = std::env::current_exe() {
                    ui.add_space(12.0);
                    ui.label(RichText::new("Executable").font(bold_font(13.0)).color(TEXT_PRIMARY));
                    ui.add_space(4.0);
                    ui.label(RichText::new(exe.display().to_string()).font(FontId::monospace(11.0)).color(TEXT_MUTED));
                }
            });
        changed
    }

    fn render_exclusions_page(&mut self, ui: &mut egui::Ui) -> bool {
        let mut changed = false;
        section_header(ui, IconKind::Shield, "Excluded processes");
        egui::Frame::new()
            .fill(BG_SURFACE)
            .corner_radius(CornerRadius::same(14))
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Windows belonging to these executables never trigger animations.")
                        .font(FontId::proportional(12.0))
                        .color(TEXT_MUTED),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.exclude_input)
                            .hint_text("example.exe")
                            .desired_width(260.0),
                    );
                    let add_btn = egui::Button::new(RichText::new("Add").font(bold_font(12.5)).color(Color32::WHITE))
                        .fill(ACCENT)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(15))
                        .min_size(Vec2::new(68.0, 30.0));
                    if ui.add(add_btn).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        let name = self.exclude_input.trim().to_ascii_lowercase();
                        if !name.is_empty() && !self.config.excluded_processes.contains(&name) {
                            self.config.excluded_processes.push(name);
                            self.exclude_input.clear();
                            changed = true;
                        }
                    }
                });
                ui.add_space(12.0);
                let mut remove_idx = None;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                    for (i, proc_name) in self.config.excluded_processes.iter().enumerate() {
                        let chip = egui::Button::new(RichText::new(format!("{proc_name}  ×")).font(FontId::monospace(11.5)).color(TEXT_PRIMARY))
                            .fill(BG_ELEVATED)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(15));
                        if ui.add(chip).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            remove_idx = Some(i);
                        }
                    }
                });
                if let Some(i) = remove_idx {
                    self.config.excluded_processes.remove(i);
                    changed = true;
                }
            });
        changed
    }
}

impl eframe::App for SettingsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut changed = false;

        egui::SidePanel::left("winimate_sidebar")
            .exact_width(188.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(BG_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(33, 33, 37)))
                    .inner_margin(egui::Margin::symmetric(14, 16)),
            )
            .show(ctx, |ui| {
                self.render_sidebar(ui);
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG_CANVAS).inner_margin(egui::Margin::symmetric(26, 20)))
            .show(ctx, |ui| {
                // Clean header with uncluttered title and aligned preview pill actions.
                ui.horizontal(|ui| {
                    let title = match self.page {
                        NavPage::Effects => "Window Effects",
                        NavPage::Runtime => "Runtime",
                        NavPage::Exclusions => "Exclusions",
                    };
                    ui.label(
                        RichText::new(title)
                            .font(bold_font(22.0))
                            .color(TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;

                        let close_btn = egui::Button::new(RichText::new("Test Close").font(bold_font(12.5)).color(Color32::WHITE))
                            .fill(ACCENT)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(16))
                            .min_size(Vec2::new(94.0, 32.0));
                        if ui.add(close_btn).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.trigger_preview("close");
                        }

                        let open_btn = egui::Button::new(RichText::new("Test Open").font(bold_font(12.5)).color(TEXT_PRIMARY))
                            .fill(BG_ELEVATED)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(16))
                            .min_size(Vec2::new(88.0, 32.0));
                        if ui.add(open_btn).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.trigger_preview("open");
                        }

                        let drag_btn = egui::Button::new(RichText::new("Test Drag").font(bold_font(12.5)).color(TEXT_PRIMARY))
                            .fill(BG_ELEVATED)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(16))
                            .min_size(Vec2::new(84.0, 32.0));
                        if ui.add(drag_btn).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.trigger_preview("drag");
                        }
                    });
                });

                ui.add_space(16.0);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    changed |= match self.page {
                        NavPage::Effects => self.render_effects_page(ui),
                        NavPage::Runtime => self.render_runtime_page(ui),
                        NavPage::Exclusions => self.render_exclusions_page(ui),
                    };
                    ui.add_space(20.0);
                });
            });

        if changed {
            self.save();
        }
    }
}
