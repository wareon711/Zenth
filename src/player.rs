use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;
use std::time::Duration;
use windows::core::{implement, BSTR, Interface, PCSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0,
    D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
    D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Buffer, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread,
    ID3D11PixelShader, ID3D11RenderTargetView, ID3D11SamplerState, ID3D11ShaderResourceView,
    ID3D11Texture2D, ID3D11VertexShader, D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_RENDER_TARGET,
    D3D11_BIND_SHADER_RESOURCE, D3D11_BUFFER_DESC, D3D11_COMPARISON_NEVER,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
    D3D11_FILTER_MIN_MAG_MIP_LINEAR, D3D11_SAMPLER_DESC, D3D11_SDK_VERSION, D3D11_TEXTURE2D_DESC,
    D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_USAGE_DEFAULT, D3D11_VIEWPORT,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIDevice1, IDXGIDevice3, IDXGIFactory2, IDXGISwapChain1, DXGI_PRESENT,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};
use windows::Win32::Media::MediaFoundation::{
    CLSID_MFMediaEngineClassFactory, IMFMediaEngine, IMFMediaEngineClassFactory,
    IMFMediaEngineNotify, IMFMediaEngineNotify_Impl, IMFDXGIDeviceManager, MFARGB,
    MFCreateAttributes, MFCreateDXGIDeviceManager, MFStartup, MFVideoNormalizedRect,
    MFSTARTUP_NOSOCKET, MF_MEDIA_ENGINE_CALLBACK, MF_MEDIA_ENGINE_DXGI_MANAGER,
    MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, MF_VERSION,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};

enum Cmd {
    Play {
        wall: isize,
        path: PathBuf,
        sw: i32,
        sh: i32,
        fit: u8,
        speed: u32,
        volume: u32,
    },
    Pause(bool),
    Apply {
        fit: u8,
        speed: u32,
        volume: u32,
    },
    Stop,
}

static TX: OnceLock<Sender<Cmd>> = OnceLock::new();

fn tx() -> &'static Sender<Cmd> {
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || render_thread(rx));
        tx
    })
}

pub unsafe fn init_mf() {
    let _ = tx();
}

pub unsafe fn stop() {
    if let Some(t) = TX.get() {
        let _ = t.send(Cmd::Stop);
    }
}

pub unsafe fn play(wall: isize, path: &Path, sw: i32, sh: i32, fit: u8, speed: u32, volume: u32) -> bool {
    let _ = tx().send(Cmd::Play {
        wall,
        path: path.to_path_buf(),
        sw,
        sh,
        fit,
        speed,
        volume,
    });
    true
}

pub unsafe fn set_paused(paused: bool) {
    if let Some(t) = TX.get() {
        let _ = t.send(Cmd::Pause(paused));
    }
}

pub unsafe fn apply(fit: u8, speed: u32, volume: u32) {
    if let Some(t) = TX.get() {
        let _ = t.send(Cmd::Apply { fit, speed, volume });
    }
}

#[implement(IMFMediaEngineNotify)]
struct Notify;
impl IMFMediaEngineNotify_Impl for Notify_Impl {
    fn EventNotify(&self, _event: u32, _param1: usize, _param2: u32) -> windows::core::Result<()> {
        Ok(())
    }
}

struct Gpu {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    dxgi_mgr: IMFDXGIDeviceManager,
}

struct Blender {
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    samp: ID3D11SamplerState,
    cb: ID3D11Buffer,
    tex_a: ID3D11Texture2D,
    tex_b: ID3D11Texture2D,
    srv_a: ID3D11ShaderResourceView,
    srv_b: ID3D11ShaderResourceView,
}

