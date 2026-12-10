use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use windows::core::{HSTRING, Interface};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_POINT_2F, D2D_RECT_F,
    D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1RenderTarget,
    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_BITMAP_PROPERTIES, D2D1_ELLIPSE,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_BLACK, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_LIGHT,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::HDC as WinHDC;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL, CLSCTX_INPROC_SERVER};
use windows::Win32::System::SystemInformation::{
    GetLocalTime, GetSystemTime, GetSystemTimeAsFileTime, GetTickCount64, GlobalMemoryStatusEx,
    MEMORYSTATUSEX,
};
use windows_sys::Win32::Foundation::{FILETIME, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, ScreenToClient,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
};
use windows_sys::Win32::NetworkManagement::IpHelper::{GetIfTable, MIB_IFTABLE};
use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::Threading::GetSystemTimes;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, ReleaseCapture, SetCapture, KEYEVENTF_KEYUP, VK_LWIN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetCursorPos, GetSystemMetrics, KillTimer, LoadCursorW,
    PostMessageW, RegisterClassW, SetCursor, SetTimer, SetWindowPos, ShowWindow,
    UpdateLayeredWindow, HWND_BOTTOM, IDC_ARROW, IDC_HAND, MA_NOACTIVATE, SM_CXSCREEN, SM_CYSCREEN,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA, WM_APP, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_RBUTTONDOWN, WM_SETCURSOR, WM_TIMER, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT, WS_POPUP,
};

pub const WIDGET_COUNT: usize = 14;
const WM_MEDIA_UPD: u32 = WM_APP + 10;

#[derive(Clone, Copy, PartialEq)]
pub struct WidgetItem {
    pub on: bool,
    pub color: u32,
    pub accent: u32,
    pub alpha: u8,
    pub style: u8,
    pub pos: u8,
    pub scale: u16,
    pub font: u8,
    pub radius: u8,
    pub ox: i16,
    pub oy: i16,
}

impl WidgetItem {
    pub const fn def(pos: u8) -> Self {
        Self {
            on: false,
            color: 0xFFFFFF,
            accent: 0x0A84FF,
            alpha: 96,
            style: 0,
            pos,
            scale: 100,
            font: 0,
            radius: 20,
            ox: 0,
            oy: 0,
        }
    }
}

pub const fn default_items() -> [WidgetItem; WIDGET_COUNT] {
    [
        WidgetItem::def(0), // 0: Reloj + fecha (Centro)
        WidgetItem::def(2), // 1: Reloj Analógico Minimal (Arr. Der)
        WidgetItem::def(3), // 2: Música / Apps conectadas (Abj. Izq)
        WidgetItem::def(1), // 3: Anillos de Actividad Apple (Arr. Izq)
        WidgetItem::def(1), // 4: CPU / RAM / Batería (Arr. Izq)
        WidgetItem::def(1), // 5: Disco C: (Arr. Izq)
        WidgetItem::def(2), // 6: Red ↓/↑ + IP (Arr. Der)
        WidgetItem::def(2), // 7: Calendario (Arr. Der)
        WidgetItem::def(6), // 8: Visualizador Cava (Abajo)
        WidgetItem::def(4), // 9: Nota / Conky (Abj. Der)
        WidgetItem::def(3), // 10: Neofetch Sistema (Abj. Izq)
        WidgetItem::def(2), // 11: Reloj Mundial (Arr. Der)
        WidgetItem::def(3), // 12: Enfoque 25m Interactivo (Abj. Izq)
        WidgetItem::def(5), // 13: Spotlight / Búsqueda Rápida (Arriba)
    ]
}

#[derive(Clone, Copy, PartialEq)]
pub struct WidgetCfg {
    pub items: [WidgetItem; WIDGET_COUNT],
    pub clock_24h: bool,
    pub clock_sec: bool,
}

impl WidgetCfg {
    pub fn any(&self) -> bool {
        self.items.iter().any(|w| w.on)
    }
    fn needs_1s(&self) -> bool {
        (self.items[0].on && self.clock_sec)
            || self.items[1].on
            || self.items[2].on
            || self.items[3].on
            || self.items[4].on
            || self.items[6].on
            || self.items[8].on
            || (self.items[12].on && unsafe { FOCUS_RUNNING })
    }
}

#[derive(Clone, Default)]
struct MediaState {
    title: String,
    artist: String,
    playing: bool,
    pos_secs: f64,
    dur_secs: f64,
    start_secs: f64,
    sampled_at: Option<Instant>,
    art_key: String,
    art_w: u32,
    art_h: u32,
    art_bgra: Vec<u8>,
}

enum MediaCmd {
    Prev,
    Toggle,
    Next,
    Seek(f64),
}

#[derive(Clone, Copy, Default)]
struct MediaHit {
    prev: [f32; 4],
    play: [f32; 4],
    next: [f32; 4],
    bar: [f32; 4],
}

impl MediaHit {
    fn in_rect(r: [f32; 4], x: f32, y: f32) -> bool {
        r[2] > r[0] && x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3]
    }
    fn in_bar(&self, x: f32, y: f32) -> bool {
        self.bar[2] > self.bar[0]
            && x >= self.bar[0] - 6.0
            && x <= self.bar[2] + 6.0
            && y >= self.bar[1] - 10.0
            && y <= self.bar[3] + 10.0
    }
}

struct D2D {
    dc_rt: ID2D1DCRenderTarget,
    rt: ID2D1RenderTarget,
    dw: IDWriteFactory,
}

static mut HWNDS: [HWND; WIDGET_COUNT] = [null_mut(); WIDGET_COUNT];
static mut FOCUS_RUNNING: bool = false;
static mut FOCUS_REM_SECS: u32 = 1500;
static mut FOCUS_LAST_TICK: u64 = 0;
static mut CFG: WidgetCfg = WidgetCfg {
    items: default_items(),
    clock_24h: true,
    clock_sec: false,
};
static mut D2D_CTX: Option<D2D> = None;
static mut PREV_IDLE: u64 = 0;
static mut PREV_TOT: u64 = 0;
static mut CPU_PCT: u32 = 0;
static mut PREV_RX: u64 = 0;
static mut PREV_TX: u64 = 0;
static mut NET_RX_BPS: u64 = 0;
static mut NET_TX_BPS: u64 = 0;
static mut LAST_MIN: u16 = 99;
static mut MEDIA_HIT: MediaHit = MediaHit {
    prev: [0.0; 4],
    play: [0.0; 4],
    next: [0.0; 4],
    bar: [0.0; 4],
};
static mut DRAGGING_SEEK: bool = false;

static PAUSED: AtomicBool = AtomicBool::new(false);
static MEDIA_ON: AtomicBool = AtomicBool::new(false);
static MEDIA_TX: OnceLock<Sender<MediaCmd>> = OnceLock::new();
static MEDIA_STATE: OnceLock<Mutex<MediaState>> = OnceLock::new();
static WIDGET_NOTE: Mutex<String> = Mutex::new(String::new());
static mut AUDIO_METER: Option<IAudioMeterInformation> = None;
static mut CAVA_BARS: [f32; 24] = [0.08; 24];
static mut CAVA_TICK: u32 = 0;

pub fn set_note(s: &str) {
    if let Ok(mut g) = WIDGET_NOTE.lock() {
        *g = s.chars().take(120).collect();
    }
}

unsafe fn sample_audio_peak() -> f32 {
    if (*(&raw const AUDIO_METER)).is_none() {
        if let Ok(en) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_INPROC_SERVER) {
            if let Ok(dev) = en.GetDefaultAudioEndpoint(eRender, eMultimedia) {
                if let Ok(m) = dev.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None) {
                    *(&raw mut AUDIO_METER) = Some(m);
                }
            }
        }
    }
    if let Some(m) = (*(&raw const AUDIO_METER)).as_ref() {
        if let Ok(p) = m.GetPeakValue() {
            return p.clamp(0.0, 1.0);
        }
    }
    0.0
}

fn media_state() -> &'static Mutex<MediaState> {
    MEDIA_STATE.get_or_init(|| Mutex::new(MediaState::default()))
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

unsafe fn decode_art_bgra(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    if bytes.is_empty() {
        return None;
    }
    let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
    let stream = wic.CreateStream().ok()?;
    stream.InitializeFromMemory(bytes).ok()?;
    let dec = wic.CreateDecoderFromStream(&stream, null(), WICDecodeMetadataCacheOnDemand).ok()?;
    let frame = dec.GetFrame(0).ok()?;
    let target = 160u32;
    let scaler = wic.CreateBitmapScaler().ok()?;
    scaler.Initialize(&frame, target, target, WICBitmapInterpolationModeFant).ok()?;
    let conv = wic.CreateFormatConverter().ok()?;
    conv.Initialize(
        &scaler,
        &GUID_WICPixelFormat32bppPBGRA,
        WICBitmapDitherTypeNone,
        None,
        0.0,
        WICBitmapPaletteTypeCustom,
    )
    .ok()?;
    let mut buf = vec![0u8; (target * target * 4) as usize];
    conv.CopyPixels(null(), target * 4, &mut buf).ok()?;
    Some((target, target, buf))
}

