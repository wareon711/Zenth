#![windows_subsystem = "windows"]

mod organizer;
mod player;
mod taskbar;
mod topbar;
mod ui;
mod updater;
mod widgets;
mod windows_appearance;

use std::fs;
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::time::Instant;
use std::ptr::{null, null_mut};
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::DwmGetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Power::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessInformation};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TRAY: u32 = WM_APP + 1;
const PANEL: u32 = WM_APP + 2;
const OPEN_MSG: u32 = WM_APP + 3;
const WATCH_MSG: u32 = WM_APP + 4;
const RECOVER_MSG: u32 = WM_APP + 5;
const URL: &str = "https://www.pexels.com/videos/";
static mut WM_TASKBAR_CREATED: u32 = 0;

struct St {
    wall: HWND,
    current: Option<PathBuf>,
    paused: bool,
    off: bool,
    batt: bool,       // pausar con batería
    screen_off: bool, // pantalla apagada
    fit: u8,          // 0 rellenar, 1 ajustar, 2 estirar
    speed: u32,       // porcentaje
    volume: u32,
    dim: i32,
    rotate: u32, // minutos, 0 = no
    autostart: bool,
    theme: u8, // 0=Auto (Windows), 1=Claro, 2=Oscuro
    tb_mode: u8,
    tb_color: u32,
    tb_alpha: u8,
    tb_blur: u8,
    tb_border: bool,
    tb_autohide: bool,
    tb_align: u8, // 0=Izquierda, 1=Centro
    tb_max_opaque: bool,
    tb_search: u8,    // 0=Oculto, 1=Icono, 2=Cuadro
    tb_taskview: bool,
    tb_winwg: bool,
    tb_clocksec: bool,
    awake: bool,
    org_clean_empty: bool,
    org_move_dirs: bool,
    org_ignore_links: bool,
    org_fallback_ext: bool,
    org_by_date: bool,
    org_skip_conflict: bool,
    org_custom_rules: String,
    org_ignore_names: String,
    org_auto: bool,
    org_ctx: bool,
    org_ticks: u32,
    auto_update: bool,
    update_url: String,
    top_bar: topbar::TopBarCfg,
    top_label: String,
    w_note: String,
    w_items: [widgets::WidgetItem; widgets::WIDGET_COUNT],
    w_24h: bool,
    w_sec: bool,
    reason: &'static str,
    last_rot: Option<Instant>,
}
static mut ST: St = St {
    wall: null_mut(),
    current: None,
    paused: false,
    off: false,
    batt: false,
    screen_off: false,
    fit: 0,
    speed: 100,
    volume: 0,
    dim: 0,
    rotate: 0,
    autostart: true,
    theme: 0,
    tb_mode: 0,
    tb_color: 0x141824,
    tb_alpha: 65,
    tb_blur: 10,
    tb_border: false,
    tb_autohide: false,
    tb_align: 1,
    tb_max_opaque: false,
    tb_search: 1,
    tb_taskview: true,
    tb_winwg: false,
    tb_clocksec: false,
    awake: false,
    org_clean_empty: true,
    org_move_dirs: true,
    org_ignore_links: true,
    org_fallback_ext: true,
    org_by_date: false,
    org_skip_conflict: false,
    org_custom_rules: String::new(),
    org_ignore_names: String::new(),
    org_auto: false,
    org_ctx: false,
    org_ticks: 0,
    auto_update: true,
    update_url: String::new(),
    top_bar: topbar::TopBarCfg {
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
    },
    top_label: String::new(),
    w_note: String::new(),
    w_items: widgets::default_items(),
    w_24h: true,
    w_sec: false,
    reason: "",
    last_rot: None,
};

fn st() -> &'static mut St {
    unsafe { &mut *(&raw mut ST) }
}
fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn dir() -> PathBuf {
    std::env::current_exe().unwrap().parent().unwrap().to_path_buf()
}
fn vids_dir() -> PathBuf {
    let d = dir().join("videos");
    let _ = fs::create_dir_all(&d);
    d
}
fn scan() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(vids_dir())
        .map(|r| r.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    v.retain(|p| {
        let e = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
        matches!(
            e.as_str(),
            "mp4" | "webm" | "mkv" | "mov" | "gif" | "apng" | "webp" | "png" | "jpg" | "jpeg" | "bmp"
        )
    });
    v.sort();
    v
}

// ---------- Ahorro de energía a nivel de Windows ----------

// Desactiva EcoQoS para que Windows no estrangule los hilos de video/DXGI
#[repr(C)]
struct Throttle {
    version: u32,
    mask: u32,
    state: u32,
}
unsafe fn no_throttle(h: HANDLE) {
    let t = Throttle { version: 1, mask: 1, state: 0 };
    SetProcessInformation(h, 4, &t as *const Throttle as *const _, size_of::<Throttle>() as u32);
}