const HLSL: &str = r#"
Texture2D texA : register(t0);
Texture2D texB : register(t1);
SamplerState samp : register(s0);
cbuffer Params : register(b0) { float alpha; float3 pad; };
struct VOut { float4 pos : SV_Position; float2 uv : TEXCOORD; };
VOut VS(uint id : SV_VertexID) {
    VOut o;
    o.uv = float2((id << 1) & 2, id & 2);
    o.pos = float4(o.uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return o;
}
float4 PS(VOut i) : SV_Target {
    float4 a = texA.Sample(samp, i.uv);
    float4 b = texB.Sample(samp, i.uv);
    return lerp(a, b, alpha);
}
"#;

unsafe fn compile_shader(entry: &[u8], target: &[u8]) -> Option<Vec<u8>> {
    let mut blob = None;
    D3DCompile(
        HLSL.as_ptr() as *const _,
        HLSL.len(),
        PCSTR::null(),
        None,
        None,
        PCSTR(entry.as_ptr()),
        PCSTR(target.as_ptr()),
        0,
        0,
        &mut blob,
        None,
    )
    .ok()?;
    let b = blob?;
    let ptr = b.GetBufferPointer() as *const u8;
    let len = b.GetBufferSize();
    Some(std::slice::from_raw_parts(ptr, len).to_vec())
}

unsafe fn create_blender(device: &ID3D11Device, sw: i32, sh: i32) -> Option<Blender> {
    let vs_bc = compile_shader(b"VS\0", b"vs_4_0\0")?;
    let ps_bc = compile_shader(b"PS\0", b"ps_4_0\0")?;
    let mut vs = None;
    let mut ps = None;
    device.CreateVertexShader(&vs_bc, None, Some(&mut vs)).ok()?;
    device.CreatePixelShader(&ps_bc, None, Some(&mut ps)).ok()?;

    let sdesc = D3D11_SAMPLER_DESC {
        Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
        AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
        ComparisonFunc: D3D11_COMPARISON_NEVER,
        MaxLOD: f32::MAX,
        ..Default::default()
    };
    let mut samp = None;
    device.CreateSamplerState(&sdesc, Some(&mut samp)).ok()?;

    let cdesc = D3D11_BUFFER_DESC {
        ByteWidth: 16,
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
        ..Default::default()
    };
    let mut cb = None;
    device.CreateBuffer(&cdesc, None, Some(&mut cb)).ok()?;

    let tdesc = D3D11_TEXTURE2D_DESC {
        Width: sw.max(1) as u32,
        Height: sh.max(1) as u32,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Usage: D3D11_USAGE_DEFAULT,
        BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
        ..Default::default()
    };
    let mut tex_a = None;
    let mut tex_b = None;
    device.CreateTexture2D(&tdesc, None, Some(&mut tex_a)).ok()?;
    device.CreateTexture2D(&tdesc, None, Some(&mut tex_b)).ok()?;
    let (tex_a, tex_b) = (tex_a?, tex_b?);

    let mut srv_a = None;
    let mut srv_b = None;
    device.CreateShaderResourceView(&tex_a, None, Some(&mut srv_a)).ok()?;
    device.CreateShaderResourceView(&tex_b, None, Some(&mut srv_b)).ok()?;

    Some(Blender {
        vs: vs?,
        ps: ps?,
        samp: samp?,
        cb: cb?,
        tex_a,
        tex_b,
        srv_a: srv_a?,
        srv_b: srv_b?,
    })
}

unsafe fn draw_blend(gpu: &Gpu, b: &Blender, back: &ID3D11Texture2D, sw: i32, sh: i32, alpha: f32) {
    let mut rtv: Option<ID3D11RenderTargetView> = None;
    if gpu.device.CreateRenderTargetView(back, None, Some(&mut rtv)).is_err() {
        return;
    }
    let Some(rtv) = rtv else { return };
    // Curva smootherstep (C2 continua) para una transición completamente imperceptible
    let s_alpha = alpha * alpha * alpha * (alpha * (alpha * 6.0 - 15.0) + 10.0);
    let data = [s_alpha, 0.0f32, 0.0, 0.0];
    gpu.ctx.UpdateSubresource(&b.cb, 0, None, data.as_ptr() as *const _, 0, 0);

    let vp = D3D11_VIEWPORT {
        TopLeftX: 0.0,
        TopLeftY: 0.0,
        Width: sw as f32,
        Height: sh as f32,
        MinDepth: 0.0,
        MaxDepth: 1.0,
    };
    gpu.ctx.OMSetRenderTargets(Some(&[Some(rtv)]), None);
    gpu.ctx.RSSetViewports(Some(&[vp]));
    gpu.ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    gpu.ctx.VSSetShader(&b.vs, None);
    gpu.ctx.PSSetShader(&b.ps, None);
    gpu.ctx.PSSetConstantBuffers(0, Some(&[Some(b.cb.clone())]));
    gpu.ctx.PSSetSamplers(0, Some(&[Some(b.samp.clone())]));
    gpu.ctx.PSSetShaderResources(0, Some(&[Some(b.srv_a.clone()), Some(b.srv_b.clone())]));
    gpu.ctx.Draw(3, 0);
    gpu.ctx.PSSetShaderResources(0, Some(&[None, None]));
}

unsafe fn create_gpu() -> Option<Gpu> {
    let levels = [
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_1,
        D3D_FEATURE_LEVEL_10_0,
    ];
    let mut dev: Option<ID3D11Device> = None;
    let mut ctx: Option<ID3D11DeviceContext> = None;
    let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT;
    if D3D11CreateDevice(
        None,
        D3D_DRIVER_TYPE_HARDWARE,
        Default::default(),
        flags,
        Some(&levels),
        D3D11_SDK_VERSION,
        Some(&mut dev),
        None,
        Some(&mut ctx),
    )
    .is_err()
    {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_WARP,
            Default::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut dev),
            None,
            Some(&mut ctx),
        )
        .ok()?;
    }
    let (device, ctx) = (dev?, ctx?);
    if let Ok(mt) = device.cast::<ID3D11Multithread>() {
        let _ = mt.SetMultithreadProtected(true);
    }
    if let Ok(dxgi) = device.cast::<IDXGIDevice1>() {
        let _ = dxgi.SetMaximumFrameLatency(1);
    }
    let mut token = 0u32;
    let mut mgr: Option<IMFDXGIDeviceManager> = None;
    MFCreateDXGIDeviceManager(&mut token, &mut mgr).ok()?;
    let dxgi_mgr = mgr?;
    dxgi_mgr.ResetDevice(&device, token).ok()?;
    Some(Gpu { device, ctx, dxgi_mgr })
}

