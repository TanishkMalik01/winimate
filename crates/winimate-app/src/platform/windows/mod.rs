mod capture;
mod hide;
mod hooks;
mod overlay;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIconBuilder};
use winimate_core::clock::AnimationClock;
use winimate_core::{create_effect, Config, EffectStyle, Phase, SnapshotCache, WindowEffect, WindowRect};
use winimate_render::DrawItem;
use windows::core::w;
use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetForegroundWindow, PeekMessageW, TranslateMessage, MSG, PM_REMOVE,
};

use self::capture::{capture_window, get_window_rect};
use self::hide::WindowHider;
use self::hooks::is_fullscreen_window;
use self::overlay::OverlayWindow;
use crate::platform::launch_settings_subprocess;

struct ActiveAnim {
    hwnd: isize,
    effect: Box<dyn WindowEffect>,
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    hid_real: bool,
}

struct MutexGuard(HANDLE);
impl Drop for MutexGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn acquire_single_instance() -> Result<MutexGuard, String> {
    unsafe {
        let handle = CreateMutexW(None, true, w!("Global\\WinimateSingleInstance"))
            .map_err(|e| e.to_string())?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            return Err("winimate is already running".to_string());
        }
        Ok(MutexGuard(handle))
    }
}

fn make_tray_icon() -> Result<Icon, String> {
    // 16x16 crimson geometric icon matching the redesigned Style Picker.
    let size = 16usize;
    let mut rgba = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let idx = (y * size + x) * 4;
            let dx = x as f32 - 7.5;
            let dy = y as f32 - 7.5;
            let dist = (dx * dx + dy * dy).sqrt();
            if dist <= 6.8 {
                let spark = ((x == y || x + y == size - 1) && (5..=10).contains(&x) && (5..=10).contains(&y))
                    || ((x == 7 || x == 8) && (4..=11).contains(&y));
                let px = if spark {
                    [248, 248, 248, 255]
                } else {
                    [229, 28, 35, 255]
                };
                rgba[idx..idx + 4].copy_from_slice(&px);
            }
        }
    }
    Icon::from_rgba(rgba, size as u32, size as u32).map_err(|e| e.to_string())
}

fn build_preview_rgba(width: u32, height: u32) -> Vec<u8> {
    // Clean dark desktop app mockup so Smoke/Cloth/Swarm/Burn previews showcase color and depth.
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            let border = x == 0 || y == 0 || x == width - 1 || y == height - 1;
            let title_bar = y < 40;
            let sidebar = y >= 40 && x < 148;
            let close_dot = (13..=27).contains(&y) && (width - 30..=width - 16).contains(&x);
            let min_dot = (13..=27).contains(&y) && (width - 54..=width - 40).contains(&x);
            let card1 = (64..156).contains(&y) && (176..width - 28).contains(&x);
            let card2 = (176..height - 28).contains(&y) && (176..340).contains(&x);
            let card3 = (176..height - 28).contains(&y) && (356..width - 28).contains(&x);
            let nav_active = (68..98).contains(&y) && (16..132).contains(&x);
            let nav_row = ((116..130).contains(&y) || (146..160).contains(&y) || (176..190).contains(&y))
                && (22..118).contains(&x);
            let hero_bar = (88..106).contains(&y) && (196..width - 110).contains(&x);
            let sub_bar = (118..130).contains(&y) && (196..width - 180).contains(&x);
            let accent_chip = (200..226).contains(&y) && (196..292).contains(&x);
            let chart_bar = (242..height - 46).contains(&y)
                && ((378..396).contains(&x)
                    || (406..424).contains(&x) && y >= 218
                    || (434..452).contains(&x) && y >= 200
                    || (462..480).contains(&x) && y >= 232);

            let px = if border {
                [54, 54, 58, 255]
            } else if close_dot {
                [229, 28, 35, 255]
            } else if min_dot {
                [76, 76, 82, 255]
            } else if title_bar {
                [29, 29, 32, 255]
            } else if nav_active || accent_chip {
                [229, 28, 35, 255]
            } else if nav_row {
                [74, 74, 80, 255]
            } else if sidebar {
                [22, 22, 25, 255]
            } else if hero_bar {
                [238, 238, 240, 255]
            } else if sub_bar {
                [130, 130, 138, 255]
            } else if chart_bar {
                [229, 64, 52, 255]
            } else if card1 || card2 || card3 {
                [36, 36, 40, 255]
            } else {
                [18, 18, 20, 255]
            };
            rgba[idx..idx + 4].copy_from_slice(&px);
        }
    }
    rgba
}