// Obliga a Windows a usar la GPU integrada (Radeon) en vez de la RTX
unsafe fn gpu_pref(exe: &PathBuf) {
    let val = w("GpuPreference=1;");
    RegSetKeyValueW(
        HKEY_CURRENT_USER,
        w("Software\\Microsoft\\DirectX\\UserGpuPreferences").as_ptr(),
        w(&exe.to_string_lossy()).as_ptr(),
        REG_SZ,
        val.as_ptr() as *const _,
        (val.len() * 2) as u32,
    );
}
unsafe fn on_battery() -> bool {
    let mut s: SYSTEM_POWER_STATUS = zeroed();
    GetSystemPowerStatus(&mut s) != 0 && s.ACLineStatus == 0
}
unsafe fn sys_dark() -> bool {
    let mut val: u32 = 1;
    let mut sz: u32 = size_of::<u32>() as u32;
    let key = w("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let name = w("AppsUseLightTheme");
    let rc = RegGetValueW(
        HKEY_CURRENT_USER,
        key.as_ptr(),
        name.as_ptr(),
        RRF_RT_REG_DWORD,
        null_mut(),
        &mut val as *mut u32 as *mut _,
        &mut sz,
    );
    rc == 0 && val == 0
}
unsafe fn current_tb_cfg() -> taskbar::TbCfg {
    let s = st();
    if s.tb_max_opaque && s.paused && s.reason == "covered" && s.tb_mode != 0 {
        taskbar::TbCfg {
            mode: 3,
            color: s.tb_color,
            alpha: s.tb_alpha.max(82),
            blur: s.tb_blur,
            border: s.tb_border,
        }
    } else {
        taskbar::TbCfg {
            mode: s.tb_mode,
            color: s.tb_color,
            alpha: s.tb_alpha,
            blur: s.tb_blur,
            border: s.tb_border,
        }
    }
}
unsafe fn apply_tb_now() {
    taskbar::apply(current_tb_cfg());
}
unsafe fn recover_desktop(rebind_wall: bool) {
    let s = st();
    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    if !s.wall.is_null() {
        let cur_p = GetParent(s.wall);
        let need_parent = rebind_wall || cur_p.is_null() || IsWindow(cur_p) == 0;
        if need_parent {
            let parent = find_parent();
            if !parent.is_null() && parent != cur_p {
                SetParent(s.wall, parent);
            }
            SetWindowPos(s.wall, null_mut(), 0, 0, sw, sh, SWP_NOZORDER | SWP_NOACTIVATE);
            if !s.off {
                ShowWindow(s.wall, SW_SHOW);
                if let Some(p) = s.current.clone() {
                    if p.exists() {
                        spawn(&p);
                    }
                }
            }
        }
    }
    if s.tb_mode != 0 {
        taskbar::force_apply(current_tb_cfg());
    }
    if s.tb_autohide {
        taskbar::set_autohide(true);
    }
    widgets::set_cfg(widget_cfg());
    topbar::set_cfg(s.top_bar);
    if !s.off && !s.paused {
        player::set_paused(false);
        widgets::set_paused(false);
        topbar::set_paused(false);
    }
}

// ---------- Escritorio: engancharse detrás de los iconos ----------
unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let shell = FindWindowExW(hwnd, null_mut(), w("SHELLDLL_DefView").as_ptr(), null());
    if !shell.is_null() {
        *(lparam as *mut HWND) = FindWindowExW(null_mut(), hwnd, w("WorkerW").as_ptr(), null());
    }
    1
}
unsafe fn find_parent() -> HWND {
    let progman = FindWindowW(w("Progman").as_ptr(), null());
    let mut res: usize = 0;
    SendMessageTimeoutW(progman, 0x052C, 0xD, 1, SMTO_NORMAL, 1000, &mut res);
    let mut worker: HWND = null_mut();
    EnumWindows(Some(enum_cb), &mut worker as *mut HWND as LPARAM);
    if worker.is_null() {
        worker = FindWindowExW(progman, null_mut(), w("WorkerW").as_ptr(), null());
    }
    if worker.is_null() { progman } else { worker }
}

// ---------- Reproducción nativa con Media Foundation (detrás de los iconos) ----------
fn stop() {
    unsafe {
        player::stop();
    }
}
unsafe fn spawn(path: &PathBuf) {
    let sw = GetSystemMetrics(SM_CXSCREEN);
    let sh = GetSystemMetrics(SM_CYSCREEN);
    let s = st();
    player::play(s.wall as isize, path, sw, sh, s.fit, s.speed, s.volume);
}
unsafe fn set_wallpaper(p: PathBuf) {
    st().off = false;
    st().paused = false;
    ShowWindow(st().wall, SW_SHOW);
    st().current = Some(p.clone());
    st().last_rot = Some(Instant::now());
    save_cfg();
    publish_state();
    spawn(&p);
}