unsafe fn create_swapchain(device: &ID3D11Device, wall: isize, sw: i32, sh: i32) -> Option<IDXGISwapChain1> {
    let dxgi_dev: IDXGIDevice = device.cast().ok()?;
    let adapter = dxgi_dev.GetAdapter().ok()?;
    let factory: IDXGIFactory2 = adapter.GetParent().ok()?;
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: sw.max(1) as u32,
        Height: sh.max(1) as u32,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        Stereo: false.into(),
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 2,
        Scaling: Default::default(),
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        AlphaMode: DXGI_ALPHA_MODE_IGNORE,
        Flags: 0,
    };
    factory
        .CreateSwapChainForHwnd(device, HWND(wall as _), &desc, None, None)
        .ok()
}

unsafe fn create_engine(gpu: &Gpu, url: &str, speed: u32, volume: u32, autoplay: bool) -> Option<IMFMediaEngine> {
    let factory: IMFMediaEngineClassFactory =
        CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER).ok()?;
    let mut attrs = None;
    MFCreateAttributes(&mut attrs, 4).ok()?;
    let attrs = attrs?;
    attrs
        .SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, DXGI_FORMAT_B8G8R8A8_UNORM.0 as u32)
        .ok()?;
    attrs.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &gpu.dxgi_mgr).ok()?;
    let notify: IMFMediaEngineNotify = Notify.into();
    attrs.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &notify).ok()?;

    let engine = factory.CreateInstance(0, &attrs).ok()?;
    let _ = engine.SetLoop(false);
    let _ = engine.SetAutoPlay(autoplay);
    let _ = engine.SetPlaybackRate(speed as f64 / 100.0);
    if autoplay {
        let _ = engine.SetMuted(volume == 0);
        let _ = engine.SetVolume(volume as f64 / 100.0);
    } else {
        let _ = engine.SetMuted(true);
        let _ = engine.SetVolume(0.0);
    }
    engine.SetSource(&BSTR::from(url)).ok()?;
    if autoplay {
        let _ = engine.Play();
    } else {
        let _ = engine.Load();
    }
    Some(engine)
}