fn sync_tray(
    config: &Config,
    toggle_item: &CheckMenuItem,
    cloth_item: &CheckMenuItem,
    swarm_item: &CheckMenuItem,
    smoke_item: &CheckMenuItem,
    burn_item: &CheckMenuItem,
) {
    let eff = config.effective_style();
    toggle_item.set_checked(config.enabled);
    cloth_item.set_checked(eff == EffectStyle::Cloth);
    swarm_item.set_checked(eff == EffectStyle::Swarm);
    smoke_item.set_checked(eff == EffectStyle::Smoke);
    burn_item.set_checked(eff == EffectStyle::Burn);
    burn_item.set_enabled(config.show_experimental);
}

pub fn run_daemon(config_path: PathBuf, open_picker: bool) -> Result<(), String> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let _instance = match acquire_single_instance() {
        Ok(guard) => guard,
        Err(_) if open_picker => {
            launch_settings_subprocess(&config_path);
            return Ok(());
        }
        Err(err) => return Err(err),
    };

    let mut config = Config::load_or_default(&config_path);
    if let Err(err) = config.save_to_path(&config_path) {
        log::warn!("Initial config save failed: {err}");
    }
    let mut last_cfg_bytes = std::fs::read(&config_path).ok();
    let trigger_path = config_path.with_file_name("preview.trigger");

    let mut overlay = OverlayWindow::new()?;
    let mut cache = SnapshotCache::new(config.snapshot_cache_mb);
    let mut hider = WindowHider::new();
    let mut active: Vec<ActiveAnim> = Vec::new();
    let mut last_events: HashMap<(isize, u8), Instant> = HashMap::new();
    let mut clock = AnimationClock::new();
    let mut seed_counter: u64 = 1;

    // Tray icon & menu
    let menu = Menu::new();
    let settings_item = MenuItem::new("Style Picker...", true, None);
    let test_close_item = MenuItem::new("Test Close", true, None);
    let test_open_item = MenuItem::new("Test Open", true, None);
    let toggle_item = CheckMenuItem::new("Enabled", true, config.enabled, None);
    let cloth_item = CheckMenuItem::new("Cloth", true, false, None);
    let swarm_item = CheckMenuItem::new("Swarm", true, false, None);
    let smoke_item = CheckMenuItem::new("Smoke", true, false, None);
    let burn_item = CheckMenuItem::new("Burn (WIP)", config.show_experimental, false, None);
    let quit_item = MenuItem::new("Quit", true, None);
    let _ = menu.append(&settings_item);
    let _ = menu.append(&test_close_item);
    let _ = menu.append(&test_open_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&toggle_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&cloth_item);
    let _ = menu.append(&swarm_item);
    let _ = menu.append(&smoke_item);
    let _ = menu.append(&burn_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&quit_item);
    sync_tray(&config, &toggle_item, &cloth_item, &swarm_item, &smoke_item, &burn_item);

    let _tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("winimate — click Style Picker to change effects")
        .with_icon(make_tray_icon()?)
        .build()
        .map_err(|e| e.to_string())?;

    let (ev_tx, ev_rx) = mpsc::channel();
    hooks::spawn_hook_thread(ev_tx);

    if open_picker {
        launch_settings_subprocess(&config_path);
    }

    let mut last_fg_snap = Instant::now() - Duration::from_secs(10);
    let mut last_cfg_check = Instant::now();
    let menu_rx = MenuEvent::receiver();
    let mut running = true;

    let spawn_preview = |overlay: &OverlayWindow,
                         config: &Config,
                         phase: Phase,
                         active: &mut Vec<ActiveAnim>,
                         clock: &mut AnimationClock,
                         seed_counter: &mut u64| {
        let (ox, oy) = overlay.origin();
        let (vw, vh) = overlay.size();
        let pw = 540u32;
        let ph = 340u32;
        let rgba = build_preview_rgba(pw, ph);
        let texture = overlay.renderer().upload_rgba_texture(pw, ph, &rgba);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let rect = WindowRect::new(
            ox + ((vw - pw as f32) * 0.5).max(0.0),
            oy + ((vh - ph as f32) * 0.5).max(0.0),
            pw as f32,
            ph as f32,
            1.0,
        );
        *seed_counter = seed_counter.wrapping_add(1);
        let style = config.effective_style();
        let effect = create_effect(style, phase, rect, config, *seed_counter);
        active.retain(|a| a.hwnd != -1);
        active.push(ActiveAnim {
            hwnd: -1,
            effect,
            _texture: texture,
            view,
            hid_real: false,
        });
        clock.reset();
    };

    while running {
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        while let Ok(ev) = menu_rx.try_recv() {
            let id = ev.id();
            if id == quit_item.id() {
                running = false;
            } else if id == settings_item.id() {
                launch_settings_subprocess(&config_path);
            } else if id == test_close_item.id() {
                spawn_preview(&overlay, &config, Phase::Close, &mut active, &mut clock, &mut seed_counter);
            } else if id == test_open_item.id() {
                spawn_preview(&overlay, &config, Phase::Open, &mut active, &mut clock, &mut seed_counter);
            } else if id == toggle_item.id() {
                config.enabled = !config.enabled;
                sync_tray(&config, &toggle_item, &cloth_item, &swarm_item, &smoke_item, &burn_item);
                if let Err(err) = config.save_to_path(&config_path) {
                    log::warn!("Config save failed: {err}");
                }
                last_cfg_bytes = std::fs::read(&config_path).ok();
            } else {
                let next_style = if id == cloth_item.id() {
                    Some(EffectStyle::Cloth)
                } else if id == swarm_item.id() {
                    Some(EffectStyle::Swarm)
                } else if id == smoke_item.id() {
                    Some(EffectStyle::Smoke)
                } else if id == burn_item.id() && config.show_experimental {
                    Some(EffectStyle::Burn)
                } else {
                    None
                };
                if let Some(style) = next_style {
                    config.style = style;
                    sync_tray(&config, &toggle_item, &cloth_item, &swarm_item, &smoke_item, &burn_item);
                    if let Err(err) = config.save_to_path(&config_path) {
                        log::warn!("Config save failed: {err}");
                    }
                    last_cfg_bytes = std::fs::read(&config_path).ok();
                }
            }
        }

        // Hot-reload config.toml by content bytes and handle preview triggers.
        if last_cfg_check.elapsed() >= Duration::from_millis(180) {
            last_cfg_check = Instant::now();
            if trigger_path.exists() {
                let mode = std::fs::read_to_string(&trigger_path).unwrap_or_default();
                let _ = std::fs::remove_file(&trigger_path);
                config = Config::load_or_default(&config_path);
                last_cfg_bytes = std::fs::read(&config_path).ok();
                cache.set_budget_mb(config.snapshot_cache_mb);
                sync_tray(&config, &toggle_item, &cloth_item, &swarm_item, &smoke_item, &burn_item);
                let phase = if mode.trim().eq_ignore_ascii_case("open") {
                    Phase::Open
                } else {
                    Phase::Close
                };
                spawn_preview(&overlay, &config, phase, &mut active, &mut clock, &mut seed_counter);
            } else if let Ok(cur_bytes) = std::fs::read(&config_path) {
                if last_cfg_bytes.as_deref() != Some(cur_bytes.as_slice()) {
                    last_cfg_bytes = Some(cur_bytes);
                    config = Config::load_or_default(&config_path);
                    cache.set_budget_mb(config.snapshot_cache_mb);
                    sync_tray(&config, &toggle_item, &cloth_item, &swarm_item, &smoke_item, &burn_item);
                }
            }
        }

        // Refresh foreground window snapshot periodically for close/minimize playback.
        if config.enabled && last_fg_snap.elapsed() >= Duration::from_millis(1200) {
            last_fg_snap = Instant::now();
            let fg = unsafe { GetForegroundWindow() };
            if !fg.0.is_null() {
                let raw = fg.0 as isize;
                if let Some(exe) = hooks::process_exe_name(fg) {
                    if !config.is_excluded(&exe) && (!config.skip_fullscreen_games || !is_fullscreen_window(raw)) {
                        if let Some(snap) = capture_window(raw) {
                            cache.insert(raw, snap);
                        }
                    }
                }
            }
        }

        // Consume WinEventHook notifications.
        while let Ok(ev) = ev_rx.try_recv() {
            if !config.enabled || config.is_excluded(&ev.exe_name) {
                continue;
            }
            let phase_allowed = match ev.phase {
                Phase::Open => config.enable_open,
                Phase::Close => config.enable_close,
                Phase::Minimize => config.enable_minimize,
                Phase::Restore => config.enable_restore,
            };
            if !phase_allowed {
                continue;
            }
            if config.skip_fullscreen_games && is_fullscreen_window(ev.hwnd) {
                continue;
            }
            let key = (ev.hwnd, ev.phase as u8);
            if let Some(prev) = last_events.get(&key) {
                if prev.elapsed() < Duration::from_millis(120) {
                    continue;
                }
            }
            last_events.insert(key, Instant::now());

            let snap = if ev.phase.is_closing() {
                cache.remove(ev.hwnd)
            } else {
                capture_window(ev.hwnd).or_else(|| cache.get(ev.hwnd).cloned())
            };
            let Some(snap) = snap else {
                continue;
            };

            let raw_rect = get_window_rect(ev.hwnd).unwrap_or(snap.rect);
            let texture = overlay
                .renderer()
                .upload_rgba_texture(snap.width, snap.height, &snap.pixels);
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

            let hid_real = if config.best_effort_hide_real_window && !ev.phase.is_closing() {
                hider.try_hide(ev.hwnd)
            } else {
                false
            };

            seed_counter = seed_counter.wrapping_add(1);
            let seed = seed_counter
                ^ (ev.hwnd as u64)
                ^ Instant::now().elapsed().as_nanos() as u64;
            let style = config.effective_style();
            let effect = create_effect(style, ev.phase, raw_rect, &config, seed);
            active.retain(|a| a.hwnd != ev.hwnd);
            active.push(ActiveAnim {
                hwnd: ev.hwnd,
                effect,
                _texture: texture,
                view,
                hid_real,
            });
            clock.reset();
        }

        if active.is_empty() {
            overlay.set_visible(false);
            std::thread::sleep(Duration::from_millis(16));
            continue;
        }

        let dt = clock.tick();
        let mut finished_hides = Vec::new();
        active.retain_mut(|anim| {
            let alive = anim.effect.step(dt);
            if !alive && anim.hid_real {
                finished_hides.push(anim.hwnd);
            }
            alive
        });
        for hwnd in finished_hides {
            hider.restore(hwnd);
        }
        if active.is_empty() {
            overlay.set_visible(false);
            continue;
        }

        let desktop = overlay.desktop_bounds();
        let mut dirty = active[0].effect.bounds();
        for a in active.iter().skip(1) {
            dirty = dirty.union(a.effect.bounds());
        }
        dirty = dirty.clamp_to(desktop);
        let dirty_origin = [dirty.x.floor(), dirty.y.floor()];
        let vw = dirty.w.ceil().max(1.0);
        let vh = dirty.h.ceil().max(1.0);

        let items: Vec<DrawItem<'_>> = active
            .iter()
            .map(|anim| DrawItem {
                anim_id: anim.hwnd,
                dt_sec: dt,
                dirty_origin,
                frame: anim.effect.frame_data(vw, vh),
                texture_view: &anim.view,
            })
            .collect();
        overlay.present_rect(dirty, &items);

        let budget = AnimationClock::frame_budget(config.fps_cap);
        std::thread::sleep(budget.saturating_sub(Duration::from_millis(1)));
    }

    hider.restore_all();
    overlay.set_visible(false);
    Ok(())
}
