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
    // 16x16 vermilion geometric badge icon (original procedural graphic).
    let size = 16usize;
    let mut rgba = vec![0u8; size * size * 4];
    for y in 0..size {
        for x in 0..size {
            let idx = (y * size + x) * 4;
            let border = x == 1 || x == size - 2 || y == 1 || y == size - 2;
            let inside = x >= 2 && x <= size - 3 && y >= 2 && y <= size - 3;
            let spark = (x == y || x + y == size - 1) && (5..=10).contains(&x) && (5..=10).contains(&y);
            if border {
                rgba[idx..idx + 4].copy_from_slice(&[224, 79, 43, 255]);
            } else if spark {
                rgba[idx..idx + 4].copy_from_slice(&[241, 239, 234, 255]);
            } else if inside {
                rgba[idx..idx + 4].copy_from_slice(&[33, 33, 30, 255]);
            }
        }
    }
    Icon::from_rgba(rgba, size as u32, size as u32).map_err(|e| e.to_string())
}

fn build_preview_rgba(width: u32, height: u32) -> Vec<u8> {
    let mut rgba = vec![0u8; (width * height * 4) as usize];
    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 4) as usize;
            let border = x < 2 || y < 2 || x >= width - 2 || y >= height - 2;
            let title_bar = y < 38;
            let line1 = (68..84).contains(&y) && (28..width - 80).contains(&x);
            let line2 = (100..112).contains(&y) && (28..width - 140).contains(&x);
            let accent_btn = (height - 62..height - 28).contains(&y) && (28..150).contains(&x);
            let close_dot = (12..=26).contains(&y) && (width - 32..=width - 18).contains(&x);
            let px = if border || close_dot || accent_btn {
                [224, 79, 43, 255]
            } else if title_bar {
                [42, 40, 36, 255]
            } else if line1 {
                [230, 227, 220, 255]
            } else if line2 {
                [140, 137, 129, 255]
            } else {
                [28, 28, 25, 255]
            };
            rgba[idx..idx + 4].copy_from_slice(&px);
        }
    }
    rgba
}