// ---------- ¿El escritorio se está viendo? Si no, consumo cero ----------
struct Ctx {
    wa: RECT,
    hit: bool,
}
fn eq_u16(a: &[u16], b: &str) -> bool {
    a.len() == b.len() && a.iter().copied().eq(b.bytes().map(|c| c as u16))
}
unsafe fn trim_mem() {
    windows_sys::Win32::System::Memory::SetProcessWorkingSetSizeEx(
        GetCurrentProcess(),
        usize::MAX,
        usize::MAX,
        0,
    );
}
unsafe extern "system" fn cover_cb(h: HWND, lp: LPARAM) -> BOOL {
    if IsWindowVisible(h) == 0 || IsIconic(h) != 0 {
        return 1;
    }
    let c = &mut *(lp as *mut Ctx);
    let mut r: RECT = zeroed();
    if GetWindowRect(h, &mut r) == 0
        || r.left > c.wa.left + 8
        || r.top > c.wa.top + 8
        || r.right < c.wa.right - 8
        || r.bottom < c.wa.bottom - 8
    {
        return 1;
    }
    let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
    if ex & (WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) != 0 {
        return 1;
    }
    let mut cloaked: u32 = 0;
    DwmGetWindowAttribute(h, 14, &mut cloaked as *mut u32 as *mut _, 4);
    if cloaked != 0 {
        return 1;
    }
    let mut cls = [0u16; 64];
    let n = GetClassNameW(h, cls.as_mut_ptr(), 64) as usize;
    let s = &cls[..n];
    if eq_u16(s, "Progman")
        || eq_u16(s, "WorkerW")
        || eq_u16(s, "Shell_TrayWnd")
        || eq_u16(s, "Shell_SecondaryTrayWnd")
    {
        return 1;
    }
    c.hit = true;
    0
}
unsafe fn covered() -> bool {
    let mut c = Ctx { wa: zeroed(), hit: false };
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut c.wa as *mut RECT as *mut _, 0);
    EnumWindows(Some(cover_cb), &mut c as *mut Ctx as LPARAM);
    c.hit
}
unsafe fn should_pause() -> bool {
    st().reason = "";
    if st().screen_off {
        st().reason = "screen";
        return true;
    }
    if st().batt && on_battery() {
        st().reason = "battery";
        return true;
    }
    // Pantalla bloqueada (escritorio seguro)
    let d = OpenInputDesktop(0, 0, 1);
    if d.is_null() {
        st().reason = "locked";
        return true;
    }
    CloseDesktop(d);
    if covered() {
        st().reason = "covered";
        return true;
    }
    false
}
unsafe fn check_rotate() {
    let s = st();
    if !s.wall.is_null() && !s.off {
        let p = GetParent(s.wall);
        if p.is_null() || IsWindow(p) == 0 {
            recover_desktop(true);
        }
    }
    if s.tb_mode != 0 {
        apply_tb_now();
    }
    widgets::keep_bottom();
    topbar::keep_z();
    if s.org_auto {
        s.org_ticks = s.org_ticks.wrapping_add(1);
        if s.org_ticks % 6 == 0 {
            let cfg = organizer::OrgCfg {
                clean_empty: s.org_clean_empty,
                move_dirs: s.org_move_dirs,
                ignore_links: s.org_ignore_links,
                fallback_ext: s.org_fallback_ext,
                by_date: s.org_by_date,
                skip_conflict: s.org_skip_conflict,
                custom_rules: s.org_custom_rules.clone(),
                ignore_names: s.org_ignore_names.clone(),
            };
            std::thread::spawn(move || {
                let _ = organizer::run(&organizer::default_folder("downloads"), &cfg, false);
            });
        }
    }
    if !s.paused && !s.off && s.rotate > 0 {
        if let Some(t) = s.last_rot {
            if t.elapsed().as_secs() >= s.rotate as u64 * 60 {
                next_wallpaper();
                publish_state();
            }
        }
    }
}
fn start_watcher(tray: isize) {
    std::thread::spawn(move || {
        let mut last: Option<bool> = None;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(250));
            unsafe {
                if st().off {
                    last = None;
                    continue;
                }
                let want = should_pause();
                if last != Some(want) {
                    last = Some(want);
                    PostMessageW(tray as HWND, WATCH_MSG, 0, 0);
                }
            }
        }
    });
}
unsafe fn watch() {
    if st().off {
        return;
    }
    let want = should_pause();
    let mut changed = false;
    if want && !st().paused {
        player::set_paused(true);
        widgets::set_paused(true);
        topbar::set_paused(true);
        st().paused = true;
        trim_mem();
        changed = true;
    } else if !want && st().paused {
        st().paused = false;
        ShowWindow(st().wall, SW_SHOW);
        player::set_paused(false);
        widgets::set_paused(false);
        topbar::set_paused(false);
        changed = true;
    }
    if changed {
        if st().tb_max_opaque && st().tb_mode != 0 {
            apply_tb_now();
        }
        publish_state();
    }
}

fn cur_name() -> String {
    st().current.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}
