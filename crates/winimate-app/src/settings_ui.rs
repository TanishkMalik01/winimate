use std::path::PathBuf;

use eframe::egui::{self, Color32, CornerRadius, FontId, RichText, Stroke};
use winimate_core::config::SwarmSprite;
use winimate_core::{Config, EffectStyle};

// Utilitarian hardware palette: matte charcoal canvas, warm stone surfaces,
// crisp 1px borders, off-white ink, and a single vermilion accent.
const BG_CANVAS: Color32 = Color32::from_rgb(24, 24, 22);
const BG_SURFACE: Color32 = Color32::from_rgb(33, 33, 30);
const BG_ACTIVE: Color32 = Color32::from_rgb(44, 42, 38);
const BORDER: Color32 = Color32::from_rgb(56, 55, 50);
const TEXT_PRIMARY: Color32 = Color32::from_rgb(241, 239, 234);
const TEXT_MUTED: Color32 = Color32::from_rgb(156, 153, 145);
const ACCENT: Color32 = Color32::from_rgb(224, 79, 43);

pub fn run_settings_window(config_path: PathBuf) -> Result<(), String> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("winimate — Settings")
            .with_inner_size([620.0, 680.0])
            .with_min_inner_size([500.0, 520.0]),
        ..Default::default()
    };

    eframe::run_native(
        "winimate",
        options,
        Box::new(move |cc| {
            apply_visual_theme(&cc.egui_ctx);
            Ok(Box::new(SettingsApp::new(config_path)))
        }),
    )
    .map_err(|e| e.to_string())
}

fn apply_visual_theme(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG_CANVAS;
    visuals.window_fill = BG_CANVAS;
    visuals.extreme_bg_color = BG_SURFACE;
    visuals.faint_bg_color = BG_SURFACE;
    visuals.widgets.noninteractive.bg_fill = BG_SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.bg_fill = BG_SURFACE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.bg_fill = BG_ACTIVE;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.bg_fill = ACCENT;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.selection.bg_fill = ACCENT;
    visuals.selection.stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.window_corner_radius = CornerRadius::same(4);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(3);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(3);
    visuals.widgets.active.corner_radius = CornerRadius::same(3);
    ctx.set_visuals(visuals);
}

struct SettingsApp {
    config_path: PathBuf,
    config: Config,
    exclude_input: String,
    status_note: String,
    dirty: bool,
}

impl SettingsApp {
    fn new(config_path: PathBuf) -> Self {
        let config = Config::load_or_default(&config_path);
        Self {
            config_path,
            config,
            exclude_input: String::new(),
            status_note: String::new(),
            dirty: false,
        }
    }

    fn save(&mut self) {
        match self.config.save_to_path(&self.config_path) {
            Ok(()) => {
                self.dirty = false;
                self.status_note = "Saved to config.toml".to_string();
            }
            Err(err) => {
                self.status_note = format!("Save failed: {err}");
            }
        }
    }

    fn trigger_preview(&mut self) {
        self.save();
        let trigger_path = self.config_path.with_file_name("preview.trigger");
        match std::fs::write(&trigger_path, "close") {
            Ok(()) => self.status_note = format!("Previewing {}", self.config.style.label()),
            Err(err) => self.status_note = format!("Preview trigger failed: {err}"),
        }
    }

    fn section_frame() -> egui::Frame {
        egui::Frame::new()
            .fill(BG_SURFACE)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(egui::Margin::same(14))
    }
}

