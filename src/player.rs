use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows::core::{implement, BSTR, Interface};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0,
    D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11CreateDevice, ID3D11Device, ID3D11DeviceContext, ID3D11Multithread,
    ID3D11Texture2D, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
    D3D11_SDK_VERSION,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_IGNORE, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    IDXGIDevice, IDXGIDevice1, IDXGIDevice3, IDXGIFactory2, IDXGISwapChain1, DXGI_PRESENT,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_DISCARD, DXGI_USAGE_RENDER_TARGET_OUTPUT,
};

#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(uPeriod: u32) -> u32;
    fn timeEndPeriod(uPeriod: u32) -> u32;
}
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
    _ctx: ID3D11DeviceContext,
    dxgi_mgr: IMFDXGIDeviceManager,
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
    Some(Gpu { device, _ctx: ctx, dxgi_mgr })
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
        BufferCount: 3,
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
    standby_ready: bool,
    preroll_started: bool,
    stb_warmed: bool,
    stb_pause_pos: f64,
    reset_at: Option<Instant>,
    last_frame_at: Instant,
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
                self.standby_ready = false;
                self.preroll_started = false;
                self.stb_warmed = false;
                self.stb_pause_pos = 0.0;
                self.reset_at = None;
                self.last_frame_at = Instant::now();
                self.last_pts = -1;
                self.saved_pos = 0.0;
                self.is_still = is_still_ext(&path);
                if self.sc.is_none() {
                    self.sc = create_swapchain(&self.gpu.device, wall, sw, sh);
                }
                self.last_url = format!("file:///{}", path.to_string_lossy().replace('\\', "/"));
                self.active = create_engine(&self.gpu, &self.last_url, speed, volume, true);
                if !self.is_still {
                    // Segundo motor silenciado: decodifica el fotograma 0 y se pausa listo para el relevo sin transición
                    self.standby = create_engine(&self.gpu, &self.last_url, speed, 0, true);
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
                    self.preroll_started = false;
                    self.stb_warmed = false;
                    self.reset_at = None;
                    trim_process(&self.gpu);
                } else if !self.is_still {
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
                        self.standby = create_engine(&self.gpu, &self.last_url, self.speed, 0, true);
                        self.standby_ready = false;
                        self.preroll_started = false;
                        self.stb_warmed = false;
                        self.reset_at = None;
                    } else if !self.standby_ready {
                        if let Some(eng) = &self.standby {
                            let _ = eng.Play();
                        }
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
                self.paused = true;
                self.standby_ready = false;
                self.preroll_started = false;
                self.stb_warmed = false;
                self.stb_pause_pos = 0.0;
                self.reset_at = None;
                trim_process(&self.gpu);
            }
        }
    }
}