unsafe fn calc_rects(engine: &IMFMediaEngine, sw: i32, sh: i32, fit: u8) -> Option<(MFVideoNormalizedRect, RECT)> {
    let (mut vw, mut vh) = (0u32, 0u32);
    let _ = engine.GetNativeVideoSize(Some(&mut vw), Some(&mut vh));
    if vw == 0 || vh == 0 || sw <= 0 || sh <= 0 {
        return None;
    }
    let mut src = MFVideoNormalizedRect { left: 0.0, top: 0.0, right: 1.0, bottom: 1.0 };
    let mut dst = RECT { left: 0, top: 0, right: sw, bottom: sh };
    let va = vw as f32 / vh as f32;
    let sa = sw as f32 / sh as f32;
    match fit {
        0 => {
            if va > sa {
                let keep = sa / va;
                let pad = (1.0 - keep) * 0.5;
                src.left = pad;
                src.right = 1.0 - pad;
            } else if sa > va {
                let keep = va / sa;
                let pad = (1.0 - keep) * 0.5;
                src.top = pad;
                src.bottom = 1.0 - pad;
            }
        }
        1 => {
            if va > sa {
                let h = (sw as f32 / va) as i32;
                dst.top = (sh - h) / 2;
                dst.bottom = dst.top + h;
            } else {
                let w = (sh as f32 * va) as i32;
                dst.left = (sw - w) / 2;
                dst.right = dst.left + w;
            }
        }
        _ => {}
    }
    Some((src, dst))
}

fn shutdown_engine(e: &mut Option<IMFMediaEngine>) {
    if let Some(eng) = e.take() {
        unsafe {
            let _ = eng.Pause();
            let _ = eng.Shutdown();
        }
    }
}

fn trim_process(gpu: &Gpu) {
    unsafe {
        if let Ok(d3) = gpu.device.cast::<IDXGIDevice3>() {
            d3.Trim();
        }
        windows_sys::Win32::System::Memory::SetProcessWorkingSetSizeEx(
            windows_sys::Win32::System::Threading::GetCurrentProcess(),
            usize::MAX,
            usize::MAX,
            0,
        );
    }
}

fn is_still_ext(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| matches!(e.to_ascii_lowercase().as_str(), "jpg" | "jpeg" | "png" | "bmp" | "webp"))
        .unwrap_or(false)
}

struct RenderState {
    gpu: Gpu,
    sc: Option<IDXGISwapChain1>,
    blender: Option<Blender>,
    active: Option<IMFMediaEngine>,
    standby: Option<IMFMediaEngine>,
    last_url: String,
    is_still: bool,
    saved_pos: f64,
    sw: i32,
    sh: i32,
    fit: u8,
    speed: u32,
    volume: u32,
    paused: bool,
    warming: bool,
    blending: bool,
    fade_start_pos: f64,
    fade_end_pos: f64,
    last_pts: i64,
}

