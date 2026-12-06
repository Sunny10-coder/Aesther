//! Shared native GPU renderer. D3D11 renders the optical glass pass over a live
//! desktop capture, then Direct2D/DirectWrite draws the launcher and widgets on
//! the same DXGI back buffer before it is presented through DirectComposition.
//! Device creation falls back from hardware to WARP; capture falls back to an
//! opaque tinted texture, so the shell always has a valid surface to draw.

use aether_core::{tokens::GlassParams, AetherError, Result};
use std::collections::HashMap;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use windows::core::{Interface, PCSTR, PCWSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1Bitmap, ID2D1Factory, ID2D1RenderTarget,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES, D2D1_DRAW_TEXT_OPTIONS_NONE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_RENDER_TARGET_USAGE_NONE, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCompile, D3DCOMPILE_OPTIMIZATION_LEVEL3};
use windows::Win32::Graphics::Direct3D::{
    ID3DBlob, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_BOLD,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING,
};
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, SRCCOPY,
};
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;

const SHADER: &str = include_str!("../../../assets/shaders/glass.hlsl");
const ICON_PX: u32 = 32;

#[derive(Clone, Debug, Default)]
pub struct UiResult {
    pub title: String,
    pub detail: String,
    pub icon: Option<PathBuf>,
    pub glyph: String,
}

#[derive(Clone, Debug, Default)]
pub struct WidgetCard {
    pub title: String,
    pub value: String,
    pub fraction: f32,
}

#[derive(Clone, Debug, Default)]
pub struct UiFrame {
    pub query: String,
    pub placeholder: String,
    pub results: Vec<UiResult>,
    pub selected: usize,
    pub widgets: Vec<WidgetCard>,
    pub footer: String,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Cb {
    p: GlassParams,
}

pub type IconSource = fn(&Path) -> Option<Vec<u8>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdapterKind {
    Hardware,
    Warp,
}

pub struct Renderer {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    swapchain: IDXGISwapChain1,
    rtv: Option<ID3D11RenderTargetView>,
    d2d_rt: Option<ID2D1RenderTarget>,
    icon_cache: HashMap<PathBuf, Option<ID2D1Bitmap>>,
    icon_source: Option<IconSource>,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    cbuffer: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    backdrop: ID3D11Texture2D,
    backdrop_srv: ID3D11ShaderResourceView,
    d2d: ID2D1Factory,
    title_format: IDWriteTextFormat,
    body_format: IDWriteTextFormat,
    small_format: IDWriteTextFormat,
    _dwrite: IDWriteFactory,
    _dcomp_device: IDCompositionDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    hwnd: HWND,
    width: u32,
    height: u32,
    adapter: AdapterKind,
}

fn win(e: windows::core::Error) -> AetherError {
    AetherError::Windows(e.code().0 as u32)
}

fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F { left, top, right, bottom }
}

fn rgba(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r, g, b, a }
}

fn compile(src: &str, entry: &[u8], target: &[u8]) -> Result<ID3DBlob> {
    unsafe {
        let mut code = None;
        let mut errors: Option<ID3DBlob> = None;
        if let Err(e) = D3DCompile(
            src.as_ptr() as _,
            src.len(),
            None,
            None,
            None,
            PCSTR(entry.as_ptr()),
            PCSTR(target.as_ptr()),
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            Some(&mut errors),
        ) {
            if let Some(b) = errors {
                let s =
                    std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize());
                tracing::error!("HLSL: {}", String::from_utf8_lossy(s));
            }
            return Err(win(e));
        }
        code.ok_or(AetherError::Windows(0x80004005))
    }
}

fn text_format(factory: &IDWriteFactory, size: f32, bold: bool) -> Result<IDWriteTextFormat> {
    let family: Vec<u16> = "Segoe UI Variable\0".encode_utf16().collect();
    let locale: Vec<u16> = "en-US\0".encode_utf16().collect();
    unsafe {
        let f = factory
            .CreateTextFormat(
                PCWSTR(family.as_ptr()),
                None,
                if bold { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL },
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                PCWSTR(locale.as_ptr()),
            )
            .map_err(win)?;
        f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING).map_err(win)?;
        f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER).map_err(win)?;
        Ok(f)
    }
}