pub fn run_daemon(config_path: PathBuf, open_picker: bool) -> Result<(), String> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let _instance = match acquire_single_instance() {
        Ok(guard) => guard,
        Err(_) if open_picker => {
            // Double-clicking winimate.exe while running opens the Style Picker.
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
    let test_item = MenuItem::new("Test Effect", true, None);
    let toggle_item = CheckMenuItem::new("Enabled", true, config.enabled, None);
    let burn_item = CheckMenuItem::new("Burn", true, config.style == EffectStyle::Burn, None);
    let cloth_item = CheckMenuItem::new("Cloth", true, config.style == EffectStyle::Cloth, None);
    let smoke_item = CheckMenuItem::new("Smoke", true, config.style == EffectStyle::Smoke, None);
    let swarm_item = CheckMenuItem::new("Swarm", true, config.style == EffectStyle::Swarm, None);
    let quit_item = MenuItem::new("Quit", true, None);
    let _ = menu.append(&settings_item);
    let _ = menu.append(&test_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&toggle_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&burn_item);
    let _ = menu.append(&cloth_item);
    let _ = menu.append(&smoke_item);
    let _ = menu.append(&swarm_item);
    let _ = menu.append(&PredefinedMenuItem::separator());
    let _ = menu.append(&quit_item);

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
                         active: &mut Vec<ActiveAnim>,
                         clock: &mut AnimationClock,
                         seed_counter: &mut u64| {
        let (vw, vh) = overlay.size();
        let pw = 520u32;
        let ph = 320u32;
        let rgba = build_preview_rgba(pw, ph);
        let texture = overlay.renderer().upload_rgba_texture(pw, ph, &rgba);
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let rect = WindowRect::new(
            ((vw - pw as f32) * 0.5).max(0.0),
            ((vh - ph as f32) * 0.5).max(0.0),
            pw as f32,
            ph as f32,
            1.0,
        );
        *seed_counter = seed_counter.wrapping_add(1);
        let effect = create_effect(config.style, Phase::Close, rect, config, *seed_counter);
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
        // Pump Win32 messages for tray icon responsiveness.
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        // Handle tray menu clicks.
        while let Ok(ev) = menu_rx.try_recv() {
            let id = ev.id();
            if id == quit_item.id() {
                running = false;
            } else if id == settings_item.id() {
                launch_settings_subprocess(&config_path);
            } else if id == test_item.id() {
                spawn_preview(&overlay, &config, &mut active, &mut clock, &mut seed_counter);
            } else if id == toggle_item.id() {
                config.enabled = !config.enabled;
                toggle_item.set_checked(config.enabled);
                if let Err(err) = config.save_to_path(&config_path) {
                    log::warn!("Config save failed: {err}");
                }
                last_cfg_bytes = std::fs::read(&config_path).ok();
            } else {
                let next_style = if id == burn_item.id() {
                    Some(EffectStyle::Burn)
                } else if id == cloth_item.id() {
                    Some(EffectStyle::Cloth)
                } else if id == smoke_item.id() {
                    Some(EffectStyle::Smoke)
                } else if id == swarm_item.id() {
                    Some(EffectStyle::Swarm)
                } else {
                    None
                };
                if let Some(style) = next_style {
                    config.style = style;
                    burn_item.set_checked(style == EffectStyle::Burn);
                    cloth_item.set_checked(style == EffectStyle::Cloth);
                    smoke_item.set_checked(style == EffectStyle::Smoke);
                    swarm_item.set_checked(style == EffectStyle::Swarm);
                    if let Err(err) = config.save_to_path(&config_path) {
                        log::warn!("Config save failed: {err}");
                    }
                    last_cfg_bytes = std::fs::read(&config_path).ok();
                }
            }
        }

        // Hot-reload config.toml by content bytes so rapid writes always apply.
        if last_cfg_check.elapsed() >= Duration::from_millis(200) {
            last_cfg_check = Instant::now();
            if trigger_path.exists() {
                let _ = std::fs::remove_file(&trigger_path);
                config = Config::load_or_default(&config_path);
                last_cfg_bytes = std::fs::read(&config_path).ok();
                cache.set_budget_mb(config.snapshot_cache_mb);
                toggle_item.set_checked(config.enabled);
                burn_item.set_checked(config.style == EffectStyle::Burn);
                cloth_item.set_checked(config.style == EffectStyle::Cloth);
                smoke_item.set_checked(config.style == EffectStyle::Smoke);
                swarm_item.set_checked(config.style == EffectStyle::Swarm);
                spawn_preview(&overlay, &config, &mut active, &mut clock, &mut seed_counter);
            } else if let Ok(cur_bytes) = std::fs::read(&config_path) {
                if last_cfg_bytes.as_deref() != Some(cur_bytes.as_slice()) {
                    last_cfg_bytes = Some(cur_bytes);
                    config = Config::load_or_default(&config_path);
                    cache.set_budget_mb(config.snapshot_cache_mb);
                    toggle_item.set_checked(config.enabled);
                    burn_item.set_checked(config.style == EffectStyle::Burn);
                    cloth_item.set_checked(config.style == EffectStyle::Cloth);
                    smoke_item.set_checked(config.style == EffectStyle::Smoke);
                    swarm_item.set_checked(config.style == EffectStyle::Swarm);
                }
            }
        }

        // Periodically snapshot the foreground window so close/minimize has fresh pixels.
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
            // Coalesce burst duplicate events emitted within 120ms.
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

            let (ox, oy) = overlay.origin();
            let raw_rect = get_window_rect(ev.hwnd).unwrap_or(snap.rect);
            let local_rect = WindowRect::new(
                raw_rect.x - ox,
                raw_rect.y - oy,
                raw_rect.w,
                raw_rect.h,
                raw_rect.dpi_scale,
            );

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
            let effect = create_effect(config.style, ev.phase, local_rect, &config, seed);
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
        let (vw, vh) = overlay.size();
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

        let items: Vec<DrawItem<'_>> = active
            .iter()
            .map(|anim| DrawItem {
                frame: anim.effect.frame_data(vw, vh),
                texture_view: &anim.view,
            })
            .collect();
        overlay.present(&items);

        let budget = AnimationClock::frame_budget(config.fps_cap);
        std::thread::sleep(budget.saturating_sub(Duration::from_millis(1)));
    }

    hider.restore_all();
    overlay.set_visible(false);
    Ok(())
}