impl RenderState {
    unsafe fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Play { wall, path, sw, sh, fit, speed, volume } => {
                shutdown_engine(&mut self.active);
                shutdown_engine(&mut self.standby);
                self.sw = sw;
                self.sh = sh;
                self.fit = fit;
                self.speed = speed;
                self.volume = volume;
                self.paused = false;
                self.warming = false;
                self.blending = false;
                self.last_pts = -1;
                self.saved_pos = 0.0;
                self.is_still = is_still_ext(&path);
                if self.sc.is_none() {
                    self.sc = create_swapchain(&self.gpu.device, wall, sw, sh);
                }
                if !self.is_still && self.blender.is_none() {
                    self.blender = create_blender(&self.gpu.device, sw, sh);
                }
                self.last_url = format!("file:///{}", path.to_string_lossy().replace('\\', "/"));
                self.active = create_engine(&self.gpu, &self.last_url, speed, volume, true);
                if !self.is_still {
                    self.standby = create_engine(&self.gpu, &self.last_url, speed, volume, false);
                }
            }
            Cmd::Pause(p) => {
                self.paused = p;
                if p && self.last_pts == -1 {
                    return;
                }
                if p {
                    if let Some(eng) = &self.active {
                        let _ = eng.Pause();
                    }
                    if let Some(eng) = &self.standby {
                        let _ = eng.Pause();
                    }
                    self.warming = false;
                    self.blending = false;
                    trim_process(&self.gpu);
                } else if !self.is_still {
                    if self.blender.is_none() {
                        self.blender = create_blender(&self.gpu.device, self.sw, self.sh);
                    }
                    if let Some(eng) = &self.active {
                        let _ = eng.Play();
                    } else if !self.last_url.is_empty() {
                        let eng = create_engine(&self.gpu, &self.last_url, self.speed, self.volume, true);
                        if let Some(e) = &eng {
                            if self.saved_pos > 0.1 {
                                let _ = e.SetCurrentTime(self.saved_pos);
                            }
                        }
                        self.active = eng;
                    }
                    if self.standby.is_none() && !self.last_url.is_empty() {
                        self.standby = create_engine(&self.gpu, &self.last_url, self.speed, self.volume, false);
                    }
                }
            }
            Cmd::Apply { fit, speed, volume } => {
                self.fit = fit;
                self.speed = speed;
                self.volume = volume;
                if let Some(eng) = &self.active {
                    let _ = eng.SetPlaybackRate(speed as f64 / 100.0);
                    let _ = eng.SetMuted(volume == 0);
                    let _ = eng.SetVolume(volume as f64 / 100.0);
                }
                if let Some(eng) = &self.standby {
                    let _ = eng.SetPlaybackRate(speed as f64 / 100.0);
                }
            }
            Cmd::Stop => {
                shutdown_engine(&mut self.active);
                shutdown_engine(&mut self.standby);
                self.last_url.clear();
                self.sc = None;
                self.blender = None;
                self.paused = true;
                self.warming = false;
                self.blending = false;
                trim_process(&self.gpu);
            }
        }
    }
}