impl Renderer {
    /// Try a hardware device first, then the WARP software rasterizer.
    fn create_device() -> Result<(ID3D11Device, ID3D11DeviceContext, AdapterKind)> {
        unsafe {
            for (kind, driver) in [
                (AdapterKind::Hardware, D3D_DRIVER_TYPE_HARDWARE),
                (AdapterKind::Warp, D3D_DRIVER_TYPE_WARP),
            ] {
                let mut device = None;
                let mut context = None;
                match D3D11CreateDevice(
                    None,
                    driver,
                    None,
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(&mut device),
                    None,
                    Some(&mut context),
                ) {
                    Ok(()) => {
                        if let (Some(d), Some(c)) = (device, context) {
                            tracing::info!("D3D11 device created on {:?} adapter", kind);
                            return Ok((d, c, kind));
                        }
                    }
                    Err(e) => tracing::warn!("D3D11 {:?} unavailable: {e}", kind),
                }
            }
            Err(AetherError::Unavailable(
                "Direct3D 11 hardware and WARP initialization both failed".into(),
            ))
        }
    }

    pub fn adapter_kind(&self) -> AdapterKind {
        self.adapter
    }

    pub fn new(hwnd: HWND, width: u32, height: u32) -> Result<Self> {
        unsafe {
            let (device, context, adapter) = Self::create_device()?;
            let dxgi: IDXGIDevice = device.cast().map_err(win)?;
            let dxgi_adapter = dxgi.GetAdapter().map_err(win)?;
            let factory: IDXGIFactory2 = dxgi_adapter.GetParent().map_err(win)?;
            let swap_desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: width,
                Height: height,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let swapchain = factory
                .CreateSwapChainForComposition(&device, &swap_desc, None)
                .map_err(win)?;
            let dcomp_device: IDCompositionDevice = DCompositionCreateDevice(&dxgi).map_err(win)?;
            let target = dcomp_device.CreateTargetForHwnd(hwnd, true).map_err(win)?;
            let visual = dcomp_device.CreateVisual().map_err(win)?;
            visual.SetContent(&swapchain).map_err(win)?;
            target.SetRoot(&visual).map_err(win)?;
            dcomp_device.Commit().map_err(win)?;

            let vb = compile(SHADER, b"vs_main\0", b"vs_5_0\0")?;
            let pb = compile(SHADER, b"ps_main\0", b"ps_5_0\0")?;
            let vbytes =
                std::slice::from_raw_parts(vb.GetBufferPointer() as *const u8, vb.GetBufferSize());
            let pbytes =
                std::slice::from_raw_parts(pb.GetBufferPointer() as *const u8, pb.GetBufferSize());
            let mut vs = None;
            device.CreateVertexShader(vbytes, None, Some(&mut vs)).map_err(win)?;
            let mut ps = None;
            device.CreatePixelShader(pbytes, None, Some(&mut ps)).map_err(win)?;
            let cb_desc = D3D11_BUFFER_DESC {
                ByteWidth: size_of::<Cb>() as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                ..Default::default()
            };
            let mut cbuffer = None;
            device.CreateBuffer(&cb_desc, None, Some(&mut cbuffer)).map_err(win)?;
            let sd = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            let mut sampler = None;
            device.CreateSamplerState(&sd, Some(&mut sampler)).map_err(win)?;
            let (backdrop, backdrop_srv) = Self::make_backdrop(&device, &context, width, height)?;

            let d2d: ID2D1Factory =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).map_err(win)?;
            let dwrite: IDWriteFactory =
                DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).map_err(win)?;
            let title_format = text_format(&dwrite, 27.0, true)?;
            let body_format = text_format(&dwrite, 17.0, false)?;
            let small_format = text_format(&dwrite, 13.0, false)?;

