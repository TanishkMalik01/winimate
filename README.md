# winimate

Standalone Rust GPU window animations for **Windows 10 / 11** (`winimate.exe`), inspired by [Hyprimate](https://github.com/JustinBacher/hyprimate) (Apache-2.0).

## Effects (Phase 1)

- **Burn** — asymmetric randomized fire spread, curling edge mesh, char rim, and rising embers
- **Cloth** — Verlet-integrated hanging fabric with gravity, wind flutter, and matched open/close pacing
- **Smoke** — curl-advected window dissolve with buoyant smoke wisps
- **Swarm** — steering/boids particles carrying fractured window tiles with original procedural silhouettes (`Beetle`, `Moth`, `Swift`)

Supports **Open**, **Close**, **Minimize**, and **Restore** events, a built-in Style Picker window (`eframe`/`egui`) with auto-save and a **Test effect** preview button, a system tray menu, fullscreen-game auto-pause, per-process exclusions, and hot-reloaded TOML configuration at `%APPDATA%\winimate\config.toml`.

## Architecture & Honest Windows Limitations

Windows does not provide a public compositor plugin API for `dwm.exe`, and calling `DwmSetWindowAttribute` with `DWMWA_CLOAK` or `DWMWA_TRANSITIONS_FORCEDISABLED` on another process's window returns `E_ACCESSDENIED` by design.

To stay safe, lightweight, and free of DLL injection / antivirus / anti-cheat risks, `winimate.exe` uses:

1. `SetWinEventHook` (`WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS`) to observe window lifecycle events.
2. Bounded LRU snapshot cache (`PrintWindow` with `PW_RENDERFULLCONTENT`) for close/minimize playback.
3. A click-through, topmost, premultiplied-alpha **`wgpu`** overlay (DX12 / Vulkan / GL fallback) that hides itself (`SW_HIDE`) whenever idle for ~0% CPU/GPU usage.
4. Native Rust physics kernels + WGSL shaders validated via `naga` (no Wasmtime runtime bundled, keeping the binary compact).

**Known limitations without DLL injection:**
- Close/minimize animations play from a cached snapshot (refreshed periodically on the foreground window).
- By default (`best_effort_hide_real_window = false`), the real window is never altered. Enabling `best_effort_hide_real_window` applies `WS_EX_LAYERED` alpha=0 during open animations on non-elevated, non-layered windows only, with automatic restoration on completion/shutdown.
- Elevated (admin) windows are skipped under UIPI.
- Hardware-accelerated apps where `PrintWindow` yields a blank frame are skipped cleanly until Phase 2 adds `Windows.Graphics.Capture`.

## Building `winimate.exe`

### On Windows (Native MSVC)

```powershell
cargo build --release -p winimate-app
# Output: target\release\winimate.exe
```

### Via GitHub Actions

Push this repo to GitHub — `.github/workflows/build.yml` runs unit tests, WGSL validation, and `clippy` on Linux, and builds a native MSVC release artifact (`winimate-windows-x86_64/winimate.exe`) on `windows-latest`.

### From Linux (Cross-Compile)

Install either `mingw-w64` + `rustup target add x86_64-pc-windows-gnu` or `cargo-xwin`:

```bash
rustup target add x86_64-pc-windows-gnu
cargo build --release --target x86_64-pc-windows-gnu -p winimate-app
```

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

Apache-2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE). All sprites and visual assets in `winimate` are original procedural graphics.