fn ensure_media_thread() {
    MEDIA_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<MediaCmd>();
        std::thread::spawn(move || unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(
                None,
                windows::Win32::System::Com::COINIT_MULTITHREADED,
            );
            let mut mgr: Option<GlobalSystemMediaTransportControlsSessionManager> = None;
            let mut cached_key = String::new();
            let mut cached_art: (u32, u32, Vec<u8>) = (0, 0, Vec::new());
            let mut last_sig: (String, String, bool, i64, i64) = (String::new(), String::new(), false, -1, -1);

            loop {
                if !MEDIA_ON.load(SeqCst) || PAUSED.load(SeqCst) {
                    let _ = rx.recv_timeout(Duration::from_millis(800));
                    continue;
                }

                // Procesar comandos interactivos inmediatamente
                let mut cmd_ran = false;
                while let Ok(cmd) = rx.try_recv() {
                    cmd_ran = true;
                    if mgr.is_none() {
                        if let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() {
                            mgr = op.get().ok();
                        }
                    }
                    if let Some(m) = &mgr {
                        if let Ok(sess) = m.GetCurrentSession() {
                            match cmd {
                                MediaCmd::Prev => {
                                    if let Ok(op) = sess.TrySkipPreviousAsync() {
                                        let _ = op.get();
                                    }
                                }
                                MediaCmd::Toggle => {
                                    if let Ok(op) = sess.TryTogglePlayPauseAsync() {
                                        let _ = op.get();
                                    }
                                }
                                MediaCmd::Next => {
                                    if let Ok(op) = sess.TrySkipNextAsync() {
                                        let _ = op.get();
                                    }
                                }
                                MediaCmd::Seek(frac) => {
                                    if let Ok(tl) = sess.GetTimelineProperties() {
                                        let s_t = tl.StartTime().map(|d| d.Duration).unwrap_or(0);
                                        let e_t = tl.EndTime().map(|d| d.Duration).unwrap_or(0);
                                        if e_t > s_t {
                                            let target = s_t + ((e_t - s_t) as f64 * frac.clamp(0.0, 1.0)) as i64;
                                            if let Ok(op) = sess.TryChangePlaybackPositionAsync(target) {
                                                let _ = op.get();
                                            }
                                            if let Ok(mut g) = media_state().lock() {
                                                g.pos_secs = ((target - s_t).max(0) as f64) / 10_000_000.0;
                                                g.sampled_at = Some(Instant::now());
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                if mgr.is_none() {
                    if let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() {
                        mgr = op.get().ok();
                    }
                }

                let mut st_new = MediaState::default();
                if let Some(m) = &mgr {
                    if let Ok(sess) = m.GetCurrentSession() {
                        st_new.playing = sess
                            .GetPlaybackInfo()
                            .and_then(|p| p.PlaybackStatus())
                            .map(|st| st == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
                            .unwrap_or(false);

                        if let Ok(tl) = sess.GetTimelineProperties() {
                            let s_t = tl.StartTime().map(|d| d.Duration).unwrap_or(0);
                            let e_t = tl.EndTime().map(|d| d.Duration).unwrap_or(0);
                            let p_t = tl.Position().map(|d| d.Duration).unwrap_or(0);
                            let upd_t = tl.LastUpdatedTime().map(|d| d.UniversalTime).unwrap_or(0);
                            let mut pos_s = ((p_t - s_t).max(0) as f64) / 10_000_000.0;
                            let dur_s = ((e_t - s_t).max(0) as f64) / 10_000_000.0;
                            // Compensar el tiempo transcurrido desde LastUpdatedTime para sincronización exacta
                            if st_new.playing && upd_t > 0 {
                                let ft = GetSystemTimeAsFileTime();
                                let now_t = (((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)) as i64;
                                if now_t > upd_t {
                                    let delta = ((now_t - upd_t) as f64) / 10_000_000.0;
                                    if delta < 7200.0 {
                                        pos_s += delta;
                                    }
                                }
                            }
                            if dur_s > 0.0 {
                                pos_s = pos_s.min(dur_s);
                            }
                            st_new.start_secs = (s_t as f64) / 10_000_000.0;
                            st_new.dur_secs = dur_s;
                            st_new.pos_secs = pos_s;
                            st_new.sampled_at = Some(Instant::now());
                        }

                        if let Ok(op) = sess.TryGetMediaPropertiesAsync() {
                            if let Ok(props) = op.get() {
                                st_new.title = props.Title().map(|s| s.to_string()).unwrap_or_default();
                                st_new.artist = props.Artist().map(|s| s.to_string()).unwrap_or_default();
                                let key = format!("{}\0{}", st_new.title, st_new.artist);
                                if key != cached_key {
                                    cached_key = key.clone();
                                    cached_art = (0, 0, Vec::new());
                                    if let Ok(thumb) = props.Thumbnail() {
                                        if let Ok(open_op) = thumb.OpenReadAsync() {
                                            if let Ok(stream) = open_op.get() {
                                                let sz = stream.Size().unwrap_or(0).min(4 * 1024 * 1024) as u32;
                                                if sz > 0 {
                                                    if let Ok(dr) = DataReader::CreateDataReader(&stream) {
                                                        if let Ok(load_op) = dr.LoadAsync(sz) {
                                                            if let Ok(loaded) = load_op.get() {
                                                                if loaded > 0 {
                                                                    let mut raw = vec![0u8; loaded as usize];
                                                                    if dr.ReadBytes(&mut raw).is_ok() {
                                                                        if let Some(dec) = decode_art_bgra(&raw) {
                                                                            cached_art = dec;
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                                st_new.art_key = cached_key.clone();
                                st_new.art_w = cached_art.0;
                                st_new.art_h = cached_art.1;
                                st_new.art_bgra = cached_art.2.clone();
                            }
                        }
                    }
                }

                let sig = (
                    st_new.title.clone(),
                    st_new.artist.clone(),
                    st_new.playing,
                    st_new.pos_secs as i64,
                    st_new.dur_secs as i64,
                );
                let changed = cmd_ran || sig != last_sig;
                last_sig = sig;

                if let Ok(mut g) = media_state().lock() {
                    *g = st_new;
                }
                if changed && !HWNDS[2].is_null() {
                    PostMessageW(HWNDS[2], WM_MEDIA_UPD, 0, 0);
                }

                match rx.recv_timeout(Duration::from_millis(250)) {
                    Ok(cmd) => {
                        if let Some(m) = &mgr {
                            if let Ok(sess) = m.GetCurrentSession() {
                                match cmd {
                                    MediaCmd::Prev => {
                                        if let Ok(op) = sess.TrySkipPreviousAsync() {
                                            let _ = op.get();
                                        }
                                    }
                                    MediaCmd::Toggle => {
                                        if let Ok(op) = sess.TryTogglePlayPauseAsync() {
                                            let _ = op.get();
                                        }
                                    }
                                    MediaCmd::Next => {
                                        if let Ok(op) = sess.TrySkipNextAsync() {
                                            let _ = op.get();
                                        }
                                    }
                                    MediaCmd::Seek(frac) => {
                                        if let Ok(tl) = sess.GetTimelineProperties() {
                                            let s_t = tl.StartTime().map(|d| d.Duration).unwrap_or(0);
                                            let e_t = tl.EndTime().map(|d| d.Duration).unwrap_or(0);
                                            if e_t > s_t {
                                                let target = s_t + ((e_t - s_t) as f64 * frac.clamp(0.0, 1.0)) as i64;
                                                if let Ok(op) = sess.TryChangePlaybackPositionAsync(target) {
                                                    let _ = op.get();
                                                }
                                                if let Ok(mut g) = media_state().lock() {
                                                    g.pos_secs = ((target - s_t).max(0) as f64) / 10_000_000.0;
                                                    g.sampled_at = Some(Instant::now());
                                                }
                                            }
                                        }
                                    }
                                }
                                if !HWNDS[2].is_null() {
                                    PostMessageW(HWNDS[2], WM_MEDIA_UPD, 0, 0);
                                }
                            }
                        }
                    }
                    Err(_) => {}
                }
            }
        });
        tx
    });
}

fn send_media_cmd(cmd: MediaCmd) {
    if let Some(tx) = MEDIA_TX.get() {
        let _ = tx.send(cmd);
    }
}

fn fmt_mmss(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    let m = s / 60;
    let r = s % 60;
    format!("{m}:{r:02}")
}

fn trunc_str(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        format!("{}…", s.chars().take(max_chars.saturating_sub(1)).collect::<String>())
    }
}

fn ft_u64(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | (f.dwLowDateTime as u64)
}

unsafe fn sample_cpu() -> u32 {
    let (mut idle, mut kern, mut user): (FILETIME, FILETIME, FILETIME) = (zeroed(), zeroed(), zeroed());
    if GetSystemTimes(&mut idle, &mut kern, &mut user) != 0 {
        let i = ft_u64(idle);
        let t = ft_u64(kern) + ft_u64(user);
        let di = i.saturating_sub(PREV_IDLE);
        let dt = t.saturating_sub(PREV_TOT);
        PREV_IDLE = i;
        PREV_TOT = t;
        if dt > 0 {
            CPU_PCT = ((dt.saturating_sub(di)) * 100 / dt).min(100) as u32;
        }
    }
    CPU_PCT
}

unsafe fn sample_net() -> (u64, u64) {
    let mut size: u32 = 0;
    let _ = GetIfTable(null_mut(), &mut size, 0);
    if size == 0 || size > 512 * 1024 {
        return (NET_RX_BPS, NET_TX_BPS);
    }
    let mut buf = vec![0u8; size as usize];
    if GetIfTable(buf.as_mut_ptr() as *mut MIB_IFTABLE, &mut size, 0) == 0 {
        let tbl = &*(buf.as_ptr() as *const MIB_IFTABLE);
        let rows = std::slice::from_raw_parts(tbl.table.as_ptr(), tbl.dwNumEntries as usize);
        let (mut rx, mut tx) = (0u64, 0u64);
        for r in rows {
            if r.dwType != 24 && r.dwOperStatus >= 4 {
                rx = rx.saturating_add(r.dwInOctets as u64);
                tx = tx.saturating_add(r.dwOutOctets as u64);
            }
        }
        if PREV_RX > 0 || PREV_TX > 0 {
            NET_RX_BPS = rx.saturating_sub(PREV_RX);
            NET_TX_BPS = tx.saturating_sub(PREV_TX);
        }
        PREV_RX = rx;
        PREV_TX = tx;
    }
    (NET_RX_BPS, NET_TX_BPS)
}

fn fmt_speed(bps: u64) -> String {
    if bps >= 1024 * 1024 {
        format!("{:.1} MB/s", bps as f64 / (1024.0 * 1024.0))
    } else if bps >= 1024 {
        format!("{} KB/s", bps / 1024)
    } else {
        format!("{bps} B/s")
    }
}

fn days_in_month(y: u16, m: u16) -> u16 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 { 29 } else { 28 },
        _ => 30,
    }
}

unsafe fn init_d2d() -> Option<&'static D2D> {
    if (*(&raw const D2D_CTX)).is_none() {
        let fac: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None).ok()?;
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            ..Default::default()
        };
        let dc_rt = fac.CreateDCRenderTarget(&props).ok()?;
        let rt: ID2D1RenderTarget = dc_rt.cast().ok()?;
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).ok()?;
        *(&raw mut D2D_CTX) = Some(D2D { dc_rt, rt, dw });
    }
    (*(&raw const D2D_CTX)).as_ref()
}

unsafe fn apply_seek_at(mx: f32) {
    let hit = *(&raw const MEDIA_HIT);
    let bw = (hit.bar[2] - hit.bar[0]).max(1.0);
    let frac = ((mx - hit.bar[0]) / bw).clamp(0.0, 1.0) as f64;
    if let Ok(mut g) = media_state().lock() {
        if g.dur_secs > 0.0 {
            g.pos_secs = g.dur_secs * frac;
            g.sampled_at = Some(Instant::now());
        }
    }
    send_media_cmd(MediaCmd::Seek(frac));
    redraw(false);
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_MOUSEACTIVATE {
        return MA_NOACTIVATE as LRESULT;
    }
    if msg == WM_MEDIA_UPD {
        redraw(false);
        return 0;
    }
    if hwnd == HWNDS[12] {
        match msg {
            WM_LBUTTONDOWN => {
                if FOCUS_REM_SECS == 0 {
                    FOCUS_REM_SECS = 1500;
                }
                FOCUS_RUNNING = !FOCUS_RUNNING;
                FOCUS_LAST_TICK = GetTickCount64();
                redraw(false);
                return 0;
            }
            WM_RBUTTONDOWN => {
                FOCUS_RUNNING = false;
                FOCUS_REM_SECS = 1500;
                redraw(false);
                return 0;
            }
            WM_SETCURSOR => {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                return 1;
            }
            _ => {}
        }
    }
    if hwnd == HWNDS[13] {
        match msg {
            WM_LBUTTONDOWN => {
                keybd_event(VK_LWIN as u8, 0, 0, 0);
                keybd_event(b'S', 0, 0, 0);
                keybd_event(b'S', 0, KEYEVENTF_KEYUP, 0);
                keybd_event(VK_LWIN as u8, 0, KEYEVENTF_KEYUP, 0);
                return 0;
            }
            WM_SETCURSOR => {
                SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                return 1;
            }
            _ => {}
        }
    }
    if hwnd == HWNDS[2] {
        match msg {
            WM_LBUTTONDOWN => {
                let mx = (lp & 0xFFFF) as i16 as f32;
                let my = ((lp >> 16) & 0xFFFF) as i16 as f32;
                let hit = *(&raw const MEDIA_HIT);
                if hit.in_bar(mx, my) {
                    DRAGGING_SEEK = true;
                    SetCapture(hwnd);
                    apply_seek_at(mx);
                } else if MediaHit::in_rect(hit.prev, mx, my) {
                    send_media_cmd(MediaCmd::Prev);
                } else if MediaHit::in_rect(hit.play, mx, my) {
                    if let Ok(mut g) = media_state().lock() {
                        g.playing = !g.playing;
                        g.sampled_at = Some(Instant::now());
                    }
                    send_media_cmd(MediaCmd::Toggle);
                    redraw(false);
                } else if MediaHit::in_rect(hit.next, mx, my) {
                    send_media_cmd(MediaCmd::Next);
                }
                return 0;
            }
            WM_MOUSEMOVE => {
                if DRAGGING_SEEK {
                    let mx = (lp & 0xFFFF) as i16 as f32;
                    apply_seek_at(mx);
                }
                return 0;
            }
            WM_LBUTTONUP => {
                if DRAGGING_SEEK {
                    DRAGGING_SEEK = false;
                    ReleaseCapture();
                }
                return 0;
            }
            WM_SETCURSOR => {
                let mut pt: POINT = zeroed();
                if GetCursorPos(&mut pt) != 0 && ScreenToClient(hwnd, &mut pt) != 0 {
                    let (mx, my) = (pt.x as f32, pt.y as f32);
                    let hit = *(&raw const MEDIA_HIT);
                    let over = hit.in_bar(mx, my)
                        || MediaHit::in_rect(hit.prev, mx, my)
                        || MediaHit::in_rect(hit.play, mx, my)
                        || MediaHit::in_rect(hit.next, mx, my);
                    SetCursor(LoadCursorW(null_mut(), if over { IDC_HAND } else { IDC_ARROW }));
                    return 1;
                }
            }
            _ => {}
        }
    }
    if msg == WM_TIMER && wp == 2 {
        if PAUSED.load(SeqCst) {
            return 0;
        }
        let c = *(&raw const CFG);
        if !c.any() {
            KillTimer(hwnd, 2);
            return 0;
        }
        let st = GetLocalTime();
        let min_changed = st.wMinute != LAST_MIN;
        if min_changed {
            LAST_MIN = st.wMinute;
        } else if !c.needs_1s() {
            return 0;
        }
        redraw(min_changed);
        return 0;
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

unsafe fn create_widget_hwnd(i: usize) -> HWND {
    if !HWNDS[i].is_null() {
        return HWNDS[i];
    }
    let hinst = GetModuleHandleW(null());
    let cls = w("FondoWidgets");
    let ex = if i == 2 || i == 12 || i == 13 {
        WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW
    } else {
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW
    };
    let h = CreateWindowExW(
        ex,
        cls.as_ptr(),
        null(),
        WS_POPUP,
        0,
        0,
        320,
        120,
        null_mut(),
        null_mut(),
        hinst,
        null(),
    );
    HWNDS[i] = h;
    h
}

pub unsafe fn init() {
    let hinst = GetModuleHandleW(null());
    let cls = w("FondoWidgets");
    let mut wc: WNDCLASSW = zeroed();
    wc.lpfnWndProc = Some(wndproc);
    wc.hInstance = hinst;
    wc.lpszClassName = cls.as_ptr();
    RegisterClassW(&wc);
    // Solo crear HWNDS[0] como host del timer; los demás se crean bajo demanda al activarse
    create_widget_hwnd(0);
    redraw(true);
}

pub unsafe fn set_cfg(c: WidgetCfg) {
    CFG = c;
    LAST_MIN = 99;
    MEDIA_ON.store(c.items[2].on, SeqCst);
    if c.items[2].on {
        ensure_media_thread();
    }
    let h0 = HWNDS[0];
    if !h0.is_null() {
        if c.any() {
            let ms = if c.items[8].on { 90 } else { 1000 };
            SetTimer(h0, 2, ms, None);
        } else {
            KillTimer(h0, 2);
            D2D_CTX = None;
        }
    }
    redraw(true);
}

pub unsafe fn set_paused(p: bool) {
    PAUSED.store(p, SeqCst);
    let c = *(&raw const CFG);
    if !p && c.any() {
        LAST_MIN = 99;
        redraw(true);
    }
}

pub unsafe fn keep_bottom() {
    let c = *(&raw const CFG);
    for i in 0..WIDGET_COUNT {
        if !HWNDS[i].is_null() && c.items[i].on {
            SetWindowPos(HWNDS[i], HWND_BOTTOM, 0, 0, 0, 0, 0x0001 | 0x0002 | SWP_NOACTIVATE);
        }
    }
}

unsafe fn text_fmt(dw: &IDWriteFactory, size: f32, font: u8, sub: bool, align: u8) -> Option<IDWriteTextFormat> {
    let (family, weight, fstyle) = if sub {
        match font {
            2 => ("Georgia", DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_STYLE_ITALIC),
            3 => ("Consolas", DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_STYLE_NORMAL),
            _ => ("Segoe UI Variable Display", DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_STYLE_NORMAL),
        }
    } else {
        match font {
            1 => ("Segoe UI Variable Display", DWRITE_FONT_WEIGHT_BLACK, DWRITE_FONT_STYLE_NORMAL),
            2 => ("Georgia", DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_STYLE_ITALIC),
            3 => ("Consolas", DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_STYLE_NORMAL),
            4 => ("Segoe UI Variable Display", DWRITE_FONT_WEIGHT_LIGHT, DWRITE_FONT_STYLE_NORMAL),
            _ => ("Segoe UI Variable Display", DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_STYLE_NORMAL),
        }
    };
    let fmt = dw
        .CreateTextFormat(
            &HSTRING::from(family),
            None,
            weight,
            fstyle,
            DWRITE_FONT_STRETCH_NORMAL,
            size.max(8.0),
            &HSTRING::from("es-ES"),
        )
        .ok()?;
    let ta = match align {
        1 => DWRITE_TEXT_ALIGNMENT_LEADING,
        2 => DWRITE_TEXT_ALIGNMENT_TRAILING,
        _ => DWRITE_TEXT_ALIGNMENT_CENTER,
    };
    let _ = fmt.SetTextAlignment(ta);
    let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
    Some(fmt)
}

fn widget_size(idx: usize, it: &WidgetItem, clock_sec: bool, sw: i32, sh: i32) -> (i32, i32) {
    let m = (it.scale.clamp(50, 250) as f32) / 100.0;
    let (bw, bh) = match idx {
        0 => (if clock_sec { 460.0 } else { 420.0 }, 132.0), // Reloj + fecha
        1 => (184.0, 184.0),                                  // Reloj Analógico
        2 => (400.0, 122.0),                                  // Música / Apps
        3 => (230.0, 128.0),                                  // Anillos Apple (CPU/RAM/Disco)
        4 => (430.0, 68.0),                                   // CPU/RAM/Batería
        5 => (360.0, 64.0),                                   // Disco C:
        6 => (380.0, 68.0),                                   // Red ↓/↑ + IP
        7 => (310.0, 174.0),                                  // Calendario
        8 => (380.0, 72.0),                                   // Visualizador Cava
        9 => (360.0, 62.0),                                   // Nota / Conky
        10 => (380.0, 88.0),                                  // Neofetch
        11 => (380.0, 70.0),                                  // Reloj Mundial
        12 => (340.0, 68.0),                                  // Enfoque 25m Interactivo
        13 => (420.0, 56.0),                                  // Spotlight Búsqueda Rápida
        _ => (300.0, 60.0),
    };
    let w_px = (bw * m).min(sw as f32 - 32.0).max(120.0) as i32;
    let h_px = (bh * m).min(sh as f32 - 72.0).max(40.0) as i32;
    (w_px, h_px)
}

unsafe fn redraw(full: bool) {
    let c = *(&raw const CFG);
    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    let pad = 34;
    let gap = 12;

    let mut sizes = [(0i32, 0i32); WIDGET_COUNT];
    let mut group_tot_h = [0i32; 7];
    let mut group_cnt = [0i32; 7];
    for i in 0..WIDGET_COUNT {
        if c.items[i].on {
            let sz = widget_size(i, &c.items[i], c.clock_sec, sw, sh);
            sizes[i] = sz;
            let p = (c.items[i].pos as usize).min(6);
            if group_cnt[p] > 0 {
                group_tot_h[p] += gap;
            }
            group_tot_h[p] += sz.1;
            group_cnt[p] += 1;
        }
    }

    let mut group_cur_y = [0i32; 7];
    for p in 0..7 {
        group_cur_y[p] = match p {
            1 | 2 | 5 => pad,
            3 | 4 | 6 => (sh - pad - 48 - group_tot_h[p]).max(pad),
            _ => ((sh - group_tot_h[p]) / 2).max(pad),
        };
    }

    if !c.any() {
        for i in 0..WIDGET_COUNT {
            if !HWNDS[i].is_null() {
                ShowWindow(HWNDS[i], SW_HIDE);
            }
        }
        return;
    }

    let Some(d2d) = init_d2d() else { return };
    let st = GetLocalTime();

    for i in 0..WIDGET_COUNT {
        let hwnd = if c.items[i].on { create_widget_hwnd(i) } else { HWNDS[i] };
        if hwnd.is_null() {
            continue;
        }
        let it = c.items[i];
        if !it.on {
            if full {
                ShowWindow(hwnd, SW_HIDE);
            }
            continue;
        }

        let (w_px, h_px) = sizes[i];
        let p = (it.pos as usize).min(6);
        let y = (group_cur_y[p] + it.oy as i32).clamp(4, sh - h_px - 4);
        group_cur_y[p] += h_px + gap;

        let base_x = match p {
            1 | 3 => pad,
            2 | 4 => sw - w_px - pad,
            _ => (sw - w_px) / 2,
        };
        let x = (base_x + it.ox as i32).clamp(4, sw - w_px - 4);

        let is_1s = (i == 0 && c.clock_sec) || i == 2 || i == 3 || i == 5 || i == 8;
        if !full && !is_1s {
            continue;
        }

        draw_one(hwnd, i, &it, &c, &st, d2d, x, y, w_px, h_px);
    }
}

unsafe fn draw_one(
    hwnd: HWND,
    idx: usize,
    it: &WidgetItem,
    c: &WidgetCfg,
    st: &windows::Win32::Foundation::SYSTEMTIME,
    d2d: &D2D,
    x: i32,
    y: i32,
    w_px: i32,
    h_px: i32,
) {
    let m = (it.scale.clamp(50, 250) as f32) / 100.0;
    let align = match it.pos {
        1 | 3 => 1,
        2 | 4 => 2,
        _ => 0,
    };

    let screen_dc = GetDC(null_mut());
    let mem_dc = CreateCompatibleDC(screen_dc);
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w_px,
            biHeight: -h_px,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..zeroed()
        },
        ..zeroed()
    };
    let mut bits: *mut core::ffi::c_void = null_mut();
    let bmp = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bmp.is_null() {
        DeleteDC(mem_dc);
        ReleaseDC(null_mut(), screen_dc);
        return;
    }
    let old = SelectObject(mem_dc, bmp);

    let cr = ((it.color >> 16) & 0xFF) as f32 / 255.0;
    let cg = ((it.color >> 8) & 0xFF) as f32 / 255.0;
    let cb = (it.color & 0xFF) as f32 / 255.0;
    let ca = (it.alpha.clamp(25, 100) as f32) / 100.0;

    let bind_rc = RECT { left: 0, top: 0, right: w_px, bottom: h_px };
    if d2d.dc_rt.BindDC(WinHDC(mem_dc as _), &bind_rc).is_ok() {
        d2d.rt.BeginDraw();
        d2d.rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));

        let wf = w_px as f32;
        let hf = h_px as f32;

        // Para Música (idx==2), si está en "Sin fondo" dibujamos un cristal ultra sutil (a=0.18) para que el área clicable sea clara y elegante
        let draw_card = it.style != 0 || idx == 2;
        if draw_card {
            let bg_col = match it.style {
                0 => D2D1_COLOR_F { r: 0.06, g: 0.07, b: 0.11, a: 0.32 * ca },
                2 => D2D1_COLOR_F { r: 0.96, g: 0.97, b: 1.0, a: 0.68 * ca },
                3 => D2D1_COLOR_F { r: 0.05, g: 0.06, b: 0.09, a: 0.74 * ca },
                _ => D2D1_COLOR_F { r: 0.06, g: 0.07, b: 0.10, a: 0.62 * ca },
            };
            let border_col = match it.style {
                0 => D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.14 * ca },
                2 => D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.82 * ca },
                3 => D2D1_COLOR_F { r: cr, g: cg, b: cb, a: 0.88 * ca },
                _ => D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.20 * ca },
            };
            if let (Ok(bg_br), Ok(bd_br)) = (
                d2d.rt.CreateSolidColorBrush(&bg_col, None),
                d2d.rt.CreateSolidColorBrush(&border_col, None),
            ) {
                let rad = ((it.radius as f32) * m).min(hf * 0.46);
                let rr = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: 3.0, top: 3.0, right: wf - 3.0, bottom: hf - 3.0 },
                    radiusX: rad,
                    radiusY: rad,
                };
                d2d.rt.FillRoundedRectangle(&rr, &bg_br);
                d2d.rt.DrawRoundedRectangle(&rr, &bd_br, if it.style == 3 { 2.2 } else { 1.4 }, None);
                if it.style != 0 {
                    let rim_col = D2D1_COLOR_F {
                        r: 1.0,
                        g: 1.0,
                        b: 1.0,
                        a: (if it.style == 2 { 0.45 } else { 0.14 }) * ca,
                    };
                    if let Ok(rim_br) = d2d.rt.CreateSolidColorBrush(&rim_col, None) {
                        let rim_pad = (rad * 0.55).max(10.0);
                        d2d.rt.DrawLine(
                            D2D_POINT_2F { x: 3.0 + rim_pad, y: 4.5 },
                            D2D_POINT_2F { x: wf - 3.0 - rim_pad, y: 4.5 },
                            &rim_br,
                            1.0,
                            None,
                        );
                    }
                }
            }
        }

        let fg = D2D1_COLOR_F { r: cr, g: cg, b: cb, a: ca };
        let sub_fg = D2D1_COLOR_F { r: cr, g: cg, b: cb, a: ca * 0.78 };
        let shadow_col = D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: (if it.style == 0 { 0.65 } else { 0.28 }) * ca };
        let ar = ((it.accent >> 16) & 0xFF) as f32 / 255.0;
        let ag = ((it.accent >> 8) & 0xFF) as f32 / 255.0;
        let ab = (it.accent & 0xFF) as f32 / 255.0;
        let acc_col = D2D1_COLOR_F { r: ar, g: ag, b: ab, a: 0.94 * ca };

        if let (Ok(fg_br), Ok(sub_br), Ok(sh_br), Ok(acc_br)) = (
            d2d.rt.CreateSolidColorBrush(&fg, None),
            d2d.rt.CreateSolidColorBrush(&sub_fg, None),
            d2d.rt.CreateSolidColorBrush(&shadow_col, None),
            d2d.rt.CreateSolidColorBrush(&acc_col, None),
        ) {
            let pad_x = 20.0 * m;
            let draw_line = |text: &str, size: f32, sub: bool, br: &_, top: f32, h: f32| {
                if let Some(fmt) = text_fmt(&d2d.dw, size * m, it.font, sub, align) {
                    let r_tx = D2D_RECT_F { left: pad_x, top, right: wf - pad_x, bottom: top + h };
                    let r_sh = D2D_RECT_F { left: r_tx.left + 1.5, top: r_tx.top + 1.5, right: r_tx.right + 1.5, bottom: r_tx.bottom + 1.5 };
                    let hs = HSTRING::from(text);
                    d2d.rt.DrawText(&hs, &fmt, &r_sh, &sh_br, Default::default(), Default::default());
                    d2d.rt.DrawText(&hs, &fmt, &r_tx, br, Default::default(), Default::default());
                }
            };

            match idx {
                0 => {
                    // Reloj + Fecha
                    let time_str = if c.clock_24h {
                        if c.clock_sec {
                            format!("{:02}:{:02}:{:02}", st.wHour, st.wMinute, st.wSecond)
                        } else {
                            format!("{:02}:{:02}", st.wHour, st.wMinute)
                        }
                    } else {
                        let h12 = match st.wHour % 12 { 0 => 12, h => h };
                        let ampm = if st.wHour < 12 { "AM" } else { "PM" };
                        if c.clock_sec {
                            format!("{:02}:{:02}:{:02} {}", h12, st.wMinute, st.wSecond, ampm)
                        } else {
                            format!("{:02}:{:02} {}", h12, st.wMinute, ampm)
                        }
                    };
                    let days = ["domingo", "lunes", "martes", "miércoles", "jueves", "viernes", "sábado"];
                    let months = [
                        "", "enero", "febrero", "marzo", "abril", "mayo", "junio",
                        "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre",
                    ];
                    let day = days.get(st.wDayOfWeek as usize).copied().unwrap_or("");
                    let mon = months.get(st.wMonth as usize).copied().unwrap_or("");
                    let date_str = format!("{day}, {} de {mon}", st.wDay);

                    let y0 = 12.0 * m;
                    let t_h = 78.0 * m;
                    if let Some(fmt_t) = text_fmt(&d2d.dw, (if c.clock_sec { 52.0 } else { 66.0 }) * m, it.font, false, align) {
                        let r_tx = D2D_RECT_F { left: pad_x, top: y0, right: wf - pad_x, bottom: y0 + t_h };
                        let hs = HSTRING::from(&time_str);
                        for (dx, dy) in [(2.5, 2.5), (1.0, 2.0)] {
                            let r_sh = D2D_RECT_F { left: r_tx.left + dx, top: r_tx.top + dy, right: r_tx.right + dx, bottom: r_tx.bottom + dy };
                            d2d.rt.DrawText(&hs, &fmt_t, &r_sh, &sh_br, Default::default(), Default::default());
                        }
                        d2d.rt.DrawText(&hs, &fmt_t, &r_tx, &fg_br, Default::default(), Default::default());
                    }
                    draw_line(&date_str, 17.5, true, &sub_br, y0 + t_h - 2.0 * m, 28.0 * m);
                }
                1 => {
                    // Reloj Analógico Minimalista
                    let cx = wf * 0.5;
                    let cy = hf * 0.5;
                    let rad = (wf.min(hf) * 0.40).max(24.0);
                    let dial_bg = D2D1_COLOR_F { r: cr, g: cg, b: cb, a: 0.06 * ca };
                    if let Ok(db) = d2d.rt.CreateSolidColorBrush(&dial_bg, None) {
                        d2d.rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: rad, radiusY: rad }, &db);
                    }
                    d2d.rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: rad, radiusY: rad }, &sub_br, 1.5 * m, None);
                    for k in 0..12 {
                        let ang = (k as f32) * (std::f32::consts::TAU / 12.0) - std::f32::consts::FRAC_PI_2;
                        let r_in = if k % 3 == 0 { rad * 0.76 } else { rad * 0.84 };
                        let r_out = rad * 0.93;
                        d2d.rt.DrawLine(
                            D2D_POINT_2F { x: cx + ang.cos() * r_in, y: cy + ang.sin() * r_in },
                            D2D_POINT_2F { x: cx + ang.cos() * r_out, y: cy + ang.sin() * r_out },
                            if k % 3 == 0 { &fg_br } else { &sub_br },
                            if k % 3 == 0 { 2.2 * m } else { 1.2 * m },
                            None,
                        );
                    }
                    let sec_f = st.wSecond as f32;
                    let min_f = st.wMinute as f32 + sec_f / 60.0;
                    let hr_f = (st.wHour % 12) as f32 + min_f / 60.0;
                    let a_hr = hr_f * (std::f32::consts::TAU / 12.0) - std::f32::consts::FRAC_PI_2;
                    let a_min = min_f * (std::f32::consts::TAU / 60.0) - std::f32::consts::FRAC_PI_2;
                    let a_sec = sec_f * (std::f32::consts::TAU / 60.0) - std::f32::consts::FRAC_PI_2;
                    d2d.rt.DrawLine(D2D_POINT_2F { x: cx, y: cy }, D2D_POINT_2F { x: cx + a_hr.cos() * rad * 0.50, y: cy + a_hr.sin() * rad * 0.50 }, &fg_br, 3.4 * m, None);
                    d2d.rt.DrawLine(D2D_POINT_2F { x: cx, y: cy }, D2D_POINT_2F { x: cx + a_min.cos() * rad * 0.72, y: cy + a_min.sin() * rad * 0.72 }, &fg_br, 2.2 * m, None);
                    d2d.rt.DrawLine(D2D_POINT_2F { x: cx - a_sec.cos() * rad * 0.14, y: cy - a_sec.sin() * rad * 0.14 }, D2D_POINT_2F { x: cx + a_sec.cos() * rad * 0.80, y: cy + a_sec.sin() * rad * 0.80 }, &acc_br, 1.4 * m, None);
                    d2d.rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: 3.4 * m, radiusY: 3.4 * m }, &acc_br);
                }
                2 => {
                    // Tarjeta de Música estilo Linux con carátula, controles interactivos y barra buscable
                    let ms = media_state().lock().map(|g| g.clone()).unwrap_or_default();
                    let cur_pos = if ms.playing {
                        let extra = ms.sampled_at.map(|t| t.elapsed().as_secs_f64()).unwrap_or(0.0);
                        let p = ms.pos_secs + extra;
                        if ms.dur_secs > 0.0 { p.min(ms.dur_secs) } else { p }
                    } else {
                        ms.pos_secs
                    };
                    let frac = if ms.dur_secs > 0.0 {
                        (cur_pos / ms.dur_secs).clamp(0.0, 1.0) as f32
                    } else {
                        0.0
                    };

                    let p_in = 14.0 * m;
                    let art_sz = (hf - p_in * 2.0).max(40.0);
                    let art_rc = D2D_RECT_F {
                        left: p_in,
                        top: p_in,
                        right: p_in + art_sz,
                        bottom: p_in + art_sz,
                    };

                    // Fondo de carátula o imagen decodificada
                    let art_bg = D2D1_COLOR_F { r: cr, g: cg, b: cb, a: 0.14 * ca };
                    let art_bd = D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 0.22 * ca };
                    if ms.art_w > 0 && ms.art_h > 0 && !ms.art_bgra.is_empty() {
                        let bp = D2D1_BITMAP_PROPERTIES {
                            pixelFormat: D2D1_PIXEL_FORMAT {
                                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                            },
                            dpiX: 96.0,
                            dpiY: 96.0,
                        };
                        if let Ok(d2d_bmp) = d2d.rt.CreateBitmap(
                            D2D_SIZE_U { width: ms.art_w, height: ms.art_h },
                            Some(ms.art_bgra.as_ptr() as *const _),
                            ms.art_w * 4,
                            &bp,
                        ) {
                            d2d.rt.DrawBitmap(&d2d_bmp, Some(&art_rc), ca, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
                            if let Ok(b_br) = d2d.rt.CreateSolidColorBrush(&art_bd, None) {
                                d2d.rt.DrawRectangle(&art_rc, &b_br, 1.2, None);
                            }
                        }
                    } else {
                        if let (Ok(abg), Ok(abd)) = (
                            d2d.rt.CreateSolidColorBrush(&art_bg, None),
                            d2d.rt.CreateSolidColorBrush(&art_bd, None),
                        ) {
                            let rr = D2D1_ROUNDED_RECT { rect: art_rc, radiusX: 12.0 * m, radiusY: 12.0 * m };
                            d2d.rt.FillRoundedRectangle(&rr, &abg);
                            d2d.rt.DrawRoundedRectangle(&rr, &abd, 1.2, None);
                        }
                        if let Some(fmt_note) = text_fmt(&d2d.dw, 30.0 * m, it.font, false, 0) {
                            d2d.rt.DrawText(&HSTRING::from("♪"), &fmt_note, &art_rc, &sub_br, Default::default(), Default::default());
                        }
                    }

                    // Columna derecha: Título, Artista, Barra de progreso + Tiempos, Controles
                    let rx = art_rc.right + 14.0 * m;
                    let rw = (wf - rx - p_in).max(80.0);

                    let title_s = if ms.title.is_empty() {
                        "Sin reproducción activa".to_string()
                    } else {
                        trunc_str(&ms.title, 28)
                    };
                    let artist_s = if ms.artist.is_empty() {
                        if ms.title.is_empty() { "Spotify · YouTube · Edge · VLC".to_string() } else { "Reproduciendo".to_string() }
                    } else {
                        trunc_str(&ms.artist, 34)
                    };

                    if let Some(fmt_t) = text_fmt(&d2d.dw, 14.5 * m, it.font, false, 1) {
                        let r_t = D2D_RECT_F { left: rx, top: p_in - 1.0 * m, right: rx + rw, bottom: p_in + 20.0 * m };
                        d2d.rt.DrawText(&HSTRING::from(&title_s), &fmt_t, &r_t, &fg_br, Default::default(), Default::default());
                    }
                    if let Some(fmt_a) = text_fmt(&d2d.dw, 11.5 * m, it.font, true, 1) {
                        let r_a = D2D_RECT_F { left: rx, top: p_in + 18.0 * m, right: rx + rw, bottom: p_in + 34.0 * m };
                        d2d.rt.DrawText(&HSTRING::from(&artist_s), &fmt_a, &r_a, &sub_br, Default::default(), Default::default());
                    }

                    // Barra de progreso interactiva
                    let bar_y = p_in + 44.0 * m;
                    let bar_h = 5.5 * m;
                    let track_col = D2D1_COLOR_F { r: cr, g: cg, b: cb, a: 0.22 * ca };
                    if let Ok(tr_br) = d2d.rt.CreateSolidColorBrush(&track_col, None) {
                        let bg_rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: rx, top: bar_y, right: rx + rw, bottom: bar_y + bar_h },
                            radiusX: bar_h * 0.5,
                            radiusY: bar_h * 0.5,
                        };
                        d2d.rt.FillRoundedRectangle(&bg_rr, &tr_br);
                    }
                    let fill_w = (rw * frac).max(if ms.dur_secs > 0.0 { bar_h } else { 0.0 });
                    if fill_w > 0.0 {
                        let fg_rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: rx, top: bar_y, right: rx + fill_w, bottom: bar_y + bar_h },
                            radiusX: bar_h * 0.5,
                            radiusY: bar_h * 0.5,
                        };
                        d2d.rt.FillRoundedRectangle(&fg_rr, &acc_br);
                    }
                    // Bolita del progreso
                    let knob_x = rx + rw * frac;
                    let knob_y = bar_y + bar_h * 0.5;
                    let knob = D2D1_ELLIPSE {
                        point: D2D_POINT_2F { x: knob_x, y: knob_y },
                        radiusX: 5.5 * m,
                        radiusY: 5.5 * m,
                    };
                    d2d.rt.FillEllipse(&knob, &fg_br);

                    // Tiempos (actual / total)
                    let t_y = bar_y + bar_h + 2.0 * m;
                    let t_h = 15.0 * m;
                    let cur_s = fmt_mmss(cur_pos);
                    let dur_s = if ms.dur_secs > 0.0 { fmt_mmss(ms.dur_secs) } else { "--:--".to_string() };
                    if let Some(fmt_l) = text_fmt(&d2d.dw, 10.0 * m, it.font, true, 1) {
                        let rl = D2D_RECT_F { left: rx, top: t_y, right: rx + rw * 0.5, bottom: t_y + t_h };
                        d2d.rt.DrawText(&HSTRING::from(&cur_s), &fmt_l, &rl, &sub_br, Default::default(), Default::default());
                    }
                    if let Some(fmt_r) = text_fmt(&d2d.dw, 10.0 * m, it.font, true, 2) {
                        let rr = D2D_RECT_F { left: rx + rw * 0.5, top: t_y, right: rx + rw, bottom: t_y + t_h };
                        d2d.rt.DrawText(&HSTRING::from(&dur_s), &fmt_r, &rr, &sub_br, Default::default(), Default::default());
                    }

                    // Botones interactivos: ⏮  ▶/⏸  ⏭
                    let btn_y = hf - p_in - 28.0 * m;
                    let btn_h = 28.0 * m;
                    let btn_w = 34.0 * m;
                    let gap_b = 12.0 * m;
                    let cx = rx + rw * 0.5;
                    let play_rc = D2D_RECT_F { left: cx - btn_w * 0.55, top: btn_y, right: cx + btn_w * 0.55, bottom: btn_y + btn_h };
                    let prev_rc = D2D_RECT_F { left: play_rc.left - gap_b - btn_w, top: btn_y + 1.0 * m, right: play_rc.left - gap_b, bottom: btn_y + btn_h - 1.0 * m };
                    let next_rc = D2D_RECT_F { left: play_rc.right + gap_b, top: btn_y + 1.0 * m, right: play_rc.right + gap_b + btn_w, bottom: btn_y + btn_h - 1.0 * m };

                    let pill_bg = D2D1_COLOR_F { r: cr, g: cg, b: cb, a: 0.16 * ca };
                    if let Ok(p_br) = d2d.rt.CreateSolidColorBrush(&pill_bg, None) {
                        for r in [prev_rc, next_rc] {
                            let rr = D2D1_ROUNDED_RECT { rect: r, radiusX: btn_h * 0.5, radiusY: btn_h * 0.5 };
                            d2d.rt.FillRoundedRectangle(&rr, &p_br);
                        }
                    }
                    let play_rr = D2D1_ROUNDED_RECT { rect: play_rc, radiusX: btn_h * 0.5, radiusY: btn_h * 0.5 };
                    d2d.rt.FillRoundedRectangle(&play_rr, &acc_br);

                    if let Some(fmt_ic) = text_fmt(&d2d.dw, 13.0 * m, 0, false, 0) {
                        d2d.rt.DrawText(&HSTRING::from("⏮"), &fmt_ic, &prev_rc, &fg_br, Default::default(), Default::default());
                        d2d.rt.DrawText(&HSTRING::from("⏭"), &fmt_ic, &next_rc, &fg_br, Default::default(), Default::default());
                        let play_icon = if ms.playing { "⏸" } else { "▶" };
                        let white = D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: ca };
                        if let Ok(w_br) = d2d.rt.CreateSolidColorBrush(&white, None) {
                            d2d.rt.DrawText(&HSTRING::from(play_icon), &fmt_ic, &play_rc, &w_br, Default::default(), Default::default());
                        }
                    }

                    // Guardar cajas clicables exactas
                    MEDIA_HIT = MediaHit {
                        prev: [prev_rc.left, prev_rc.top, prev_rc.right, prev_rc.bottom],
                        play: [play_rc.left, play_rc.top, play_rc.right, play_rc.bottom],
                        next: [next_rc.left, next_rc.top, next_rc.right, next_rc.bottom],
                        bar: [rx, bar_y, rx + rw, bar_y + bar_h],
                    };
                }
                3 => {
                    // Anillos de Actividad (CPU / RAM / Disco reales)
                    let cpu_pct = sample_cpu();
                    let cpu_f = (cpu_pct as f32 / 100.0).clamp(0.05, 1.0);
                    let mut mem: MEMORYSTATUSEX = zeroed();
                    mem.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
                    let _ = GlobalMemoryStatusEx(&mut mem);
                    let ram_f = (mem.dwMemoryLoad as f32 / 100.0).clamp(0.05, 1.0);
                    let mut avail: u64 = 0;
                    let mut tot: u64 = 0;
                    let disk_root = w("C:\\");
                    let _ = GetDiskFreeSpaceExW(disk_root.as_ptr(), &mut avail, &mut tot, null_mut());
                    let disk_f = if tot > 0 { ((tot - avail) as f32 / tot as f32).clamp(0.05, 1.0) } else { 0.45 };

                    let cx = 56.0 * m;
                    let cy = hf * 0.5;
                    let rings = [
                        (40.0 * m, ram_f, D2D1_COLOR_F { r: 0.98, g: 0.22, b: 0.36, a: 0.95 * ca }),
                        (28.0 * m, disk_f, D2D1_COLOR_F { r: 0.32, g: 0.88, b: 0.42, a: 0.95 * ca }),
                        (16.0 * m, cpu_f, acc_col),
                    ];
                    for (rrad, frac, col) in rings {
                        let trk = D2D1_COLOR_F { r: col.r, g: col.g, b: col.b, a: 0.20 * ca };
                        if let Ok(tb) = d2d.rt.CreateSolidColorBrush(&trk, None) {
                            d2d.rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy }, radiusX: rrad, radiusY: rrad }, &tb, 7.5 * m, None);
                        }
                        if let Ok(rb) = d2d.rt.CreateSolidColorBrush(&col, None) {
                            let steps = 36;
                            let span = std::f32::consts::TAU * frac;
                            let start = -std::f32::consts::FRAC_PI_2;
                            let mut prev = D2D_POINT_2F { x: cx + start.cos() * rrad, y: cy + start.sin() * rrad };
                            d2d.rt.FillEllipse(&D2D1_ELLIPSE { point: prev, radiusX: 3.75 * m, radiusY: 3.75 * m }, &rb);
                            for s in 1..=steps {
                                let a = start + span * (s as f32 / steps as f32);
                                let cur = D2D_POINT_2F { x: cx + a.cos() * rrad, y: cy + a.sin() * rrad };
                                d2d.rt.DrawLine(prev, cur, &rb, 7.5 * m, None);
                                prev = cur;
                            }
                            d2d.rt.FillEllipse(&D2D1_ELLIPSE { point: prev, radiusX: 3.75 * m, radiusY: 3.75 * m }, &rb);
                        }
                    }
                    if let Some(fmt) = text_fmt(&d2d.dw, 12.0 * m, it.font, true, 1) {
                        let lbls = [
                            format!("RAM  {}%", mem.dwMemoryLoad),
                            format!("DISCO {}%", (disk_f * 100.0).round() as u32),
                            format!("CPU  {}%", cpu_pct),
                        ];
                        for (k, txt) in lbls.iter().enumerate() {
                            let ty = 24.0 * m + (k as f32) * 26.0 * m;
                            let hs = HSTRING::from(txt);
                            d2d.rt.DrawText(&hs, &fmt, &D2D_RECT_F { left: 112.0 * m, top: ty, right: wf - 12.0 * m, bottom: ty + 20.0 * m }, &fg_br, Default::default(), Default::default());
                        }
                    }
                }
                4 => {
                    // CPU / RAM / Batería
                    let cpu = sample_cpu();
                    let mut mem: MEMORYSTATUSEX = zeroed();
                    mem.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
                    let _ = GlobalMemoryStatusEx(&mut mem);
                    let ram_pct = mem.dwMemoryLoad;
                    let ram_used = (mem.ullTotalPhys - mem.ullAvailPhys) as f64 / (1024.0 * 1024.0 * 1024.0);
                    let ram_tot = mem.ullTotalPhys as f64 / (1024.0 * 1024.0 * 1024.0);
                    let mut bat: SYSTEM_POWER_STATUS = zeroed();
                    let bat_str = if GetSystemPowerStatus(&mut bat) != 0 && bat.BatteryLifePercent <= 100 {
                        let bolt = if bat.ACLineStatus == 1 { "⚡" } else { "" };
                        format!("  ·  BAT {}%{bolt}", bat.BatteryLifePercent)
                    } else {
                        String::new()
                    };
                    let y0 = 12.0 * m;
                    draw_line(&format!("CPU {cpu}%  ·  RAM {ram_pct}% ({ram_used:.1}/{ram_tot:.0} GB){bat_str}"), 14.0, true, &fg_br, y0, 24.0 * m);
                    let by = y0 + 28.0 * m;
                    let bw = (wf - pad_x * 2.0) * 0.48;
                    let bh = 5.5 * m;
                    for (bx, pct) in [(pad_x, cpu as f32), (wf - pad_x - bw, ram_pct as f32)] {
                        let bg = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: bx, top: by, right: bx + bw, bottom: by + bh }, radiusX: bh * 0.5, radiusY: bh * 0.5 };
                        let bar = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: bx, top: by, right: bx + bw * (pct / 100.0).max(0.02), bottom: by + bh }, radiusX: bh * 0.5, radiusY: bh * 0.5 };
                        d2d.rt.FillRoundedRectangle(&bg, &sh_br);
                        d2d.rt.FillRoundedRectangle(&bar, &acc_br);
                    }
                }
                5 => {
                    // Disco C:
                    let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
                    let root = w("C:\\");
                    if GetDiskFreeSpaceExW(root.as_ptr(), &mut avail, &mut total, &mut free) != 0 && total > 0 {
                        let used = total.saturating_sub(free);
                        let pct = (used as f64 * 100.0 / total as f64) as u32;
                        let used_gb = used as f64 / (1024.0 * 1024.0 * 1024.0);
                        let tot_gb = total as f64 / (1024.0 * 1024.0 * 1024.0);
                        let y0 = 12.0 * m;
                        draw_line(&format!("DISCO C: {used_gb:.0} / {tot_gb:.0} GB ({pct}%)"), 13.5, true, &fg_br, y0, 22.0 * m);
                        let by = y0 + 26.0 * m;
                        let bw = wf - pad_x * 2.0;
                        let bh = 5.5 * m;
                        let bg = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: pad_x, top: by, right: pad_x + bw, bottom: by + bh }, radiusX: bh * 0.5, radiusY: bh * 0.5 };
                        let bar = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: pad_x, top: by, right: pad_x + bw * (pct as f32 / 100.0).max(0.02), bottom: by + bh }, radiusX: bh * 0.5, radiusY: bh * 0.5 };
                        d2d.rt.FillRoundedRectangle(&bg, &sh_br);
                        d2d.rt.FillRoundedRectangle(&bar, &acc_br);
                    }
                }
                6 => {
                    // Red en vivo (↓ / ↑ + IP local)
                    let (rx, tx) = sample_net();
                    let ip_opt = std::net::UdpSocket::bind("0.0.0.0:0")
                        .and_then(|s| { s.connect("8.8.8.8:53")?; s.local_addr() })
                        .ok()
                        .map(|a| a.ip().to_string());
                    let dot_c = if ip_opt.is_some() {
                        D2D1_COLOR_F { r: 0.22, g: 0.88, b: 0.48, a: 0.96 * ca }
                    } else {
                        D2D1_COLOR_F { r: 0.96, g: 0.30, b: 0.30, a: 0.96 * ca }
                    };
                    if let Ok(db) = d2d.rt.CreateSolidColorBrush(&dot_c, None) {
                        d2d.rt.FillEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: 22.0 * m, y: 22.0 * m }, radiusX: 5.0 * m, radiusY: 5.0 * m }, &db);
                    }
                    let ip_txt = ip_opt.unwrap_or_else(|| "Sin conexión".to_string());
                    draw_line(&format!("RED  ↓ {}   ·   ↑ {}", fmt_speed(rx), fmt_speed(tx)), 13.5, true, &fg_br, 10.0 * m, 22.0 * m);
                    draw_line(&format!("IP local: {ip_txt}"), 11.5, false, &sub_br, 36.0 * m, 20.0 * m);
                }
                7 => {
                    // Calendario
                    let cols = ["L", "M", "X", "J", "V", "S", "D"];
                    let cell_w = (wf - pad_x * 2.0) / 7.0;
                    let cell_h = 21.0 * m;
                    let mut y_off = 12.0 * m;
                    if let Some(fmt_c) = text_fmt(&d2d.dw, 12.5 * m, it.font, true, 0) {
                        for (i, d) in cols.iter().enumerate() {
                            let rx = pad_x + i as f32 * cell_w;
                            let r = D2D_RECT_F { left: rx, top: y_off, right: rx + cell_w, bottom: y_off + cell_h };
                            d2d.rt.DrawText(&HSTRING::from(*d), &fmt_c, &r, &sub_br, Default::default(), Default::default());
                        }
                        y_off += cell_h + 2.0 * m;
                        let today_mon0 = (st.wDayOfWeek + 6) % 7;
                        let first_wd = (today_mon0 + 7 - ((st.wDay - 1) % 7)) % 7;
                        let total_d = days_in_month(st.wYear, st.wMonth);
                        for day in 1..=total_d {
                            let d_idx = (first_wd + day - 1) as usize;
                            let col = (d_idx % 7) as f32;
                            let row = (d_idx / 7) as f32;
                            let rx = pad_x + col * cell_w;
                            let ry = y_off + row * cell_h;
                            let r = D2D_RECT_F { left: rx, top: ry, right: rx + cell_w, bottom: ry + cell_h };
                            if day == st.wDay {
                                let pill = D2D1_ROUNDED_RECT {
                                    rect: D2D_RECT_F { left: rx + cell_w * 0.16, top: ry + 1.0, right: rx + cell_w * 0.84, bottom: ry + cell_h - 1.0 },
                                    radiusX: cell_h * 0.45,
                                    radiusY: cell_h * 0.45,
                                };
                                d2d.rt.FillRoundedRectangle(&pill, &acc_br);
                            }
                            let s_day = format!("{day}");
                            let r_sh = D2D_RECT_F { left: r.left + 1.0, top: r.top + 1.0, right: r.right + 1.0, bottom: r.bottom + 1.0 };
                            let hs = HSTRING::from(&s_day);
                            d2d.rt.DrawText(&hs, &fmt_c, &r_sh, &sh_br, Default::default(), Default::default());
                            d2d.rt.DrawText(&hs, &fmt_c, &r, &fg_br, Default::default(), Default::default());
                        }
                    }
                }
                8 => {
                    // Visualizador de Audio estilo Cava (reactivo al pico WASAPI real)
                    let peak = sample_audio_peak();
                    CAVA_TICK = CAVA_TICK.wrapping_add(1);
                    let t = CAVA_TICK as f32 * 0.38;
                    let n_bars = 24usize;
                    let gap_b = 5.0 * m;
                    let area_w = (wf - pad_x * 2.0).max(60.0);
                    let bw = ((area_w - gap_b * (n_bars as f32 - 1.0)) / n_bars as f32).max(3.0);
                    let max_h = (hf - 22.0 * m).max(16.0);
                    let base_y = hf - 11.0 * m;
                    for b in 0..n_bars {
                        let bf = b as f32;
                        let wave = if peak > 0.004 {
                            let env = 0.55 + 0.45 * (t + bf * 0.55).sin().abs() * (0.65 + 0.35 * (t * 0.7 - bf * 0.3).cos());
                            (peak * 1.35 * env).clamp(0.10, 1.0)
                        } else {
                            0.08
                        };
                        CAVA_BARS[b] = CAVA_BARS[b] * 0.45 + wave * 0.55;
                        let bh = (max_h * CAVA_BARS[b]).max(4.0 * m);
                        let bx = pad_x + bf * (bw + gap_b);
                        let rr = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F { left: bx, top: base_y - bh, right: bx + bw, bottom: base_y },
                            radiusX: bw * 0.45,
                            radiusY: bw * 0.45,
                        };
                        d2d.rt.FillRoundedRectangle(&rr, if b % 2 == 0 { &acc_br } else { &fg_br });
                    }
                }
                9 => {
                    // Nota / Texto personalizado estilo Conky
                    let note = WIDGET_NOTE.lock().map(|g| g.clone()).unwrap_or_default();
                    let show = if note.trim().is_empty() {
                        "✦ Zenth · Escritorio Linux".to_string()
                    } else {
                        note
                    };
                    draw_line(&show, 15.0, false, &fg_br, 8.0 * m, hf - 16.0 * m);
                }
                10..=13 => {
                    let draw_bar = |bx: f32, by: f32, bw: f32, bh: f32, frac: f32| {
                        let f = frac.clamp(0.0, 1.0);
                        let bg = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: bx, top: by, right: bx + bw, bottom: by + bh }, radiusX: bh * 0.5, radiusY: bh * 0.5 };
                        let trk_c = D2D1_COLOR_F {
                            r: ((it.color >> 16) & 0xFF) as f32 / 255.0,
                            g: ((it.color >> 8) & 0xFF) as f32 / 255.0,
                            b: (it.color & 0xFF) as f32 / 255.0,
                            a: 0.22 * ca,
                        };
                        if let Ok(tb) = d2d.rt.CreateSolidColorBrush(&trk_c, None) {
                            d2d.rt.FillRoundedRectangle(&bg, &tb);
                        }
                        if f > 0.01 {
                            let fg = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: bx, top: by, right: bx + bw * f, bottom: by + bh }, radiusX: bh * 0.5, radiusY: bh * 0.5 };
                            d2d.rt.FillRoundedRectangle(&fg, &acc_br);
                        }
                    };
                    match idx {
                        10 => {
                            let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
                            let mut mem: MEMORYSTATUSEX = zeroed();
                            mem.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
                            let _ = GlobalMemoryStatusEx(&mut mem);
                            let tot = (mem.ullTotalPhys as f64 / (1024.0 * 1024.0 * 1024.0)).round() as u64;
                            let mins = GetTickCount64() / 60_000;
                            draw_line("✦ ZENTH · WINDOWS x64", 13.0, true, &acc_br, 10.0 * m, 22.0 * m);
                            draw_line(&format!("CPU: {cores} núcleos  ·  RAM: {tot} GB"), 12.0, false, &fg_br, 34.0 * m, 20.0 * m);
                            draw_line(&format!("Uptime: {}h {}m  ·  Uso RAM: {}%", mins / 60, mins % 60, mem.dwMemoryLoad), 11.5, false, &sub_br, 56.0 * m, 20.0 * m);
                        }
                        11 => {
                            let utc = GetSystemTime();
                            let h = utc.wHour as i32;
                            let min = utc.wMinute;
                            let ny = (h - 5).rem_euclid(24);
                            let mad = (h + 1).rem_euclid(24);
                            let tok = (h + 9).rem_euclid(24);
                            draw_line(&format!("NY {:02}:{:02}   ·   MAD {:02}:{:02}", ny, min, mad, min), 13.0, true, &fg_br, 10.0 * m, 22.0 * m);
                            draw_line(&format!("UTC {:02}:{:02}   ·   TOK {:02}:{:02}", h, min, tok, min), 12.0, false, &sub_br, 36.0 * m, 20.0 * m);
                        }
                        12 => {
                            let now_tk = GetTickCount64();
                            if FOCUS_RUNNING {
                                let el_s = ((now_tk.saturating_sub(FOCUS_LAST_TICK)) / 1000) as u32;
                                if el_s > 0 {
                                    FOCUS_REM_SECS = FOCUS_REM_SECS.saturating_sub(el_s);
                                    FOCUS_LAST_TICK += (el_s as u64) * 1000;
                                    if FOCUS_REM_SECS == 0 {
                                        FOCUS_RUNNING = false;
                                    }
                                }
                            }
                            let rem = FOCUS_REM_SECS;
                            let icon = if FOCUS_RUNNING { "⏸" } else { "▶" };
                            let st_lbl = if FOCUS_RUNNING { "EN CURSO" } else if rem == 1500 { "LISTO" } else { "PAUSADO" };
                            draw_line(&format!("{icon} ENFOQUE  {:02}:{:02}  ·  {st_lbl}", rem / 60, rem % 60), 12.5, true, &fg_br, 9.0 * m, 22.0 * m);
                            draw_bar(14.0 * m, 35.0 * m, wf - 28.0 * m, 6.5 * m, (1500 - rem) as f32 / 1500.0);
                            draw_line("Clic izq: Iniciar/Pausar  ·  Clic der: Reiniciar", 10.0, false, &sub_br, 45.0 * m, 16.0 * m);
                        }
                        13 => {
                            let cx = 24.0 * m;
                            let cy = hf * 0.5;
                            let r = 6.5 * m;
                            d2d.rt.DrawEllipse(&D2D1_ELLIPSE { point: D2D_POINT_2F { x: cx, y: cy - 1.5 * m }, radiusX: r, radiusY: r }, &acc_br, 1.8 * m, None);
                            d2d.rt.DrawLine(D2D_POINT_2F { x: cx + r * 0.72, y: cy - 1.5 * m + r * 0.72 }, D2D_POINT_2F { x: cx + r * 1.45, y: cy - 1.5 * m + r * 1.45 }, &acc_br, 1.8 * m, None);
                            if let Some(fmt) = text_fmt(&d2d.dw, 14.0 * m, it.font, false, 1) {
                                let hs = HSTRING::from("Buscar apps, archivos o en la web...");
                                d2d.rt.DrawText(&hs, &fmt, &D2D_RECT_F { left: 42.0 * m, top: 14.0 * m, right: wf - 84.0 * m, bottom: hf - 12.0 * m }, &sub_br, Default::default(), Default::default());
                            }
                            if let Some(fmt_k) = text_fmt(&d2d.dw, 11.0 * m, it.font, true, 2) {
                                let hk = HSTRING::from("Clic · Win+S");
                                d2d.rt.DrawText(&hk, &fmt_k, &D2D_RECT_F { left: wf - 84.0 * m, top: 16.0 * m, right: wf - 16.0 * m, bottom: hf - 12.0 * m }, &acc_br, Default::default(), Default::default());
                            }
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        let _ = d2d.rt.EndDraw(None, None);
    }

    let pt_dst = POINT { x, y };
    let sz = SIZE { cx: w_px, cy: h_px };
    let pt_src = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION {
        BlendOp: 0,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: 1,
    };
    UpdateLayeredWindow(hwnd, screen_dc, &pt_dst, &sz, mem_dc, &pt_src, 0, &blend, ULW_ALPHA);
    SetWindowPos(hwnd, HWND_BOTTOM, x, y, w_px, h_px, SWP_NOACTIVATE | SWP_SHOWWINDOW);

    SelectObject(mem_dc, old);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
    ReleaseDC(null_mut(), screen_dc);
}