fn render_thread(rx: mpsc::Receiver<Cmd>) {
    unsafe {
        timeBeginPeriod(1);
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = MFStartup(MF_VERSION, MFSTARTUP_NOSOCKET);
        windows_sys::Win32::System::Threading::SetThreadPriority(
            windows_sys::Win32::System::Threading::GetCurrentThread(),
            1, // THREAD_PRIORITY_ABOVE_NORMAL
        );

        let Some(gpu) = create_gpu() else {
            timeEndPeriod(1);
            return;
        };
        let mut s = RenderState {
            gpu,
            sc: None,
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
            standby_ready: false,
            preroll_started: false,
            stb_warmed: false,
            stb_pause_pos: 0.0,
            reset_at: None,
            last_frame_at: Instant::now(),
            last_pts: -1,
        };
        const PREROLL_SECS: f64 = 0.045;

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

            // Reinicio diferido del motor saliente: evita contención de decodificador justo en el corte del loop
            if let Some(at) = s.reset_at {
                if Instant::now() >= at {
                    s.reset_at = None;
                    if let Some(stb) = &s.standby {
                        let _ = stb.SetCurrentTime(0.0);
                        let _ = stb.Play();
                    }
                }
            }

            // Precalentar el segundo motor: esperar a que REALMENTE tenga datos de video decodificados (ReadyState >= 3)
            // Nota: OnVideoStreamTick() devuelve S_FALSE como Ok(0) en windows-rs, por eso hay que verificar ReadyState y GetCurrentTime > 0
            if !s.is_still && !s.standby_ready && s.reset_at.is_none() && !s.paused {
                if let Some(stb) = &s.standby {
                    let cur = stb.GetCurrentTime();
                    if !stb.IsSeeking().as_bool()
                        && stb.HasVideo().as_bool()
                        && stb.GetReadyState() >= 3
                        && cur > 0.0
                        && cur < 0.5
                    {
                        let _ = stb.Pause();
                        s.stb_pause_pos = stb.GetCurrentTime();
                        s.standby_ready = true;
                    }
                }
            }

            // Relevo directo sin crossfade: pre-arranca el motor en espera y cambia al instante sin seek en el corte
            if !s.is_still {
                if let (Some(act), Some(stb)) = (&s.active, &s.standby) {
                    let dur = act.GetDuration();
                    let cur = act.GetCurrentTime();
                    let rem = if dur.is_finite() { dur - cur } else { f64::INFINITY };
                    if dur.is_finite() && dur > 0.8 && s.standby_ready {
                        if !s.preroll_started && rem <= PREROLL_SECS {
                            let _ = stb.SetPlaybackRate(s.speed as f64 / 100.0);
                            let _ = stb.Play();
                            s.preroll_started = true;
                            s.stb_warmed = false;
                        }
                        if s.preroll_started && !s.stb_warmed && stb.GetCurrentTime() > s.stb_pause_pos + 0.005 {
                            s.stb_warmed = true;
                        }
                        let video_stalled_near_end =
                            rem <= 0.16 && s.last_frame_at.elapsed() >= Duration::from_millis(45) && s.stb_warmed;
                        if act.IsEnded().as_bool() || rem <= 0.016 || video_stalled_near_end {
                            let _ = act.Pause();
                            let _ = act.SetMuted(true);
                            let _ = act.SetVolume(0.0);
                            let _ = stb.SetMuted(s.volume == 0);
                            let _ = stb.SetVolume(s.volume as f64 / 100.0);
                            if !s.preroll_started {
                                let _ = stb.SetPlaybackRate(s.speed as f64 / 100.0);
                                let _ = stb.Play();
                            }
                            std::mem::swap(&mut s.active, &mut s.standby);
                            s.standby_ready = false;
                            s.preroll_started = false;
                            s.stb_warmed = false;
                            s.stb_pause_pos = 0.0;
                            s.reset_at = Some(Instant::now() + Duration::from_millis(300));
                            s.last_frame_at = Instant::now();
                            s.last_pts = -1;
                        }
                    } else if act.IsEnded().as_bool() {
                        let _ = act.SetCurrentTime(0.0);
                        let _ = act.Play();
                    }
                }
            }

            if let (Some(eng), Some(swap)) = (&s.active, &s.sc) {
                let pts = if eng.GetReadyState() >= 2 {
                    eng.OnVideoStreamTick().unwrap_or(-1)
                } else {
                    -1
                };
                if pts >= 0 && pts != s.last_pts {
                    if let (Some((src, dst)), Ok(back)) = (
                        calc_rects(eng, s.sw, s.sh, s.fit),
                        swap.GetBuffer::<ID3D11Texture2D>(0),
                    ) {
                        let bg = MFARGB { rgbRed: 0, rgbGreen: 0, rgbBlue: 0, rgbAlpha: 255 };
                        if eng.TransferVideoFrame(&back, Some(&src), &dst, Some(&bg)).is_ok() {
                            s.last_pts = pts;
                            s.last_frame_at = Instant::now();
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
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
        }
        shutdown_engine(&mut s.active);
        shutdown_engine(&mut s.standby);
        timeEndPeriod(1);
    }
}
