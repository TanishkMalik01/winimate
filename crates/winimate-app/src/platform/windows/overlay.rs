use std::ptr;

use winimate_core::WindowRect;
use winimate_render::{DrawItem, SmokeQuality, WinimateRenderer};
use windows::core::{w, HRESULT};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
    HBITMAP, HDC, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetSystemMetrics, RegisterClassW,
    ShowWindow, UpdateLayeredWindow, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_ERASEBKGND, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const BUCKET_PX: u32 = 64;
const ROW_ALIGN: u32 = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;

fn is_software_or_vm_adapter(info: &wgpu::AdapterInfo) -> bool {
    if info.device_type == wgpu::DeviceType::Cpu {
        return true;
    }
    let name = info.name.to_ascii_lowercase();
    [
        "microsoft basic render",
        "llvmpipe",
        "swiftshader",
        "svga",
        "vmware",
        "virtualbox",
        "qxl",
        "virtio",
        "parallels",
        "red hat",
    ]
    .iter()
    .any(|needle| name.contains(needle))
}

struct DibBuffer {
    hdc: HDC,
    bitmap: HBITMAP,
    old_obj: HGDIOBJ,
    bits: *mut u8,
    width: u32,
}

impl DibBuffer {
    fn new(width: u32, height: u32) -> Result<Self, String> {
        let w = width.max(1);
        let h = height.max(1);
        unsafe {
            let screen_dc = windows::Win32::Graphics::Gdi::GetDC(None);
            if screen_dc.is_invalid() {
                return Err("GetDC(None) failed".to_string());
            }
            let hdc = CreateCompatibleDC(Some(screen_dc));
            let _ = ReleaseDC(None, screen_dc);
            if hdc.is_invalid() {
                return Err("CreateCompatibleDC failed".to_string());
            }
            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // top-down rows matching GPU texture origin
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut core::ffi::c_void = ptr::null_mut();
            let bitmap = CreateDIBSection(Some(hdc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(|e| format!("CreateDIBSection failed: {e}"))?;
            if bits.is_null() {
                let _ = DeleteObject(bitmap.into());
                let _ = DeleteDC(hdc);
                return Err("CreateDIBSection returned null pixel buffer".to_string());
            }
            let old_obj = SelectObject(hdc, bitmap.into());
            Ok(Self {
                hdc,
                bitmap,
                old_obj,
                bits: bits as *mut u8,
                width: w,
            })
        }
    }
}

impl Drop for DibBuffer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.hdc, self.old_obj);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.hdc);
        }
    }
}

struct OffscreenTarget {
    width: u32,
    height: u32,
    padded_bpr: u32,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    staging: wgpu::Buffer,
    dib: DibBuffer,
}

impl OffscreenTarget {
    fn new(
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let w = width.max(64);
        let h = height.max(64);
        let raw_bpr = w * 4;
        let padded_bpr = raw_bpr.div_ceil(ROW_ALIGN) * ROW_ALIGN;

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("winimate_overlay_offscreen"),
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("winimate_overlay_readback"),
            size: (padded_bpr as u64) * (h as u64),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let dib = DibBuffer::new(w, h)?;
        Ok(Self {
            width: w,
            height: h,
            padded_bpr,
            texture,
            view,
            staging,
            dib,
        })
    }
}

/// Click-through, topmost virtual-desktop overlay backed by an offscreen `wgpu` target
/// committed through Win32 `UpdateLayeredWindow` (`AC_SRC_ALPHA`).
/// Guaranteed true per-pixel transparency on DX12, Vulkan, GL, WARP, and VMs.
pub struct OverlayWindow {
    hwnd: HWND,
    desktop: WindowRect,
    renderer: WinimateRenderer,
    target_format: wgpu::TextureFormat,
    swizzle_rb: bool,
    is_software_or_vm: bool,
    offscreen: Option<OffscreenTarget>,
    visible: bool,
}

