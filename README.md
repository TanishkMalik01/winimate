# winimate

Standalone Rust GPU window animations for **Windows 10 / 11** (`winimate.exe`), adapting physics and shaders from [Hyprimate](https://github.com/JustinBacher/hyprimate) (Apache-2.0).

## Install (`v0.2.3`)

- **Installer (recommended):** Download **`winimate-setup.exe`** from [Releases](https://github.com/TanishkMalik01/winimate/releases). Installs per-user to `%LOCALAPPDATA%\Programs\winimate` with no admin prompt, adds a Start Menu shortcut and uninstaller, and enables **Start winimate automatically when Windows starts** (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run\winimate`) so it launches silently in the tray after every reboot.
- **Portable:** Download **`winimate.exe`** directly. You can still toggle **Start winimate when Windows starts** inside **Runtime → Startup**.

## Effects (`v0.2.3`)

- **Smoke** *(default)* — Hyprimate-matched multi-pass GPU fluid simulation (`velocity`, `divergence`, even Jacobi `pressure`, `project`, true MacCormack `advect` + `dye`/`age`) with separate `ClampToEdge` 2D and `Repeat` 3D samplers, boiling rounded `bodyMask`, world-space drag reprojection, soft-blurred `Open` condensation, and automatic VM/software scaling (`64 px` / `6` Jacobi / `60 fps` cap on VMs & WARP; `96 px` / `10` Jacobi on hardware GPUs)
- **Cloth** — 3D hanging sheet with sinusoidal curtain-fold gathering on Open, smooth quintic rod travel off-screen on Close, dual-frequency traveling flutter gusts & soft bending creases, lively drag inertia, perspective projection, and premultiplied light/shadow ramp shading
- **Swarm** — fractured window pieces carried by steering agents (`agility`, `settling`, `variation`, `wander`) that also chase dragged windows, using original animated procedural silhouettes (`Beetle`, `Moth`, `Swift`)
- **Burn** *(experimental — hidden until **Show experimental styles** is toggled on)* — multi-harmonic burn front, `Curl` vs `Consume` closing styles, coal/ash/fiber charring, brittle edge breakup, torn window-textured flakes, embers, and burn smoke (`Natural`, `Fall`, `Rise`, `Wind`)

Includes a redesigned Style Picker (`eframe`/`egui`) using native Windows fonts (`Segoe UI` / `Cascadia Mono`), custom icon, left navigation rail (`Effects`, `Runtime`, `Exclusions`), animated pill toggles, borderless matte style cards, metric-tabbed crimson bar sliders, auto-save, **Test Open** / **Test Close** / **Test Drag** previews, **Start with Windows** toggle, fullscreen-game auto-pause, per-process exclusions, and hot-reloaded TOML configuration at `%APPDATA%\winimate\config.toml` (logs saved to `%APPDATA%\winimate\winimate.log`).

## Architecture & Transparent Overlay

Windows does not provide a public compositor plugin API for `dwm.exe`, and `CreateSwapChainForHwnd` does not reliably provide per-pixel alpha across DX12/Vulkan/GL drivers or VMs.

To guarantee true per-pixel transparency with **zero white or black opaque background** and zero DLL injection / antivirus / anti-cheat risks, `winimate.exe` uses:

1. `SetWinEventHook` (`WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS`) for window lifecycle events.
2. Bounded LRU snapshot cache (`PrintWindow` with `PW_RENDERFULLCONTENT`) for close/minimize playback.
3. A click-through, topmost `WS_EX_LAYERED` overlay fed by a **dirty-rect offscreen `wgpu` `Bgra8Unorm` target** and committed via Win32 **`UpdateLayeredWindow` (`AC_SRC_OVER | AC_SRC_ALPHA`)**, hidden (`SW_HIDE`) when idle.
4. Native Rust physics kernels + WGSL shaders validated with `naga` (no Wasmtime runtime bundled).

**Known limitations without DLL injection:**
- Close/minimize animations play from a cached snapshot (refreshed periodically on the foreground window).
- By default (`best_effort_hide_real_window = false`), the real window is never altered. Enabling it applies `WS_EX_LAYERED` alpha=0 during open animations on non-elevated, non-layered windows only, with automatic restoration.
- Elevated (admin) windows are skipped under UIPI.
- Hardware-accelerated apps where `PrintWindow` yields a blank frame are skipped cleanly until a later release adds `Windows.Graphics.Capture`.

## CLI

```text
winimate                Start daemon & tray icon, and open the Style Picker
                        (running again while active opens the Style Picker)
winimate --background   Start tray-only without opening the Style Picker (--minimized alias)
winimate --settings     Open standalone Style Picker window only (works on Linux too)
winimate --config PATH  Use a custom config.toml path
```

## Testing

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

## License

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE). All sprites and UI icons in `winimate` are original procedural graphics.
