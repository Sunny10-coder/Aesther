//! Real native rendering: D3D11 device, a DXGI composition swapchain shown via
//! DirectComposition, and a fullscreen HLSL glass pass compiled at runtime with
//! D3DCompile and bound to the pipeline. This is not acrylic transparency: the
//! pixel shader samples a backdrop texture and applies refractive displacement,
//! chromatic dispersion and a Fresnel edge highlight each frame.

use aether_core::{tokens::GlassParams, AetherError, Result};
use windows::core::{Interface, PCSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCompile, D3DCOMPILE_OPTIMIZATION_LEVEL3};
use windows::Win32::Graphics::Direct3D::{
    ID3DBlob, D3D_DRIVER_TYPE_HARDWARE, D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;

const SHADER: &str = include_str!("../../../assets/shaders/glass.hlsl");

#[repr(C)]
#[derive(Clone, Copy)]
struct Cb {
    p: GlassParams,
}

pub struct Renderer {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    swapchain: IDXGISwapChain1,
    rtv: Option<ID3D11RenderTargetView>,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    cbuffer: ID3D11Buffer,
    sampler: ID3D11SamplerState,
    backdrop_srv: ID3D11ShaderResourceView,
    _dcomp_device: IDCompositionDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
    width: u32,
    height: u32,
}

fn blob(src: &str, entry: &[u8], target: &[u8]) -> Result<ID3DBlob> {
    unsafe {
        let mut code: Option<ID3DBlob> = None;
        let mut errors: Option<ID3DBlob> = None;
        let compiled = D3DCompile(
            src.as_ptr() as *const _,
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
        );
        if let Err(e) = compiled {
            if let Some(error_blob) = errors {
                let msg = std::slice::from_raw_parts(
                    error_blob.GetBufferPointer() as *const u8,
                    error_blob.GetBufferSize(),
                );
                tracing::error!("shader compile: {}", String::from_utf8_lossy(msg));
            }
            return Err(AetherError::Windows(e.code().0 as u32));
        }
        code.ok_or(AetherError::Windows(0x80004005))
    }
}

impl Renderer {
    pub fn new(hwnd: HWND, width: u32, height: u32) -> Result<Self> {
        unsafe {
            let mut device: Option<ID3D11Device> = None;
            let mut context: Option<ID3D11DeviceContext> = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                None,
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .map_err(|e| AetherError::Windows(e.code().0 as u32))?;
            let device = device.unwrap();
            let context = context.unwrap();

            let dxgi_device: IDXGIDevice = device
                .cast()
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;
            let adapter = dxgi_device
                .GetAdapter()
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;
            let factory: IDXGIFactory2 = adapter
                .GetParent()
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;

            let desc = DXGI_SWAP_CHAIN_DESC1 {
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
                .CreateSwapChainForComposition(&device, &desc, None)
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;

            let dcomp_device: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device)
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;
            let target = dcomp_device
                .CreateTargetForHwnd(hwnd, true)
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;
            let visual = dcomp_device
                .CreateVisual()
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;
            visual
                .SetContent(&swapchain)
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;
            target
                .SetRoot(&visual)
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;
            dcomp_device
                .Commit()
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;

            let vs_blob = blob(SHADER, b"vs_main\0", b"vs_5_0\0")?;
            let ps_blob = blob(SHADER, b"ps_main\0", b"ps_5_0\0")?;
            let vs_bytes = std::slice::from_raw_parts(
                vs_blob.GetBufferPointer() as *const u8,
                vs_blob.GetBufferSize(),
            );
            let ps_bytes = std::slice::from_raw_parts(
                ps_blob.GetBufferPointer() as *const u8,
                ps_blob.GetBufferSize(),
            );
            let mut vs = None;
            device
                .CreateVertexShader(vs_bytes, None, Some(&mut vs))
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;
            let mut ps = None;
            device
                .CreatePixelShader(ps_bytes, None, Some(&mut ps))
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;

            let cb_desc = D3D11_BUFFER_DESC {
                ByteWidth: std::mem::size_of::<Cb>() as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                ..Default::default()
            };
            let mut cbuffer = None;
            device
                .CreateBuffer(&cb_desc, None, Some(&mut cbuffer))
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;

            let samp = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            let mut sampler = None;
            device
                .CreateSamplerState(&samp, Some(&mut sampler))
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;

            let px: [u32; 4] = [0xFF1A2230, 0xFF24304A, 0xFF1A2230, 0xFF10161F];
            let tex_desc = D3D11_TEXTURE2D_DESC {
                Width: 2,
                Height: 2,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_IMMUTABLE,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                ..Default::default()
            };
            let init = D3D11_SUBRESOURCE_DATA {
                pSysMem: px.as_ptr() as *const _,
                SysMemPitch: 8,
                SysMemSlicePitch: 0,
            };
            let mut tex = None;
            device
                .CreateTexture2D(&tex_desc, Some(&init), Some(&mut tex))
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;
            let mut backdrop_srv = None;
            device
                .CreateShaderResourceView(tex.as_ref().unwrap(), None, Some(&mut backdrop_srv))
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;

            let mut r = Self {
                device,
                context,
                swapchain,
                rtv: None,
                vs: vs.unwrap(),
                ps: ps.unwrap(),
                cbuffer: cbuffer.unwrap(),
                sampler: sampler.unwrap(),
                backdrop_srv: backdrop_srv.unwrap(),
                _dcomp_device: dcomp_device,
                _target: target,
                _visual: visual,
                width,
                height,
            };
            r.create_rtv()?;
            Ok(r)
        }
    }

    fn create_rtv(&mut self) -> Result<()> {
        unsafe {
            let back: ID3D11Texture2D = self
                .swapchain
                .GetBuffer(0)
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;
            let mut rtv = None;
            self.device
                .CreateRenderTargetView(&back, None, Some(&mut rtv))
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;
            self.rtv = rtv;
            Ok(())
        }
    }

    pub fn render(&mut self, params: GlassParams) -> Result<()> {
        unsafe {
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(
                    &self.cbuffer,
                    0,
                    D3D11_MAP_WRITE_DISCARD,
                    0,
                    Some(&mut mapped),
                )
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;
            let mut p = params;
            p.resolution = [self.width as f32, self.height as f32];
            std::ptr::copy_nonoverlapping(
                &Cb { p } as *const _ as *const u8,
                mapped.pData as *mut u8,
                std::mem::size_of::<Cb>(),
            );
            self.context.Unmap(&self.cbuffer, 0);

            let rtv = self.rtv.clone();
            self.context.OMSetRenderTargets(Some(&[rtv.clone()]), None);
            let vp = D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: self.width as f32,
                Height: self.height as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            };
            self.context.RSSetViewports(Some(&[vp]));
            if let Some(rtv) = &rtv {
                self.context
                    .ClearRenderTargetView(rtv, &[0.0, 0.0, 0.0, 0.0]);
            }
            self.context
                .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
            self.context.VSSetShader(&self.vs, None);
            self.context.PSSetShader(&self.ps, None);
            self.context
                .PSSetConstantBuffers(0, Some(&[Some(self.cbuffer.clone())]));
            self.context
                .PSSetShaderResources(0, Some(&[Some(self.backdrop_srv.clone())]));
            self.context
                .PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            self.context.Draw(4, 0);

            let params_present = DXGI_PRESENT_PARAMETERS::default();
            self.swapchain
                .Present1(1, DXGI_PRESENT(0), &params_present)
                .ok()
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;
            Ok(())
        }
    }

    pub fn resize(&mut self, width: u32, height: u32) -> Result<()> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        unsafe {
            self.rtv = None;
            self.swapchain
                .ResizeBuffers(0, width, height, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))
                .map_err(|e| AetherError::Windows(e.code().0 as u32))?;
            self.width = width;
            self.height = height;
            self.create_rtv()
        }
    }
}