impl eframe::App for SettingsApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let mut changed = false;
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG_CANVAS).inner_margin(egui::Margin::same(18)))
            .show(ctx, |ui| {
                // Header
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            RichText::new("winimate")
                                .font(FontId::proportional(24.0))
                                .color(TEXT_PRIMARY)
                                .strong(),
                        );
                        ui.label(
                            RichText::new("Closing this window keeps winimate running in the tray.")
                                .size(12.5)
                                .color(TEXT_MUTED),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let save_btn = egui::Button::new(
                            RichText::new(if self.dirty { "Save" } else { "Saved" })
                                .color(TEXT_PRIMARY),
                        )
                        .fill(if self.dirty { ACCENT } else { BG_ACTIVE })
                        .stroke(Stroke::new(1.0_f32, if self.dirty { ACCENT } else { BORDER }));
                        if ui.add(save_btn).clicked() {
                            self.save();
                        }
                        let test_btn = egui::Button::new(
                            RichText::new("Test effect").color(TEXT_PRIMARY),
                        )
                        .fill(ACCENT)
                        .stroke(Stroke::new(1.0_f32, ACCENT));
                        if ui.add(test_btn).clicked() {
                            self.trigger_preview();
                        }
                    });
                });

                if !self.status_note.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(&self.status_note)
                            .font(FontId::monospace(11.0))
                            .color(TEXT_MUTED),
                    );
                }

                ui.add_space(12.0);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    // Style picker first so it is immediately visible on open
                    Self::section_frame().show(ui, |ui| {
                        ui.label(RichText::new("STYLE").font(FontId::monospace(11.0)).color(TEXT_MUTED));
                        ui.add_space(6.0);
                        for style in EffectStyle::ALL {
                            let selected = self.config.style == style;
                            let width = ui.available_width();
                            let desired = egui::vec2(width, 42.0);
                            let (rect, response) = ui.allocate_exact_size(desired, egui::Sense::click());
                            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                            let hovered = response.hovered();
                            let fill = if selected {
                                BG_ACTIVE
                            } else if hovered {
                                Color32::from_rgb(38, 37, 34)
                            } else {
                                BG_CANVAS
                            };
                            let stroke_color = if selected || hovered { ACCENT } else { BORDER };
                            ui.painter().rect(
                                rect,
                                CornerRadius::same(3),
                                fill,
                                Stroke::new(1.0_f32, stroke_color),
                                egui::StrokeKind::Inside,
                            );
                            let title_pos = egui::pos2(rect.left() + 12.0, rect.center().y);
                            ui.painter().text(
                                title_pos,
                                egui::Align2::LEFT_CENTER,
                                style.label(),
                                FontId::proportional(14.5),
                                if selected { ACCENT } else { TEXT_PRIMARY },
                            );
                            let summary_pos = egui::pos2(rect.left() + 92.0, rect.center().y);
                            ui.painter().text(
                                summary_pos,
                                egui::Align2::LEFT_CENTER,
                                style.summary(),
                                FontId::proportional(12.0),
                                TEXT_MUTED,
                            );
                            let badge = if selected { "ACTIVE" } else { "SELECT" };
                            ui.painter().text(
                                egui::pos2(rect.right() - 12.0, rect.center().y),
                                egui::Align2::RIGHT_CENTER,
                                badge,
                                FontId::monospace(10.5),
                                if selected { ACCENT } else { TEXT_MUTED },
                            );
                            if response.clicked() && !selected {
                                self.config.style = style;
                                changed = true;
                            }
                            ui.add_space(4.0);
                        }
                    });

                    ui.add_space(12.0);

                    // Global switches
                    Self::section_frame().show(ui, |ui| {
                        ui.label(RichText::new("RUNTIME").font(FontId::monospace(11.0)).color(TEXT_MUTED));
                        ui.add_space(6.0);
                        changed |= ui.checkbox(&mut self.config.enabled, "Enable animations").changed();
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            changed |= ui.checkbox(&mut self.config.enable_open, "Open").changed();
                            changed |= ui.checkbox(&mut self.config.enable_close, "Close").changed();
                            changed |= ui.checkbox(&mut self.config.enable_minimize, "Minimize").changed();
                            changed |= ui.checkbox(&mut self.config.enable_restore, "Restore").changed();
                        });
                        ui.add_space(6.0);
                        changed |= ui
                            .checkbox(
                                &mut self.config.skip_fullscreen_games,
                                "Pause automatically for fullscreen games",
                            )
                            .changed();
                        changed |= ui
                            .checkbox(
                                &mut self.config.best_effort_hide_real_window,
                                "Best-effort hide real window during open (non-elevated only)",
                            )
                            .changed();
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("FPS cap");
                            changed |= ui.add(egui::Slider::new(&mut self.config.fps_cap, 30..=240)).changed();
                        });
                        ui.horizontal(|ui| {
                            ui.label("Snapshot cache (MB)");
                            changed |= ui
                                .add(egui::Slider::new(&mut self.config.snapshot_cache_mb, 16..=512))
                                .changed();
                        });
                    });

                    ui.add_space(12.0);

                    // Active style tuning
                    Self::section_frame().show(ui, |ui| {
                        ui.label(
                            RichText::new(format!("{} PARAMETERS", self.config.style.label().to_uppercase()))
                                .font(FontId::monospace(11.0))
                                .color(TEXT_MUTED),
                        );
                        ui.add_space(8.0);
                        match self.config.style {
                            EffectStyle::Burn => {
                                let b = &mut self.config.burn;
                                changed |= ui.add(egui::Slider::new(&mut b.open_duration_ms, 150..=2500).text("Open (ms)")).changed();
                                changed |= ui.add(egui::Slider::new(&mut b.close_duration_ms, 150..=3000).text("Close (ms)")).changed();
                                changed |= ui.add(egui::Slider::new(&mut b.variation, 0.0..=1.0).text("Asymmetry")).changed();
                                changed |= ui.add(egui::Slider::new(&mut b.ember_density, 0.0..=2.0).text("Ember density")).changed();
                                changed |= ui.add(egui::Slider::new(&mut b.wind_strength, 0.0..=600.0).text("Wind")).changed();
                                changed |= ui.add(egui::Slider::new(&mut b.gravity_strength, 0.0..=900.0).text("Gravity")).changed();
                            }
                            EffectStyle::Cloth => {
                                let c = &mut self.config.cloth;
                                changed |= ui.add(egui::Slider::new(&mut c.open_duration_ms, 150..=2500).text("Open (ms)")).changed();
                                changed |= ui.add(egui::Slider::new(&mut c.close_duration_ms, 150..=2500).text("Close (ms)")).changed();
                                changed |= ui.add(egui::Slider::new(&mut c.strength, 0.0..=1.5).text("Strength")).changed();
                                changed |= ui.add(egui::Slider::new(&mut c.flutter, 0.0..=1.5).text("Flutter")).changed();
                                changed |= ui.add(egui::Slider::new(&mut c.shading, 0.0..=1.0).text("Shading")).changed();
                                changed |= ui.add(egui::Slider::new(&mut c.shine, 0.0..=1.0).text("Sheen")).changed();
                                changed |= ui.add(egui::Slider::new(&mut c.gravity, 0.0..=2.5).text("Gravity")).changed();
                            }
                            EffectStyle::Smoke => {
                                let s = &mut self.config.smoke;
                                changed |= ui.add(egui::Slider::new(&mut s.open_duration_ms, 150..=2500).text("Open (ms)")).changed();
                                changed |= ui.add(egui::Slider::new(&mut s.close_duration_ms, 150..=2500).text("Close (ms)")).changed();
                                changed |= ui.add(egui::Slider::new(&mut s.strength, 0.0..=2.0).text("Lift strength")).changed();
                                changed |= ui.add(egui::Slider::new(&mut s.turbulence, 0.0..=2.0).text("Turbulence")).changed();
                                changed |= ui.add(egui::Slider::new(&mut s.density, 0.1..=2.0).text("Density")).changed();
                            }
                            EffectStyle::Swarm => {
                                let sw = &mut self.config.swarm;
                                ui.horizontal(|ui| {
                                    ui.label("Sprite");
                                    for sp in SwarmSprite::ALL {
                                        if ui.selectable_label(sw.sprite == sp, sp.label()).clicked() {
                                            sw.sprite = sp;
                                            changed = true;
                                        }
                                    }
                                });
                                changed |= ui.add(egui::Slider::new(&mut sw.open_duration_ms, 150..=2500).text("Open (ms)")).changed();
                                changed |= ui.add(egui::Slider::new(&mut sw.close_duration_ms, 150..=2500).text("Close (ms)")).changed();
                                changed |= ui.add(egui::Slider::new(&mut sw.count, 24..=600).text("Agents")).changed();
                                changed |= ui.add(egui::Slider::new(&mut sw.speed, 300.0..=5000.0).text("Speed")).changed();
                                changed |= ui.add(egui::Slider::new(&mut sw.stagger, 0.0..=0.85).text("Stagger")).changed();
                                changed |= ui.add(egui::Slider::new(&mut sw.cohesion, 0.0..=1.0).text("Cohesion")).changed();
                                changed |= ui.add(egui::Slider::new(&mut sw.separation, 0.0..=1.0).text("Separation")).changed();
                                changed |= ui.add(egui::Slider::new(&mut sw.wander, 0.0..=1.0).text("Wander")).changed();
                            }
                        }
                    });

                    ui.add_space(12.0);

                    // Excluded executables
                    Self::section_frame().show(ui, |ui| {
                        ui.label(RichText::new("EXCLUDED PROCESSES").font(FontId::monospace(11.0)).color(TEXT_MUTED));
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.exclude_input)
                                    .hint_text("example.exe")
                                    .desired_width(220.0),
                            );
                            if ui.button("Add").clicked() {
                                let name = self.exclude_input.trim().to_ascii_lowercase();
                                if !name.is_empty() && !self.config.excluded_processes.contains(&name) {
                                    self.config.excluded_processes.push(name);
                                    self.exclude_input.clear();
                                    changed = true;
                                }
                            }
                        });
                        ui.add_space(6.0);
                        let mut remove_idx = None;
                        ui.horizontal_wrapped(|ui| {
                            for (i, proc_name) in self.config.excluded_processes.iter().enumerate() {
                                if ui.small_button(format!("{proc_name}  x")).clicked() {
                                    remove_idx = Some(i);
                                }
                            }
                        });
                        if let Some(i) = remove_idx {
                            self.config.excluded_processes.remove(i);
                            changed = true;
                        }
                    });

                    ui.add_space(10.0);
                    ui.label(
                        RichText::new(format!("Config: {}", self.config_path.display()))
                            .font(FontId::monospace(10.5))
                            .color(TEXT_MUTED),
                    );
                });
            });

        if changed {
            self.save();
        }
    }
}