            let mut r = Self {
                device,
                context,
                swapchain,
                rtv: None,
                d2d_rt: None,
                icon_cache: HashMap::new(),
                icon_source: None,
                vs: vs.ok_or(AetherError::Windows(0x80004005))?,
                ps: ps.ok_or(AetherError::Windows(0x80004005))?,
                cbuffer: cbuffer.ok_or(AetherError::Windows(0x80004005))?,
                sampler: sampler.ok_or(AetherError::Windows(0x80004005))?,
                backdrop,
                backdrop_srv,
                d2d,
                title_format,
                body_format,
                small_format,
                _dwrite: dwrite,
                _dcomp_device: dcomp_device,
                _target: target,
                _visual: visual,
                hwnd,
                width,
                height,
                adapter,
            };
            r.create_targets()?;
            if let Err(e) = r.capture_backdrop() {
                tracing::warn!("initial capture failed; opaque fallback retained: {e}");
            }
            Ok(r)
        }
    }

    pub fn set_icon_source(&mut self, source: IconSource) {
        self.icon_source = Some(source);
        self.icon_cache.clear();
    }

    /// Backdrop texture pre-filled with an opaque dark tint, so the glass pass
    /// samples valid pixels even when desktop capture is unavailable.
    unsafe fn make_backdrop(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        w: u32,
        h: u32,
    ) -> Result<(ID3D11Texture2D, ID3D11ShaderResourceView)> {
        let (w, h) = (w.max(1), h.max(1));
        let desc = D3D11_TEXTURE2D_DESC {
            Width: w,
            Height: h,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        let mut tex = None;
        device.CreateTexture2D(&desc, None, Some(&mut tex)).map_err(win)?;
        let tex: ID3D11Texture2D = tex.ok_or(AetherError::Windows(0x80004005))?;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        for px in pixels.chunks_exact_mut(4) {
            px.copy_from_slice(&[0x2a, 0x1e, 0x16, 0xff]);
        }
        context.UpdateSubresource(&tex, 0, None, pixels.as_ptr() as _, w * 4, 0);
        let mut srv = None;
        device.CreateShaderResourceView(&tex, None, Some(&mut srv)).map_err(win)?;
        Ok((tex, srv.ok_or(AetherError::Windows(0x80004005))?))
    }

    fn create_targets(&mut self) -> Result<()> {
        unsafe {
            let back: ID3D11Texture2D = self.swapchain.GetBuffer(0).map_err(win)?;
            let mut rtv = None;
            self.device.CreateRenderTargetView(&back, None, Some(&mut rtv)).map_err(win)?;
            self.rtv = rtv;
            let surface: IDXGISurface = back.cast().map_err(win)?;
            let props = D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
                usage: D2D1_RENDER_TARGET_USAGE_NONE,
                minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
            };
            let rt = self.d2d.CreateDxgiSurfaceRenderTarget(&surface, &props).map_err(win)?;
            self.d2d_rt = Some(rt);
            self.icon_cache.clear();
            Ok(())
        }
    }

    pub fn capture_backdrop(&mut self) -> Result<()> {
        unsafe {
            let mut wr = RECT::default();
            GetWindowRect(self.hwnd, &mut wr).map_err(win)?;
            let w = self.width as i32;
            let h = self.height as i32;
            let screen = GetDC(HWND::default());
            if screen.is_invalid() {
                return Err(AetherError::Unavailable("screen DC unavailable".into()));
            }
            let mem = CreateCompatibleDC(screen);
            let mut info = BITMAPINFO::default();
            info.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = match CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(b) => b,
                Err(e) => {
                    let _ = DeleteDC(mem);
                    ReleaseDC(HWND::default(), screen);
                    return Err(win(e));
                }
            };
            let old = SelectObject(mem, bitmap);
            let copied = BitBlt(mem, 0, 0, w, h, screen, wr.left, wr.top, SRCCOPY).is_ok();
            if copied && !bits.is_null() {
                let px = std::slice::from_raw_parts_mut(bits as *mut u8, (w * h * 4) as usize);
                for a in px.iter_mut().skip(3).step_by(4) {
                    *a = 255;
                }
                self.context.UpdateSubresource(&self.backdrop, 0, None, bits, self.width * 4, 0);
            }
            SelectObject(mem, old);
            let _ = DeleteObject(bitmap);
            let _ = DeleteDC(mem);
            ReleaseDC(HWND::default(), screen);
            if copied {
                Ok(())
            } else {
                Err(AetherError::Unavailable(
                    "BitBlt desktop capture failed; opaque backdrop retained".into(),
                ))
            }
        }
    }

    pub fn render(&mut self, mut params: GlassParams, ui: &UiFrame) -> Result<()> {
        unsafe {
            params.resolution = [self.width as f32, self.height as f32];
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&self.cbuffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))
                .map_err(win)?;
            std::ptr::copy_nonoverlapping(
                &Cb { p: params } as *const _ as *const u8,
                mapped.pData as *mut u8,
                size_of::<Cb>(),
            );
            self.context.Unmap(&self.cbuffer, 0);
            let rtv = self.rtv.clone();
            self.context.OMSetRenderTargets(Some(&[rtv.clone()]), None);
            self.context.RSSetViewports(Some(&[D3D11_VIEWPORT {
                Width: self.width as f32,
                Height: self.height as f32,
                MaxDepth: 1.0,
                ..Default::default()
            }]));
            if let Some(v) = &rtv {
                self.context.ClearRenderTargetView(v, &[0.0, 0.0, 0.0, 0.0]);
            }
            self.context.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            self.context.VSSetShader(&self.vs, None);
            self.context.PSSetShader(&self.ps, None);
            self.context.PSSetConstantBuffers(0, Some(&[Some(self.cbuffer.clone())]));
            self.context.PSSetShaderResources(0, Some(&[Some(self.backdrop_srv.clone())]));
            self.context.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            self.context.Draw(4, 0);
            self.context.PSSetShaderResources(0, Some(&[None]));
            self.context.OMSetRenderTargets(None, None);
            self.context.Flush();
            self.draw_ui(ui)?;
            self.swapchain
                .Present1(1, DXGI_PRESENT(0), &DXGI_PRESENT_PARAMETERS::default())
                .ok()
                .map_err(win)
        }
    }

    unsafe fn text(
        rt: &ID2D1RenderTarget,
        text: &str,
        r: D2D_RECT_F,
        color: D2D1_COLOR_F,
        fmt: &IDWriteTextFormat,
    ) -> Result<()> {
        let brush = rt.CreateSolidColorBrush(&color, None).map_err(win)?;
        let wide: Vec<u16> = text.encode_utf16().collect();
        rt.DrawText(&wide, fmt, &r, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
        Ok(())
    }

    unsafe fn panel(rt: &ID2D1RenderTarget, r: D2D_RECT_F, color: D2D1_COLOR_F, radius: f32) -> Result<()> {
        let brush = rt.CreateSolidColorBrush(&color, None).map_err(win)?;
        rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: radius, radiusY: radius }, &brush);
        Ok(())
    }

    unsafe fn icon_bitmap(&mut self, path: &Path) -> Option<ID2D1Bitmap> {
        if let Some(cached) = self.icon_cache.get(path) {
            return cached.clone();
        }
        let rt = self.d2d_rt.clone()?;
        let source = self.icon_source?;
        let bitmap = source(path).and_then(|px| {
            if px.len() != (ICON_PX * ICON_PX * 4) as usize {
                return None;
            }
            let props = D2D1_BITMAP_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: 96.0,
                dpiY: 96.0,
            };
            rt.CreateBitmap(
                D2D_SIZE_U { width: ICON_PX, height: ICON_PX },
                Some(px.as_ptr() as *const std::ffi::c_void),
                ICON_PX * 4,
                &props,
            )
            .ok()
        });
        self.icon_cache.insert(path.to_path_buf(), bitmap.clone());
        bitmap
    }

    unsafe fn draw_ui(&mut self, ui: &UiFrame) -> Result<()> {
        let rt = self.d2d_rt.clone().ok_or(AetherError::Unavailable("no D2D target".into()))?;
        rt.BeginDraw();
        let white = rgba(0.95, 0.97, 1.0, 1.0);
        let muted = rgba(0.62, 0.68, 0.78, 1.0);
        Self::panel(&rt, rect(28.0, 24.0, 932.0, 94.0), rgba(0.055, 0.075, 0.11, 0.78), 22.0)?;
        Self::text(&rt, "\u{2315}", rect(52.0, 28.0, 88.0, 88.0), white, &self.title_format)?;
        let prompt = if ui.query.is_empty() { ui.placeholder.as_str() } else { ui.query.as_str() };
        let prompt_color = if ui.query.is_empty() { muted } else { white };
        Self::text(&rt, prompt, rect(94.0, 27.0, 890.0, 90.0), prompt_color, &self.title_format)?;
        if ui.results.is_empty() {
            Self::text(&rt, "No results", rect(42.0, 112.0, 640.0, 160.0), muted, &self.body_format)?;
        }
        for (i, item) in ui.results.iter().take(7).enumerate() {
            let y = 112.0 + i as f32 * 58.0;
            if i == ui.selected {
                Self::panel(&rt, rect(28.0, y, 660.0, y + 50.0), rgba(0.22, 0.38, 0.72, 0.58), 14.0)?;
            }
            let bitmap = match &item.icon {
                Some(p) => self.icon_bitmap(p),
                None => None,
            };
            match bitmap {
                Some(b) => {
                    let dest = rect(43.0, y + 9.0, 75.0, y + 41.0);
                    rt.DrawBitmap(&b, Some(&dest), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                }
                None => {
                    Self::panel(&rt, rect(42.0, y + 8.0, 76.0, y + 42.0), rgba(0.24, 0.50, 0.95, 0.9), 9.0)?;
                    Self::text(&rt, &item.glyph, rect(50.0, y + 8.0, 76.0, y + 42.0), white, &self.body_format)?;
                }
            }
            Self::text(&rt, &item.title, rect(90.0, y, 640.0, y + 30.0), white, &self.body_format)?;
            Self::text(&rt, &item.detail, rect(90.0, y + 23.0, 640.0, y + 48.0), muted, &self.small_format)?;
        }
        for (i, card) in ui.widgets.iter().take(3).enumerate() {
            let y = 112.0 + i as f32 * 142.0;
            Self::panel(&rt, rect(690.0, y, 932.0, y + 124.0), rgba(0.045, 0.065, 0.105, 0.76), 18.0)?;
            Self::text(&rt, &card.title, rect(710.0, y + 10.0, 910.0, y + 39.0), muted, &self.small_format)?;
            Self::text(&rt, &card.value, rect(710.0, y + 34.0, 910.0, y + 78.0), white, &self.title_format)?;
            Self::panel(&rt, rect(710.0, y + 91.0, 910.0, y + 99.0), rgba(0.15, 0.18, 0.24, 0.9), 4.0)?;
            let f = card.fraction.clamp(0.0, 1.0);
            Self::panel(&rt, rect(710.0, y + 91.0, 710.0 + 200.0 * f, y + 99.0), rgba(0.30, 0.60, 1.0, 1.0), 4.0)?;
        }
        Self::text(&rt, &ui.footer, rect(42.0, 556.0, 900.0, 584.0), muted, &self.small_format)?;
        rt.EndDraw(None, None).map_err(win)
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<()> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        unsafe {
            self.icon_cache.clear();
            self.d2d_rt = None;
            self.rtv = None;
            self.context.OMSetRenderTargets(None, None);
            self.context.Flush();
            self.swapchain
                .ResizeBuffers(0, width, height, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))
                .map_err(win)?;
            self.width = width;
            self.height = height;
            let pair = Self::make_backdrop(&self.device, &self.context, width, height)?;
            self.backdrop = pair.0;
            self.backdrop_srv = pair.1;
            self.create_targets()
        }
    }
}