fn parse_wi(k: &str) -> Option<(usize, &str)> {
    let rest = k.strip_prefix("wi_")?;
    let (idx_s, field) = rest.split_once('_')?;
    let idx = idx_s.parse::<usize>().ok()?;
    if idx < widgets::WIDGET_COUNT { Some((idx, field)) } else { None }
}
fn apply_wi(it: &mut widgets::WidgetItem, field: &str, raw: &str) -> bool {
    let n = raw.parse::<i32>().unwrap_or(0);
    match field {
        "on" => it.on = n != 0,
        "color" => {
            if let Some(hex) = raw.strip_prefix('#') {
                if let Ok(c) = u32::from_str_radix(hex, 16) {
                    it.color = c & 0x00FF_FFFF;
                }
            } else if let Ok(c) = raw.parse::<u32>() {
                it.color = c & 0x00FF_FFFF;
            }
        }
        "accent" => {
            if let Some(hex) = raw.strip_prefix('#') {
                if let Ok(c) = u32::from_str_radix(hex, 16) {
                    it.accent = c & 0x00FF_FFFF;
                }
            } else if let Ok(c) = raw.parse::<u32>() {
                it.accent = c & 0x00FF_FFFF;
            }
        }
        "alpha" => it.alpha = n.clamp(25, 100) as u8,
        "style" => it.style = n.clamp(0, 3) as u8,
        "pos" => it.pos = n.clamp(0, 6) as u8,
        "scale" => it.scale = n.clamp(50, 250) as u16,
        "font" => it.font = n.clamp(0, 4) as u8,
        "radius" => it.radius = n.clamp(0, 32) as u8,
        "ox" => it.ox = n.clamp(-300, 300) as i16,
        "oy" => it.oy = n.clamp(-300, 300) as i16,
        _ => return false,
    }
    true
}
fn save_cfg() {
    let s = st();
    let mut t = format!(
        "current={}\nfit={}\nspeed={}\nvolume={}\ndim={}\nrotate={}\nbatt={}\nauto={}\ntheme={}\ntb_mode={}\ntb_color={}\ntb_alpha={}\ntb_blur={}\ntb_border={}\ntb_autohide={}\ntb_align={}\ntb_max_opaque={}\ntb_search={}\ntb_taskview={}\ntb_winwg={}\ntb_clocksec={}\nawake={}\norg_clean_empty={}\norg_move_dirs={}\norg_ignore_links={}\norg_fallback_ext={}\norg_by_date={}\norg_skip_conflict={}\norg_custom_rules={}\norg_ignore_names={}\norg_auto={}\norg_ctx={}\nauto_update={}\nupdate_url={}\nw_24h={}\nw_sec={}\n",
        cur_name(), s.fit, s.speed, s.volume, s.dim, s.rotate, s.batt as u8, s.autostart as u8, s.theme,
        s.tb_mode, s.tb_color, s.tb_alpha, s.tb_blur, s.tb_border as u8, s.tb_autohide as u8, s.tb_align, s.tb_max_opaque as u8,
        s.tb_search, s.tb_taskview as u8, s.tb_winwg as u8, s.tb_clocksec as u8, s.awake as u8,
        s.org_clean_empty as u8, s.org_move_dirs as u8, s.org_ignore_links as u8, s.org_fallback_ext as u8,
        s.org_by_date as u8, s.org_skip_conflict as u8, s.org_custom_rules.replace('\n', "; "), s.org_ignore_names.replace('\n', ", "),
        s.org_auto as u8, s.org_ctx as u8, s.auto_update as u8, s.update_url.trim(),
        s.w_24h as u8, s.w_sec as u8
    );
    for (i, w) in s.w_items.iter().enumerate() {
        t.push_str(&format!(
            "wi_{i}_on={}\nwi_{i}_color=#{:06x}\nwi_{i}_accent=#{:06x}\nwi_{i}_alpha={}\nwi_{i}_style={}\nwi_{i}_pos={}\nwi_{i}_scale={}\nwi_{i}_font={}\nwi_{i}_radius={}\nwi_{i}_ox={}\nwi_{i}_oy={}\n",
            w.on as u8, w.color, w.accent, w.alpha, w.style, w.pos, w.scale, w.font, w.radius, w.ox, w.oy
        ));
    }
    let tb = &s.top_bar;
    t.push_str(&format!(
        "top_on={}\ntop_style={}\ntop_pos={}\ntop_ontop={}\ntop_height={}\ntop_margin={}\ntop_radius={}\ntop_bw={}\ntop_glow={}\ntop_font={}\ntop_alpha={}\ntop_bg=#{:06x}\ntop_fg=#{:06x}\ntop_accent=#{:06x}\ntop_ws={}\ntop_win={}\ntop_media={}\ntop_net={}\ntop_sys={}\ntop_bat={}\ntop_24h={}\ntop_label={}\nw_note={}\n",
        tb.on as u8, tb.style, tb.pos, tb.on_top as u8, tb.height, tb.margin, tb.radius, tb.border_w, tb.glow as u8, tb.font, tb.alpha,
        tb.bg_color, tb.fg_color, tb.accent, tb.show_ws as u8, tb.show_win as u8, tb.show_media as u8, tb.show_net as u8, tb.show_sys as u8, tb.show_bat as u8, tb.clock_24h as u8,
        s.top_label.replace('\n', " "), s.w_note.replace('\n', " ")
    ));
    let _ = fs::write(dir().join("config.txt"), t);
}
fn load_cfg() {
    let Ok(t) = fs::read_to_string(dir().join("config.txt")) else { return };
    let s = st();
    for l in t.lines() {
        if let Some((k, v)) = l.split_once('=') {
            if let Some((idx, field)) = parse_wi(k) {
                apply_wi(&mut s.w_items[idx], field, v);
                continue;
            }
            let n = v.parse::<i32>().unwrap_or(0);
            match k {
                "current" if !v.is_empty() => s.current = Some(vids_dir().join(v)),
                "fit" => s.fit = n.clamp(0, 2) as u8,
                "speed" => s.speed = n.clamp(25, 200) as u32,
                "volume" => s.volume = n.clamp(0, 100) as u32,
                "dim" => s.dim = n.clamp(0, 60),
                "rotate" => s.rotate = n.max(0) as u32,
                "batt" => s.batt = n != 0,
                "auto" => s.autostart = n != 0,
                "theme" => s.theme = n.clamp(0, 2) as u8,
                "tb_mode" => s.tb_mode = n.clamp(0, 4) as u8,
                "tb_color" => s.tb_color = v.parse::<u32>().unwrap_or(0x141824),
                "tb_alpha" => s.tb_alpha = n.clamp(0, 100) as u8,
                "tb_blur" => s.tb_blur = n.clamp(1, 25) as u8,
                "tb_border" => s.tb_border = n != 0,
                "tb_autohide" => s.tb_autohide = n != 0,
                "tb_align" => s.tb_align = n.clamp(0, 1) as u8,
                "tb_max_opaque" => s.tb_max_opaque = n != 0,
                "tb_search" => s.tb_search = n.clamp(0, 2) as u8,
                "tb_taskview" => s.tb_taskview = n != 0,
                "tb_winwg" => s.tb_winwg = n != 0,
                "tb_clocksec" => s.tb_clocksec = n != 0,
                "awake" => s.awake = n != 0,
                "org_clean_empty" => s.org_clean_empty = n != 0,
                "org_move_dirs" => s.org_move_dirs = n != 0,
                "org_ignore_links" => s.org_ignore_links = n != 0,
                "org_fallback_ext" => s.org_fallback_ext = n != 0,
                "org_by_date" => s.org_by_date = n != 0,
                "org_skip_conflict" => s.org_skip_conflict = n != 0,
                "org_custom_rules" => s.org_custom_rules = v.to_string(),
                "org_ignore_names" => s.org_ignore_names = v.to_string(),
                "org_auto" => s.org_auto = n != 0,
                "org_ctx" => s.org_ctx = n != 0,
                "auto_update" => s.auto_update = n != 0,
                "update_url" => s.update_url = v.trim().to_string(),
                "w_24h" => s.w_24h = n != 0,
                "w_sec" => s.w_sec = n != 0,
                "top_on" => s.top_bar.on = n != 0,
                "top_style" => s.top_bar.style = n.clamp(0, 2) as u8,
                "top_pos" => s.top_bar.pos = n.clamp(0, 1) as u8,
                "top_ontop" => s.top_bar.on_top = n != 0,
                "top_height" => s.top_bar.height = n.clamp(24, 52) as u8,
                "top_margin" => s.top_bar.margin = n.clamp(0, 32) as u8,
                "top_radius" => s.top_bar.radius = n.clamp(0, 24) as u8,
                "top_bw" => s.top_bar.border_w = n.clamp(0, 3) as u8,
                "top_glow" => s.top_bar.glow = n != 0,
                "top_font" => s.top_bar.font = n.clamp(0, 2) as u8,
                "top_alpha" => s.top_bar.alpha = n.clamp(20, 100) as u8,
                "top_bg" => if let Ok(c) = u32::from_str_radix(v.trim_start_matches('#'), 16) { s.top_bar.bg_color = c & 0x00FF_FFFF },
                "top_fg" => if let Ok(c) = u32::from_str_radix(v.trim_start_matches('#'), 16) { s.top_bar.fg_color = c & 0x00FF_FFFF },
                "top_accent" => if let Ok(c) = u32::from_str_radix(v.trim_start_matches('#'), 16) { s.top_bar.accent = c & 0x00FF_FFFF },
                "top_ws" => s.top_bar.show_ws = n != 0,
                "top_win" => s.top_bar.show_win = n != 0,
                "top_media" => s.top_bar.show_media = n != 0,
                "top_net" => s.top_bar.show_net = n != 0,
                "top_sys" => s.top_bar.show_sys = n != 0,
                "top_bat" => s.top_bar.show_bat = n != 0,
                "top_24h" => s.top_bar.clock_24h = n != 0,
                "top_label" => s.top_label = v.to_string(),
                "w_note" => s.w_note = v.to_string(),
                _ => {}
            }
        }
    }
}
fn widget_cfg() -> widgets::WidgetCfg {
    let s = st();
    widgets::WidgetCfg {
        items: s.w_items,
        clock_24h: s.w_24h,
        clock_sec: s.w_sec,
    }
}
fn publish_state() {
    let s = st();
    let name = cur_name();
    let status = if s.off { "off" } else if s.paused { "paused" } else { "playing" };
    let dark = unsafe { sys_dark() };
    let mut wj = String::from("[");
    for (i, w) in s.w_items.iter().enumerate() {
        if i > 0 { wj.push(','); }
        wj.push_str(&format!(
            "{{\"on\":{},\"color\":\"#{:06x}\",\"accent\":\"#{:06x}\",\"alpha\":{},\"style\":{},\"pos\":{},\"scale\":{},\"font\":{},\"radius\":{},\"ox\":{},\"oy\":{}}}",
            w.on, w.color, w.accent, w.alpha, w.style, w.pos, w.scale, w.font, w.radius, w.ox, w.oy
        ));
    }
    wj.push(']');
    let upd_u = if s.update_url.trim().is_empty() {
        updater::DEFAULT_UPDATE_URL
    } else {
        s.update_url.trim()
    };
    let top = &s.top_bar;
    let j = format!(
        "{{\"version\":\"{}\",\"current\":\"{}\",\"status\":\"{}\",\"reason\":\"{}\",\"fit\":{},\"speed\":{},\"volume\":{},\"dim\":{},\"rotate\":{},\"batt\":{},\"auto\":{},\"theme\":{},\"sys_dark\":{},\"tb_mode\":{},\"tb_color\":\"#{:06x}\",\"tb_alpha\":{},\"tb_blur\":{},\"tb_border\":{},\"tb_autohide\":{},\"tb_align\":{},\"tb_max_opaque\":{},\"tb_search\":{},\"tb_taskview\":{},\"tb_winwg\":{},\"tb_clocksec\":{},\"awake\":{},\"org_clean_empty\":{},\"org_move_dirs\":{},\"org_ignore_links\":{},\"org_fallback_ext\":{},\"org_by_date\":{},\"org_skip_conflict\":{},\"org_custom_rules\":\"{}\",\"org_ignore_names\":\"{}\",\"org_auto\":{},\"org_ctx\":{},\"auto_update\":{},\"update_url\":\"{}\",\"w_24h\":{},\"w_sec\":{},\"w_note\":\"{}\",\"top_on\":{},\"top_style\":{},\"top_pos\":{},\"top_ontop\":{},\"top_height\":{},\"top_margin\":{},\"top_radius\":{},\"top_bw\":{},\"top_glow\":{},\"top_font\":{},\"top_alpha\":{},\"top_bg\":\"#{:06x}\",\"top_fg\":\"#{:06x}\",\"top_accent\":\"#{:06x}\",\"top_ws\":{},\"top_win\":{},\"top_media\":{},\"top_net\":{},\"top_sys\":{},\"top_bat\":{},\"top_24h\":{},\"top_label\":\"{}\",\"widgets\":{}}}",
        updater::VERSION, ui::esc(&name), status, s.reason, s.fit, s.speed, s.volume, s.dim, s.rotate, s.batt, s.autostart, s.theme, dark,
        s.tb_mode, s.tb_color, s.tb_alpha, s.tb_blur, s.tb_border, s.tb_autohide, s.tb_align, s.tb_max_opaque,
        s.tb_search, s.tb_taskview, s.tb_winwg, s.tb_clocksec, s.awake,
        s.org_clean_empty, s.org_move_dirs, s.org_ignore_links, s.org_fallback_ext,
        s.org_by_date, s.org_skip_conflict, ui::esc(&s.org_custom_rules), ui::esc(&s.org_ignore_names),
        s.org_auto, s.org_ctx, s.auto_update, ui::esc(upd_u),
        s.w_24h, s.w_sec, ui::esc(&s.w_note),
        top.on, top.style, top.pos, top.on_top, top.height, top.margin, top.radius, top.border_w, top.glow, top.font, top.alpha,
        top.bg_color, top.fg_color, top.accent, top.show_ws, top.show_win, top.show_media, top.show_net, top.show_sys, top.show_bat, top.clock_24h,
        ui::esc(&s.top_label), wj
    );
    *ui::STATE.lock().unwrap() = j;
}
unsafe fn set_autostart(on: bool) {
    let key = w("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
    let name = w("FondoTiny");
    if on {
        let v = w(&format!("\"{}\" --tray", std::env::current_exe().unwrap().display()));
        RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, v.as_ptr() as *const _, (v.len() * 2) as u32);
    } else {
        RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr());
    }
}
unsafe fn next_wallpaper() {
    let v = scan();
    if v.is_empty() {
        return;
    }
    let i = st()
        .current
        .as_ref()
        .and_then(|c| v.iter().position(|x| x == c))
        .map(|i| (i + 1) % v.len())
        .unwrap_or(0);
    set_wallpaper(v[i].clone());
}
unsafe fn apply_cfg(k: &str, raw: &str) {
    let s = st();
    let v = raw.parse::<i32>().unwrap_or(0);
    let mut tb = false;
    let mut wg = false;
    let mut top = false;
    match k {
        "fit" => s.fit = v.clamp(0, 2) as u8,
        "speed" => s.speed = v.clamp(25, 200) as u32,
        "volume" => s.volume = v.clamp(0, 100) as u32,
        "dim" => s.dim = v.clamp(0, 60),
        "rotate" => { s.rotate = v.max(0) as u32; s.last_rot = Some(Instant::now()) }
        "batt" => s.batt = v != 0,
        "auto" => { s.autostart = v != 0; set_autostart(s.autostart) }
        "theme" => s.theme = v.clamp(0, 2) as u8,
        "tb_mode" => { s.tb_mode = v.clamp(0, 4) as u8; tb = true }
        "tb_color" => {
            if let Ok(c) = u32::from_str_radix(raw.trim_start_matches('#'), 16) {
                s.tb_color = c & 0x00FF_FFFF;
                tb = true;
            }
        }
        "tb_alpha" => { s.tb_alpha = v.clamp(0, 100) as u8; tb = true }
        "tb_blur" => { s.tb_blur = v.clamp(1, 25) as u8; tb = true }
        "tb_border" => { s.tb_border = v != 0; tb = true }
        "tb_autohide" => { s.tb_autohide = v != 0; taskbar::set_autohide(s.tb_autohide) }
        "tb_align" => { s.tb_align = v.clamp(0, 1) as u8; taskbar::set_align(s.tb_align != 0) }
        "tb_max_opaque" => { s.tb_max_opaque = v != 0; tb = true }
        "tb_search" => { s.tb_search = v.clamp(0, 2) as u8; taskbar::set_search_mode(s.tb_search) }
        "tb_taskview" => { s.tb_taskview = v != 0; taskbar::set_taskview(s.tb_taskview) }
        "tb_winwg" => { s.tb_winwg = v != 0; taskbar::set_win_widgets(s.tb_winwg) }
        "tb_clocksec" => { s.tb_clocksec = v != 0; taskbar::set_clock_sec(s.tb_clocksec) }
        "awake" => { s.awake = v != 0; taskbar::set_awake(s.awake) }
        "org_clean_empty" => s.org_clean_empty = v != 0,
        "org_move_dirs" => s.org_move_dirs = v != 0,
        "org_ignore_links" => s.org_ignore_links = v != 0,
        "org_fallback_ext" => s.org_fallback_ext = v != 0,
        "org_by_date" => s.org_by_date = v != 0,
        "org_skip_conflict" => s.org_skip_conflict = v != 0,
        "org_custom_rules" => s.org_custom_rules = raw.to_string(),
        "org_ignore_names" => s.org_ignore_names = raw.to_string(),
        "org_auto" => s.org_auto = v != 0,
        "org_ctx" => { s.org_ctx = v != 0; organizer::set_context_menu(s.org_ctx) }
        "auto_update" => s.auto_update = v != 0,
        "update_url" => s.update_url = raw.trim().to_string(),
        "w_24h" => { s.w_24h = v != 0; wg = true }
        "w_sec" => { s.w_sec = v != 0; wg = true }
        "w_note" => { s.w_note = raw.to_string(); widgets::set_note(&s.w_note); wg = true }
        "top_on" => { s.top_bar.on = v != 0; top = true }
        "top_style" => { s.top_bar.style = v.clamp(0, 2) as u8; top = true }
        "top_pos" => { s.top_bar.pos = v.clamp(0, 1) as u8; top = true }
        "top_ontop" => { s.top_bar.on_top = v != 0; top = true }
        "top_height" => { s.top_bar.height = v.clamp(24, 52) as u8; top = true }
        "top_margin" => { s.top_bar.margin = v.clamp(0, 32) as u8; top = true }
        "top_radius" => { s.top_bar.radius = v.clamp(0, 24) as u8; top = true }
        "top_bw" => { s.top_bar.border_w = v.clamp(0, 3) as u8; top = true }
        "top_glow" => { s.top_bar.glow = v != 0; top = true }
        "top_font" => { s.top_bar.font = v.clamp(0, 2) as u8; top = true }
        "top_alpha" => { s.top_bar.alpha = v.clamp(20, 100) as u8; top = true }
        "top_bg" => if let Ok(c) = u32::from_str_radix(raw.trim_start_matches('#'), 16) { s.top_bar.bg_color = c & 0x00FF_FFFF; top = true }
        "top_fg" => if let Ok(c) = u32::from_str_radix(raw.trim_start_matches('#'), 16) { s.top_bar.fg_color = c & 0x00FF_FFFF; top = true }
        "top_accent" => if let Ok(c) = u32::from_str_radix(raw.trim_start_matches('#'), 16) { s.top_bar.accent = c & 0x00FF_FFFF; top = true }
        "top_ws" => { s.top_bar.show_ws = v != 0; top = true }
        "top_win" => { s.top_bar.show_win = v != 0; top = true }
        "top_media" => { s.top_bar.show_media = v != 0; top = true }
        "top_net" => { s.top_bar.show_net = v != 0; top = true }
        "top_sys" => { s.top_bar.show_sys = v != 0; top = true }
        "top_bat" => { s.top_bar.show_bat = v != 0; top = true }
        "top_24h" => { s.top_bar.clock_24h = v != 0; top = true }
        "top_label" => { s.top_label = raw.to_string(); topbar::set_label(&s.top_label); top = true }
        _ => {
            if let Some((idx, field)) = parse_wi(k) {
                wg = apply_wi(&mut s.w_items[idx], field, raw);
            }
        }
    }
    save_cfg();
    if matches!(k, "fit" | "speed" | "volume") {
        player::apply(s.fit, s.speed, s.volume);
    }
    if tb {
        apply_tb_now();
    }
    if wg {
        widgets::set_cfg(widget_cfg());
    }
    if top {
        topbar::set_cfg(s.top_bar);
    }
    publish_state();
}
unsafe fn drain() {
    let cmds: Vec<String> = std::mem::take(&mut *ui::QUEUE.lock().unwrap());
    for c in cmds {
        let p: Vec<&str> = c.splitn(3, '|').collect();
        match p.as_slice() {
            ["set", n] => {
                let f = vids_dir().join(n);
                if f.exists() {
                    set_wallpaper(f);
                }
            }
            ["del", n] => {
                let f = vids_dir().join(n);
                if st().current.as_ref() == Some(&f) {
                    stop();
                    st().current = None;
                    save_cfg();
                }
                let _ = fs::remove_file(f);
                publish_state();
        if !std::env::args().any(|a| a == "--tray") {
            open_panel();
        }
            }
            ["cfg", k, v] => apply_cfg(k, v),
            ["trim"] => trim_mem(),
            _ => {}
        }
    }
}
fn open_panel() {
    publish_state();
    ui::open(vids_dir());
}