fn render_thread(rx: mpsc::Receiver<Cmd>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET);
        windows_sys::Win32::System::Threading::SetThreadPriority(
            windows_sys::Win32::System::Threading::GetCurrentThread(),
            1, // THREAD_PRIORITY_ABOVE_NORMAL
        );

        let Some(gpu) = create_gpu() else { return };
        let mut s = RenderState {
            gpu,
            sc: None,
            blender: None,
            active: None,
            standby: None,
            last_url: String::new(),
            is_still: false,
            saved_pos: 0.0,
            sw: 1920,
            sh: 1080,
            fit: 0,
            speed: 100,
            volume: 0,
            paused: false,
            warming: false,
            blending: false,
            fade_start_pos: 0.0,
            fade_end_pos: 1.0,
            last_pts: -1,
        };
        const FADE_SECS: f64 = 1.25;
        const EOF_MARGIN: f64 = 0.12;

        loop {
            while let Ok(cmd) = rx.try_recv() {
                s.handle(cmd);
            }

            if (s.paused && s.last_pts != -1) || s.active.is_none() || s.sc.is_none() {
                if s.paused && s.active.is_some() {
                    match rx.recv_timeout(Duration::from_secs(6)) {
                        Ok(cmd) => s.handle(cmd),
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            if let Some(eng) = &s.active {
                                s.saved_pos = eng.GetCurrentTime();
                            }
                            shutdown_engine(&mut s.active);
                            shutdown_engine(&mut s.standby);
                            s.blender = None;
                            trim_process(&s.gpu);
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                } else {
                    match rx.recv() {
                        Ok(cmd) => s.handle(cmd),
                        Err(_) => break,
                    }
                }
                continue;
            }

            // Pre-arrancar standby con margen antes de EOF, sincronizando alpha al reloj real del video
            if !s.is_still && !s.blending {
                if let (Some(act), Some(stb)) = (&s.active, &s.standby) {
                    let dur = act.GetDuration();
                    let cur = act.GetCurrentTime();
                    if dur.is_finite() && dur > 1.8 {
                        let fade_d = FADE_SECS.min((dur - EOF_MARGIN) * 0.30).max(0.35);
                        let end_pos = (dur - EOF_MARGIN).max(fade_d + 0.1);
                        let start_pos = (end_pos - fade_d).max(0.0);
                        if !s.warming && cur >= (start_pos - 0.18).max(0.0) {
                            let _ = stb.SetPlaybackRate(s.speed as f64 / 100.0);
                            let _ = stb.SetMuted(s.volume == 0);
                            let _ = stb.SetVolume(0.0);
                            let _ = stb.Play();
                            s.warming = true;
                        }
                        if s.warming && cur >= start_pos {
                            let stb_ready = stb.OnVideoStreamTick().unwrap_or(-1) >= 0;
                            if stb_ready || cur >= start_pos + 0.08 {
                                s.warming = false;
                                s.blending = true;
                                s.fade_start_pos = cur;
                                s.fade_end_pos = end_pos;
                            }
                        }
                    } else if act.IsEnded().as_bool() {
                        let _ = act.SetCurrentTime(0.0);
                        let _ = act.Play();
                    }
                }
            }

            if s.blending {
                if let (Some(act), Some(stb), Some(swap), Some(b)) =
                    (&s.active, &s.standby, &s.sc, &s.blender)
                {
                    let cur = act.GetCurrentTime();
                    let span = (s.fade_end_pos - s.fade_start_pos).max(0.20);
                    let alpha = if act.IsEnded().as_bool() {
                        1.0f32
                    } else {
                        ((cur - s.fade_start_pos) / span).clamp(0.0, 1.0) as f32
                    };
                    if s.volume > 0 {
                        let base_v = s.volume as f64 / 100.0;
                        let _ = act.SetVolume(base_v * (1.0 - alpha as f64));
                        let _ = stb.SetVolume(base_v * (alpha as f64));
                    }
                    let _ = act.OnVideoStreamTick();
                    let _ = stb.OnVideoStreamTick();
                    if let (Some((src_a, dst_a)), Some((src_b, dst_b)), Ok(back)) = (
                        calc_rects(act, s.sw, s.sh, s.fit),
                        calc_rects(stb, s.sw, s.sh, s.fit),
                        swap.GetBuffer::<ID3D11Texture2D>(0),
                    ) {
                        let bg = MFARGB { rgbRed: 0, rgbGreen: 0, rgbBlue: 0, rgbAlpha: 255 };
                        let ok_a = act.TransferVideoFrame(&b.tex_a, Some(&src_a), &dst_a, Some(&bg)).is_ok();
                        let ok_b = stb.TransferVideoFrame(&b.tex_b, Some(&src_b), &dst_b, Some(&bg)).is_ok();
                        if ok_a && ok_b {
                            draw_blend(&s.gpu, b, &back, s.sw, s.sh, alpha);
                            let _ = swap.Present(1, DXGI_PRESENT(0));
                        }
                    }
                    if alpha >= 1.0 {
                        let _ = act.SetMuted(true);
                        let _ = act.SetVolume(0.0);
                        let _ = act.Pause();
                        let _ = act.SetCurrentTime(0.0);
                        let _ = stb.SetMuted(s.volume == 0);
                        let _ = stb.SetVolume(s.volume as f64 / 100.0);
                        std::mem::swap(&mut s.active, &mut s.standby);
                        s.blending = false;
                        s.warming = false;
                        s.last_pts = -1;
                    }
                } else {
                    s.blending = false;
                }
            } else if let (Some(eng), Some(swap)) = (&s.active, &s.sc) {
                let pts = eng.OnVideoStreamTick().unwrap_or(-1);
                if pts >= 0 && pts != s.last_pts {
                    if let (Some((src, dst)), Ok(back)) = (
                        calc_rects(eng, s.sw, s.sh, s.fit),
                        swap.GetBuffer::<ID3D11Texture2D>(0),
                    ) {
                        let bg = MFARGB { rgbRed: 0, rgbGreen: 0, rgbBlue: 0, rgbAlpha: 255 };
                        if eng.TransferVideoFrame(&back, Some(&src), &dst, Some(&bg)).is_ok() {
                            s.last_pts = pts;
                            let _ = swap.Present(1, DXGI_PRESENT(0));
                            if s.is_still {
                                shutdown_engine(&mut s.active);
                                trim_process(&s.gpu);
                            } else if s.paused {
                                let _ = eng.Pause();
                                trim_process(&s.gpu);
                            }
                        }
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(4));
                }
            }
        }
        shutdown_engine(&mut s.active);
        shutdown_engine(&mut s.standby);
    }
}