impl OverlayWindow {
    pub fn new() -> Result<Self, String> {
        let (vx, vy, vw, vh) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN).max(640),
                GetSystemMetrics(SM_CYVIRTUALSCREEN).max(480),
            )
        };
        let desktop = WindowRect::new(vx as f32, vy as f32, vw as f32, vh as f32, 1.0);
        let hwnd = create_overlay_hwnd(vx, vy, 64, 64)?;

        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::DX12 | wgpu::Backends::VULKAN | wgpu::Backends::GL,
            ..Default::default()
        });

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .or_else(|| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: true,
            }))
        })
        .ok_or("No compatible GPU/software adapter for wgpu overlay")?;

        let info = adapter.get_info();
        let is_software_or_vm = is_software_or_vm_adapter(&info);
        let smoke_quality = if is_software_or_vm {
            SmokeQuality::fast()
        } else {
            SmokeQuality::balanced()
        };

        let bgra_feats = adapter.get_texture_format_features(wgpu::TextureFormat::Bgra8Unorm);
        let (target_format, swizzle_rb) = if bgra_feats
            .allowed_usages
            .contains(wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC)
        {
            (wgpu::TextureFormat::Bgra8Unorm, false)
        } else {
            (wgpu::TextureFormat::Rgba8Unorm, true)
        };

        let float_feats = adapter.get_texture_format_features(wgpu::TextureFormat::Rgba16Float);
        let enable_float_fluid = float_feats
            .allowed_usages
            .contains(wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING)
            && float_feats
                .flags
                .contains(wgpu::TextureFormatFeatureFlags::FILTERABLE);

        log::info!(
            "Overlay adapter: {} ({:?}, {:?}), target={:?}, fluid_smoke={}, vm_fast={}, smoke_grid={}, jacobi={}",
            info.name,
            info.backend,
            info.device_type,
            target_format,
            enable_float_fluid,
            is_software_or_vm,
            smoke_quality.grid_max,
            smoke_quality.jacobi_iters
        );

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("winimate_device"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .map_err(|e| e.to_string())?;

        let renderer =
            WinimateRenderer::new(device, queue, target_format, enable_float_fluid, smoke_quality);

        Ok(Self {
            hwnd,
            desktop,
            renderer,
            target_format,
            swizzle_rb,
            is_software_or_vm,
            offscreen: None,
            visible: false,
        })
    }

    pub fn is_software_or_vm(&self) -> bool {
        self.is_software_or_vm
    }

    pub fn desktop_bounds(&self) -> WindowRect {
        self.desktop
    }

    pub fn origin(&self) -> (f32, f32) {
        (self.desktop.x, self.desktop.y)
    }

    pub fn size(&self) -> (f32, f32) {
        (self.desktop.w, self.desktop.h)
    }

    pub fn renderer(&self) -> &WinimateRenderer {
        &self.renderer
    }

    pub fn set_visible(&mut self, show: bool) {
        if self.visible == show {
            return;
        }
        self.visible = show;
        unsafe {
            let _ = ShowWindow(self.hwnd, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }

    fn ensure_offscreen(&mut self, req_w: u32, req_h: u32) -> Result<&OffscreenTarget, String> {
        let bw = req_w.max(64).div_ceil(BUCKET_PX) * BUCKET_PX;
        let bh = req_h.max(64).div_ceil(BUCKET_PX) * BUCKET_PX;
        let max_w = self.desktop.w as u32;
        let max_h = self.desktop.h as u32;
        let w = bw.min(max_w.max(64));
        let h = bh.min(max_h.max(64));

        let needs_alloc = self
            .offscreen
            .as_ref()
            .map(|t| t.width < w || t.height < h || t.width > w + 640 || t.height > h + 640)
            .unwrap_or(true);
        if needs_alloc {
            log::debug!("Resizing overlay offscreen target to {w}x{h}");
            self.offscreen = Some(OffscreenTarget::new(
                self.renderer.device(),
                self.target_format,
                w,
                h,
            )?);
        }
        Ok(self.offscreen.as_ref().expect("offscreen allocated"))
    }

    pub fn present_rect(&mut self, dirty: WindowRect, items: &[DrawItem<'_>]) {
        if items.is_empty() {
            self.set_visible(false);
            return;
        }

        let clamped = dirty.clamp_to(self.desktop);
        let rx = clamped.x.floor() as i32;
        let ry = clamped.y.floor() as i32;
        let rw = (clamped.w.ceil() as u32).max(1);
        let rh = (clamped.h.ceil() as u32).max(1);

        if let Err(err) = self.ensure_offscreen(rw, rh) {
            log::warn!("Offscreen allocation failed: {err}");
            return;
        }

        let (tw, th, padded_bpr) = {
            let t = self.offscreen.as_ref().expect("offscreen");
            (t.width, t.height, t.padded_bpr)
        };
        let copy_w = rw.min(tw);
        let copy_h = rh.min(th);

        // Render active items into the cropped offscreen premultiplied target.
        let mut encoder = self
            .renderer
            .device()
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("winimate_overlay_encoder"),
            });
        {
            let target = self.offscreen.as_ref().expect("offscreen");
            self.renderer.encode_to_view(&mut encoder, &target.view, items);
            encoder.copy_texture_to_buffer(
                wgpu::TexelCopyTextureInfo {
                    texture: &target.texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyBufferInfo {
                    buffer: &target.staging,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(padded_bpr),
                        rows_per_image: Some(th),
                    },
                },
                wgpu::Extent3d {
                    width: copy_w,
                    height: copy_h,
                    depth_or_array_layers: 1,
                },
            );
        }
        self.renderer.queue().submit(Some(encoder.finish()));

        // Map and copy premultiplied BGRA rows into the DIB backing UpdateLayeredWindow.
        let target = self.offscreen.as_ref().expect("offscreen");
        let slice = target.staging.slice(..);
        let (tx, rx_done) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.renderer.device().poll(wgpu::Maintain::Wait);
        let Ok(Ok(())) = rx_done.recv() else {
            return;
        };

        {
            let mapped = slice.get_mapped_range();
            let row_px = copy_w as usize;
            let row_bytes = row_px * 4;
            let dib_stride_u32 = target.dib.width as usize;
            let swizzle_rb = self.swizzle_rb;
            unsafe {
                let dst_base = target.dib.bits as *mut u32;
                for y in 0..copy_h as usize {
                    let src_off = y * padded_bpr as usize;
                    let src = &mapped[src_off..src_off + row_bytes];
                    let dst = std::slice::from_raw_parts_mut(dst_base.add(y * dib_stride_u32), row_px);
                    for (d, s) in dst.iter_mut().zip(src.as_chunks::<4>().0.iter()) {
                        let a = s[3];
                        if a == 0 {
                            *d = 0;
                        } else if !swizzle_rb && a == 255 {
                            *d = u32::from_ne_bytes(*s);
                        } else {
                            // Strict premultiplied invariant required by Win32 AC_SRC_ALPHA.
                            let (r, g, b) = if swizzle_rb {
                                (s[0].min(a), s[1].min(a), s[2].min(a))
                            } else {
                                (s[2].min(a), s[1].min(a), s[0].min(a))
                            };
                            *d = u32::from_ne_bytes([b, g, r, a]);
                        }
                    }
                }
            }
        }
        target.staging.unmap();

        let dst_pt = POINT { x: rx, y: ry };
        let src_pt = POINT { x: 0, y: 0 };
        let win_size = SIZE {
            cx: copy_w as i32,
            cy: copy_h as i32,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        let ok = unsafe {
            let _ = windows::Win32::Graphics::Gdi::GdiFlush();
            UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&dst_pt),
                Some(&win_size),
                Some(target.dib.hdc),
                Some(&src_pt),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
            .is_ok()
        };
        if ok {
            self.set_visible(true);
        } else {
            let err = unsafe { windows::Win32::Foundation::GetLastError() };
            log::warn!("UpdateLayeredWindow failed (last_err={err:?}, rect=({rx},{ry},{copy_w}x{copy_h}))");
        }
    }
}

impl Drop for OverlayWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

fn create_overlay_hwnd(x: i32, y: i32, w: i32, h: i32) -> Result<HWND, String> {
    let class_name = w!("WinimateOverlayClass");
    unsafe {
        let hinst: HINSTANCE = GetModuleHandleW(None).map_err(|e| e.to_string())?.into();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(overlay_wnd_proc),
            hInstance: hinst,
            lpszClassName: class_name,
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);

        let ex_style =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let hwnd = CreateWindowExW(
            ex_style,
            class_name,
            w!("winimate overlay"),
            WS_POPUP,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(hinst),
            None,
        )
        .map_err(|e| format!("CreateWindowExW failed: {} ({:?})", e, HRESULT(e.code().0)))?;
        let _ = ShowWindow(hwnd, SW_HIDE);
        Ok(hwnd)
    }
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_ERASEBKGND {
        return LRESULT(1);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