// ---------- Menú de la bandeja ----------
unsafe fn open(target: &str) {
    ShellExecuteW(null_mut(), w("open").as_ptr(), w(target).as_ptr(), null(), null(), SW_SHOWNORMAL);
}
unsafe fn menu(hwnd: HWND) {
    let vids = scan();
    let m = CreatePopupMenu();
    for (i, v) in vids.iter().enumerate() {
        let name = v.file_stem().unwrap().to_string_lossy().to_string();
        let mut fl = MF_STRING;
        if st().current.as_ref() == Some(v) {
            fl |= MF_CHECKED;
        }
        AppendMenuW(m, fl, 1000 + i, w(&name).as_ptr());
    }
    if vids.is_empty() {
        AppendMenuW(m, MF_STRING | MF_GRAYED, 0, w("(la carpeta videos está vacía)").as_ptr());
    }
    AppendMenuW(m, MF_SEPARATOR, 0, null());
    AppendMenuW(m, MF_STRING, 6, w("Abrir panel").as_ptr());
    AppendMenuW(m, MF_STRING, 1, w("Abrir carpeta de videos").as_ptr());
    AppendMenuW(m, MF_STRING, 2, w("Descargar videos gratis (Pexels)").as_ptr());
    let bf = if st().batt { MF_STRING | MF_CHECKED } else { MF_STRING };
    AppendMenuW(m, bf, 4, w("Pausar con batería (ahorra energía)").as_ptr());
    let off_txt = if st().off { "Encender fondo animado" } else { "Apagar fondo animado (consumo 0)" };
    AppendMenuW(m, MF_STRING, 5, w(off_txt).as_ptr());
    AppendMenuW(m, MF_SEPARATOR, 0, null());
    AppendMenuW(m, MF_STRING, 3, w("Salir").as_ptr());

    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, hwnd, null());
    DestroyMenu(m);

    match cmd {
        6 => open_panel(),
        1 => open(&vids_dir().to_string_lossy()),
        2 => open(URL),
        3 => {
            DestroyWindow(hwnd);
        }
        4 => {
            st().batt = !st().batt;
            save_cfg();
            publish_state();
        if !std::env::args().any(|a| a == "--tray") {
            open_panel();
        }
        }
        5 => {
            if st().off {
                st().off = false;
                st().paused = false;
                ShowWindow(st().wall, SW_SHOW);
                if let Some(p) = st().current.clone() {
                    spawn(&p);
                }
            } else {
                st().off = true;
                stop();
                ShowWindow(st().wall, SW_HIDE);
            }
        }
        c if c >= 1000 => {
            if let Some(v) = vids.get((c - 1000) as usize) {
                set_wallpaper(v.clone());
            }
        }
        _ => {}
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        TRAY => {
            let ev = (lp as u32) & 0xFFFF;
            if ev == WM_LBUTTONUP {
                open_panel();
            } else if ev == WM_RBUTTONUP {
                menu(hwnd);
            }
            0
        }
        PANEL => {
            drain();
            0
        }
        OPEN_MSG => {
            open_panel();
            0
        }
        WATCH_MSG => {
            watch();
            0
        }
        RECOVER_MSG => {
            recover_desktop(false);
            0
        }
        WM_DISPLAYCHANGE => {
            recover_desktop(true);
            0
        }
        WM_ERASEBKGND if hwnd == st().wall => 1,
        WM_TIMER => {
            check_rotate();
            0
        }
        WM_POWERBROADCAST => {
            if wp == 0x8013 {
                // PBT_POWERSETTINGCHANGE: estado de la pantalla (0 = apagada)
                let s = &*(lp as *const POWERBROADCAST_SETTING);
                st().screen_off = s.Data[0] == 0;
                if !st().screen_off {
                    recover_desktop(false);
                }
                watch();
            } else if wp == 0x0012 || wp == 0x0007 {
                // PBT_APMRESUMEAUTOMATIC / PBT_APMRESUMESUSPEND: despertar de suspensión
                st().screen_off = false;
                recover_desktop(false);
                let h = hwnd as isize;
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(1500));
                    PostMessageW(h as HWND, RECOVER_MSG, 0, 0);
                });
            }
            1
        }
        m if WM_TASKBAR_CREATED != 0 && m == WM_TASKBAR_CREATED => {
            recover_desktop(true);
            0
        }
        WM_DESTROY => {
            stop();
            taskbar::apply(taskbar::TbCfg { mode: 0, color: 0, alpha: 0, blur: 10, border: true });
            let mut nid: NOTIFYICONDATAW = zeroed();
            nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = hwnd;
            nid.uID = 1;
            Shell_NotifyIconW(NIM_DELETE, &nid);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--organize") {
        load_cfg();
        let s = st();
        let cfg = organizer::OrgCfg {
            clean_empty: s.org_clean_empty,
            move_dirs: s.org_move_dirs,
            ignore_links: s.org_ignore_links,
            fallback_ext: s.org_fallback_ext,
            by_date: s.org_by_date,
            skip_conflict: s.org_skip_conflict,
            custom_rules: s.org_custom_rules.clone(),
            ignore_names: s.org_ignore_names.clone(),
        };
        let folder = args.get(i + 1).map(|s| PathBuf::from(s)).unwrap_or_else(|| organizer::default_folder("downloads"));
        let _ = organizer::run(&folder, &cfg, false);
        return;
    }
    unsafe {
        let existing = FindWindowW(w("FondoTiny").as_ptr(), w("FondoTrayHost").as_ptr());
        if !existing.is_null() {
            PostMessageW(existing, OPEN_MSG, 0, 0);
            return;
        }
        SetProcessDPIAware();
        WM_TASKBAR_CREATED = RegisterWindowMessageW(w("TaskbarCreated").as_ptr());
        no_throttle(GetCurrentProcess());
        gpu_pref(&std::env::current_exe().unwrap());

        let hinst = GetModuleHandleW(null());
        let class = w("FondoTiny");
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = hinst;
        wc.lpszClassName = class.as_ptr();
        wc.hbrBackground = GetStockObject(BLACK_BRUSH) as HBRUSH;
        RegisterClassW(&wc);

        // Ventana del fondo (hija del escritorio, pantalla completa)
        let parent = find_parent();
        let sw = GetSystemMetrics(SM_CXSCREEN);
        let sh = GetSystemMetrics(SM_CYSCREEN);
        st().wall = CreateWindowExW(
            0, class.as_ptr(), null(), WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN,
            0, 0, sw, sh, parent, null_mut(), hinst, null(),
        );

        // Ventana invisible: bandeja, temporizador y avisos de energía
        let tray = CreateWindowExW(
            WS_EX_TOOLWINDOW, class.as_ptr(), w("FondoTrayHost").as_ptr(), WS_POPUP,
            0, 0, 0, 0, null_mut(), null_mut(), hinst, null(),
        );
        let mut nid: NOTIFYICONDATAW = zeroed();
        nid.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        nid.hWnd = tray;
        nid.uID = 1;
        nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        nid.uCallbackMessage = TRAY;
        let mut ico = LoadIconW(hinst, 1usize as *const u16);
        if ico.is_null() {
            ico = LoadIconW(null_mut(), IDI_APPLICATION);
        }
        nid.hIcon = ico;
        for (i, c) in "Zenth — Tu escritorio vivo".encode_utf16().enumerate() {
            nid.szTip[i] = c;
        }
        Shell_NotifyIconW(NIM_ADD, &nid);
        SetTimer(tray, 1, 5000, None);
        start_watcher(tray as isize);

        // Aviso cuando la pantalla se apaga o se enciende
        let guid = GUID {
            data1: 0x6fe69556,
            data2: 0x704a,
            data3: 0x47a0,
            data4: [0x8f, 0x24, 0xc2, 0x8d, 0x93, 0x6f, 0xda, 0x47],
        };
        RegisterPowerSettingNotification(tray as HANDLE, &guid, 0);

        // Restaurar ajustes y último fondo
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
        player::init_mf();
        let had_cfg = dir().join("config.txt").exists();
        load_cfg();
        if !had_cfg || st().autostart {
            set_autostart(st().autostart);
        }
        widgets::set_note(&st().w_note);
        widgets::init();
        widgets::set_cfg(widget_cfg());
        topbar::set_label(&st().top_label);
        topbar::init();
        topbar::set_cfg(st().top_bar);
        if st().tb_mode != 0 {
            taskbar::force_apply(current_tb_cfg());
        }
        if st().tb_autohide {
            taskbar::set_autohide(true);
        }
        if st().awake {
            taskbar::set_awake(true);
        }
        if st().auto_update {
            let u = if st().update_url.trim().is_empty() {
                updater::DEFAULT_UPDATE_URL.to_string()
            } else {
                st().update_url.clone()
            };
            updater::check_background_and_prompt(u);
        }
        ui::init(tray as isize);
        let init_wall = st()
            .current
            .clone()
            .filter(|p| p.exists())
            .or_else(|| scan().into_iter().next());
        if let Some(p) = init_wall {
            set_wallpaper(p);
        }
        publish_state();
        if !std::env::args().any(|a| a == "--tray") {
            open_panel();
        }

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
