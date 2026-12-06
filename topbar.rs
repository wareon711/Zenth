use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::Mutex;
use windows::core::{HSTRING, Interface};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1CreateFactory, ID2D1DCRenderTarget, ID2D1Factory, ID2D1RenderTarget,
    D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_DEFAULT, D2D1_ROUNDED_RECT,
};
use windows::Win32::Graphics::DirectWrite::{
    DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
    DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::HDC as WinHDC;
use windows::Win32::System::SystemInformation::{
    GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows_sys::Win32::Foundation::{FILETIME, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
};
use windows_sys::Win32::NetworkManagement::IpHelper::{GetIfTable, MIB_IFTABLE};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::Threading::GetSystemTimes;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetForegroundWindow, GetSystemMetrics, GetWindowTextW,
    KillTimer, RegisterClassW, SetTimer, SetWindowPos, ShowWindow, UpdateLayeredWindow,
    HWND_BOTTOM, HWND_TOPMOST, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE,
    ULW_ALPHA, WNDCLASSW, WM_TIMER, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT, WS_POPUP,
};

#[derive(Clone, Copy, PartialEq)]
pub struct TopBarCfg {
    pub on: bool,
    pub style: u8,       // 0=Flotante (Waybar), 1=Islas (3 cápsulas), 2=Completa (macOS)
    pub pos: u8,         // 0=Arriba, 1=Abajo
    pub on_top: bool,    // true = siempre encima, false = solo en escritorio
    pub height: u8,      // 24..=52
    pub margin: u8,      // 0..=32
    pub radius: u8,      // 0..=24
    pub border_w: u8,    // 0..=3
    pub glow: bool,      // brillo neón exterior
    pub font: u8,        // 0=Moderno, 1=Tech/Mono, 2=Elegante
    pub alpha: u8,       // 20..=100
    pub bg_color: u32,   // 0xRRGGBB
    pub fg_color: u32,   // 0xRRGGBB
    pub accent: u32,     // 0xRRGGBB
    pub show_ws: bool,   // Workspaces Hyprland
    pub show_win: bool,  // ventana activa
    pub show_media: bool,// canción actual
    pub show_net: bool,  // red ↓/↑
    pub show_sys: bool,  // CPU / RAM
    pub show_bat: bool,  // batería
    pub clock_24h: bool,
}

impl Default for TopBarCfg {
    fn default() -> Self {
        Self {
            on: false,
            style: 0,
            pos: 0,
            on_top: true,
            height: 34,
            margin: 10,
            radius: 14,
            border_w: 1,
            glow: false,
            font: 0,
            alpha: 86,
            bg_color: 0x1E1E2E,
            fg_color: 0xCDD6F4,
            accent: 0x89B4FA,
            show_ws: true,
            show_win: true,
            show_media: true,
            show_net: false,
            show_sys: true,
            show_bat: true,
            clock_24h: false,
        }
    }
}

struct D2D {
    dc_rt: ID2D1DCRenderTarget,
    rt: ID2D1RenderTarget,
    dw: IDWriteFactory,
}

static mut HWND_TB: HWND = null_mut();
static mut CFG: TopBarCfg = TopBarCfg {
    on: false,
    style: 0,
    pos: 0,
    on_top: true,
    height: 34,
    margin: 10,
    radius: 14,
    border_w: 1,
    glow: false,
    font: 0,
    alpha: 86,
    bg_color: 0x1E1E2E,
    fg_color: 0xCDD6F4,
    accent: 0x89B4FA,
    show_ws: true,
    show_win: true,
    show_media: true,
    show_net: false,
    show_sys: true,
    show_bat: true,
    clock_24h: false,
};
static TOP_LABEL: Mutex<String> = Mutex::new(String::new());
static mut D2D_CTX: Option<D2D> = None;
static mut PREV_IDLE: u64 = 0;
static mut PREV_TOT: u64 = 0;
static mut CPU_PCT: u32 = 0;
static mut PREV_RX: u64 = 0;
static mut PREV_TX: u64 = 0;
static mut NET_RX_BPS: u64 = 0;
static mut NET_TX_BPS: u64 = 0;
static PAUSED: AtomicBool = AtomicBool::new(false);

pub fn set_label(s: &str) {
    if let Ok(mut g) = TOP_LABEL.lock() {
        *g = s.trim().chars().take(28).collect();
    }
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn col_f(rgb: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((rgb >> 16) & 0xFF) as f32 / 255.0,
        g: ((rgb >> 8) & 0xFF) as f32 / 255.0,
        b: (rgb & 0xFF) as f32 / 255.0,
        a,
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

fn fmt_spd(bps: u64) -> String {
    if bps >= 1024 * 1024 {
        format!("{:.1}M", bps as f64 / (1024.0 * 1024.0))
    } else if bps >= 1024 {
        format!("{}K", bps / 1024)
    } else {
        format!("{bps}B")
    }
}

unsafe fn active_win_title() -> String {
    let fg = GetForegroundWindow();
    if fg.is_null() {
        return "Escritorio".to_string();
    }
    let mut buf = [0u16; 128];
    let n = GetWindowTextW(fg, buf.as_mut_ptr(), buf.len() as i32) as usize;
    if n == 0 {
        return "Escritorio".to_string();
    }
    let s = String::from_utf16_lossy(&buf[..n]);
    let trimmed = s.trim();
    if trimmed.is_empty() {
        "Escritorio".to_string()
    } else if trimmed.chars().count() > 26 {
        format!("{}…", trimmed.chars().take(25).collect::<String>())
    } else {
        trimmed.to_string()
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

unsafe fn fmt(dw: &IDWriteFactory, size: f32, font: u8, bold: bool, align: u8) -> Option<IDWriteTextFormat> {
    let (fam, fstyle) = match font {
        1 => ("Consolas", DWRITE_FONT_STYLE_NORMAL),
        2 => ("Georgia", DWRITE_FONT_STYLE_ITALIC),
        _ => ("Segoe UI Variable Display", DWRITE_FONT_STYLE_NORMAL),
    };
    let f = dw
        .CreateTextFormat(
            &HSTRING::from(fam),
            None,
            if bold { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_SEMI_BOLD },
            fstyle,
            DWRITE_FONT_STRETCH_NORMAL,
            size.max(9.0),
            &HSTRING::from("es-ES"),
        )
        .ok()?;
    let ta = match align {
        1 => DWRITE_TEXT_ALIGNMENT_LEADING,
        2 => DWRITE_TEXT_ALIGNMENT_TRAILING,
        _ => DWRITE_TEXT_ALIGNMENT_CENTER,
    };
    let _ = f.SetTextAlignment(ta);
    let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
    Some(f)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_TIMER && wp == 9 {
        let c = *(&raw const CFG);
        if !c.on {
            KillTimer(hwnd, 9);
            return 0;
        }
        if !c.on_top && PAUSED.load(SeqCst) {
            return 0;
        }
        redraw();
        return 0;
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

pub unsafe fn init() {
    let hinst = GetModuleHandleW(null());
    let cls = w("ZenthTopBar");
    let mut wc: WNDCLASSW = zeroed();
    wc.lpfnWndProc = Some(wndproc);
    wc.hInstance = hinst;
    wc.lpszClassName = cls.as_ptr();
    RegisterClassW(&wc);

    HWND_TB = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
        cls.as_ptr(),
        null(),
        WS_POPUP,
        0,
        0,
        1200,
        36,
        null_mut(),
        null_mut(),
        hinst,
        null(),
    );
    redraw();
}

pub unsafe fn set_cfg(c: TopBarCfg) {
    CFG = c;
    if !HWND_TB.is_null() {
        if c.on {
            SetTimer(HWND_TB, 9, 1000, None);
        } else {
            KillTimer(HWND_TB, 9);
        }
    }
    redraw();
}

pub unsafe fn set_paused(p: bool) {
    PAUSED.store(p, SeqCst);
    let c = *(&raw const CFG);
    if c.on && !p {
        redraw();
    }
}

pub unsafe fn keep_z() {
    let c = *(&raw const CFG);
    if !HWND_TB.is_null() && c.on {
        let z = if c.on_top { HWND_TOPMOST } else { HWND_BOTTOM };
        SetWindowPos(HWND_TB, z, 0, 0, 0, 0, 0x0001 | 0x0002 | SWP_NOACTIVATE);
    }
}

unsafe fn draw_capsule(
    d2d: &D2D,
    rc: D2D_RECT_F,
    rad: f32,
    bw: f32,
    glow: bool,
    bg_br: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
    bd_br: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
    glow_br: &windows::Win32::Graphics::Direct2D::ID2D1SolidColorBrush,
) {
    if glow {
        let gr = D2D1_ROUNDED_RECT {
            rect: D2D_RECT_F { left: rc.left - 1.5, top: rc.top - 1.5, right: rc.right + 1.5, bottom: rc.bottom + 1.5 },
            radiusX: rad + 1.5,
            radiusY: rad + 1.5,
        };
        d2d.rt.DrawRoundedRectangle(&gr, glow_br, 3.0, None);
    }
    let rr = D2D1_ROUNDED_RECT { rect: rc, radiusX: rad, radiusY: rad };
    d2d.rt.FillRoundedRectangle(&rr, bg_br);
    if bw > 0.0 {
        d2d.rt.DrawRoundedRectangle(&rr, bd_br, bw, None);
    }
}

unsafe fn redraw() {
    let hwnd = HWND_TB;
    if hwnd.is_null() {
        return;
    }
    let c = *(&raw const CFG);
    if !c.on {
        ShowWindow(hwnd, SW_HIDE);
        return;
    }

    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    let margin = if c.style == 2 { 0 } else { c.margin.min(32) as i32 };
    let w_px = (sw - margin * 2).max(320);
    let h_px = (c.height.clamp(24, 52)) as i32;
    let x = margin;
    let y = if c.pos == 1 {
        (sh - h_px - if c.style == 2 { 0 } else { margin.min(20) + 48 }).max(0)
    } else if c.style == 2 {
        0
    } else {
        margin.min(20)
    };

    let Some(d2d) = init_d2d() else { return };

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

    let ca = (c.alpha.clamp(20, 100) as f32) / 100.0;
    let wf = w_px as f32;
    let hf = h_px as f32;
    let rad = if c.style == 2 { 0.0 } else { (c.radius as f32).min(hf * 0.48) };
    let bw = c.border_w.min(3) as f32;

    let bind_rc = RECT { left: 0, top: 0, right: w_px, bottom: h_px };
    if d2d.dc_rt.BindDC(WinHDC(mem_dc as _), &bind_rc).is_ok() {
        d2d.rt.BeginDraw();
        d2d.rt.Clear(Some(&D2D1_COLOR_F { r: 0.0, g: 0.0, b: 0.0, a: 0.0 }));

        let bg_c = col_f(c.bg_color, ca);
        let bd_c = col_f(c.accent, if c.glow { 0.72 } else { 0.35 } * ca);
        let gl_c = col_f(c.accent, 0.24 * ca);
        let fg_c = col_f(c.fg_color, 0.96);
        let sub_c = col_f(c.fg_color, 0.80);
        let acc_c = col_f(c.accent, 0.96);
        let pill_c = col_f(c.accent, 0.16 * ca);

        if let (Ok(bg_br), Ok(bd_br), Ok(gl_br), Ok(fg_br), Ok(sub_br), Ok(acc_br), Ok(pill_br)) = (
            d2d.rt.CreateSolidColorBrush(&bg_c, None),
            d2d.rt.CreateSolidColorBrush(&bd_c, None),
            d2d.rt.CreateSolidColorBrush(&gl_c, None),
            d2d.rt.CreateSolidColorBrush(&fg_c, None),
            d2d.rt.CreateSolidColorBrush(&sub_c, None),
            d2d.rt.CreateSolidColorBrush(&acc_c, None),
            d2d.rt.CreateSolidColorBrush(&pill_c, None),
        ) {
            let pad_b = if c.glow { 3.0 } else { 1.5 };
            if c.style != 1 {
                draw_capsule(
                    d2d,
                    D2D_RECT_F { left: pad_b, top: pad_b, right: wf - pad_b, bottom: hf - pad_b },
                    rad,
                    bw,
                    c.glow,
                    &bg_br,
                    &bd_br,
                    &gl_br,
                );
            }

            let st = GetLocalTime();
            let days = ["dom", "lun", "mar", "mié", "jue", "vie", "sáb"];
            let months = ["", "ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];
            let d_s = days.get(st.wDayOfWeek as usize).copied().unwrap_or("");
            let m_s = months.get(st.wMonth as usize).copied().unwrap_or("");
            let time_s = if c.clock_24h {
                format!("{d_s} {} {m_s}  ·  {:02}:{:02}", st.wDay, st.wHour, st.wMinute)
            } else {
                let h12 = match st.wHour % 12 { 0 => 12, h => h };
                let ap = if st.wHour < 12 { "AM" } else { "PM" };
                format!("{d_s} {} {m_s}  ·  {:02}:{:02} {ap}", st.wDay, h12, st.wMinute)
            };

            let lbl = TOP_LABEL.lock().map(|g| g.clone()).unwrap_or_default();
            let brand = if lbl.is_empty() { "✦ Zenth".to_string() } else { format!("✦ {lbl}") };
            let mut left_txt = brand;
            if c.show_ws {
                left_txt.push_str("   ● ○ ○");
            }
            if c.show_win {
                left_txt.push_str(&format!("   │   {}", active_win_title()));
            }
            if c.show_media {
                let m = crate::widgets::media_summary();
                if !m.is_empty() {
                    left_txt.push_str(&format!("   │   {m}"));
                }
            }

            let mut right_parts: Vec<String> = Vec::new();
            if c.show_net {
                let (rx, tx) = sample_net();
                right_parts.push(format!("↓{} ↑{}", fmt_spd(rx), fmt_spd(tx)));
            }
            if c.show_sys {
                let cpu = sample_cpu();
                let mut mem: MEMORYSTATUSEX = zeroed();
                mem.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
                let _ = GlobalMemoryStatusEx(&mut mem);
                right_parts.push(format!("CPU {cpu}%"));
                right_parts.push(format!("RAM {}%", mem.dwMemoryLoad));
            }
            if c.show_bat {
                let mut bat: SYSTEM_POWER_STATUS = zeroed();
                if GetSystemPowerStatus(&mut bat) != 0 && bat.BatteryLifePercent <= 100 {
                    let chg = if bat.ACLineStatus == 1 { "⚡" } else { "🔋" };
                    right_parts.push(format!("{chg} {}%", bat.BatteryLifePercent));
                }
            }
            let right_txt = right_parts.join("   ·   ");

            let fsz = (hf * 0.37).clamp(10.5, 15.5);
            if c.style == 1 {
                let lw = (left_txt.chars().count() as f32 * fsz * 0.54 + 34.0).clamp(130.0, wf * 0.44);
                let cw = (time_s.chars().count() as f32 * fsz * 0.56 + 34.0).clamp(160.0, 290.0);
                let rw = if right_txt.is_empty() { 0.0 } else { (right_txt.chars().count() as f32 * fsz * 0.54 + 34.0).clamp(110.0, wf * 0.40) };

                let r_left = D2D_RECT_F { left: pad_b, top: pad_b, right: pad_b + lw, bottom: hf - pad_b };
                let r_mid = D2D_RECT_F { left: (wf - cw) * 0.5, top: pad_b, right: (wf + cw) * 0.5, bottom: hf - pad_b };
                let r_right = D2D_RECT_F { left: wf - rw - pad_b, top: pad_b, right: wf - pad_b, bottom: hf - pad_b };

                draw_capsule(d2d, r_left, rad, bw, c.glow, &bg_br, &bd_br, &gl_br);
                draw_capsule(d2d, r_mid, rad, bw, c.glow, &bg_br, &bd_br, &gl_br);
                if rw > 0.0 {
                    draw_capsule(d2d, r_right, rad, bw, c.glow, &bg_br, &bd_br, &gl_br);
                }
                if let Some(f_c) = fmt(&d2d.dw, fsz, c.font, true, 0) {
                    d2d.rt.DrawText(&HSTRING::from(&left_txt), &f_c, &r_left, &fg_br, Default::default(), Default::default());
                    d2d.rt.DrawText(&HSTRING::from(&time_s), &f_c, &r_mid, &acc_br, Default::default(), Default::default());
                    if rw > 0.0 {
                        d2d.rt.DrawText(&HSTRING::from(&right_txt), &f_c, &r_right, &sub_br, Default::default(), Default::default());
                    }
                }
            } else {
                let pad_x = 16.0;
                let cw = (time_s.chars().count() as f32 * fsz * 0.56 + 24.0).min(280.0);
                let pill_rc = D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: (wf - cw) * 0.5, top: 4.0, right: (wf + cw) * 0.5, bottom: hf - 4.0 },
                    radiusX: (hf - 8.0) * 0.48,
                    radiusY: (hf - 8.0) * 0.48,
                };
                d2d.rt.FillRoundedRectangle(&pill_rc, &pill_br);

                if let (Some(f_l), Some(f_c), Some(f_r)) = (
                    fmt(&d2d.dw, fsz, c.font, false, 1),
                    fmt(&d2d.dw, fsz, c.font, true, 0),
                    fmt(&d2d.dw, fsz, c.font, false, 2),
                ) {
                    let rl = D2D_RECT_F { left: pad_x, top: 0.0, right: (wf - cw) * 0.5 - 8.0, bottom: hf };
                    let rc = D2D_RECT_F { left: (wf - cw) * 0.5, top: 0.0, right: (wf + cw) * 0.5, bottom: hf };
                    let rr = D2D_RECT_F { left: (wf + cw) * 0.5 + 8.0, top: 0.0, right: wf - pad_x, bottom: hf };
                    d2d.rt.DrawText(&HSTRING::from(&left_txt), &f_l, &rl, &fg_br, Default::default(), Default::default());
                    d2d.rt.DrawText(&HSTRING::from(&time_s), &f_c, &rc, &acc_br, Default::default(), Default::default());
                    if !right_txt.is_empty() {
                        d2d.rt.DrawText(&HSTRING::from(&right_txt), &f_r, &rr, &sub_br, Default::default(), Default::default());
                    }
                }
            }
        }
        let _ = d2d.rt.EndDraw(None, None);
    }

    let z = if c.on_top { HWND_TOPMOST } else { HWND_BOTTOM };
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
    SetWindowPos(hwnd, z, x, y, w_px, h_px, SWP_NOACTIVATE | SWP_SHOWWINDOW);

    SelectObject(mem_dc, old);
    DeleteObject(bmp);
    DeleteDC(mem_dc);
    ReleaseDC(null_mut(), screen_dc);
}
