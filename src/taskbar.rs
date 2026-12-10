use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::mpsc::{self, Sender};
use std::sync::OnceLock;
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, S_OK};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Power::{
    SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
};
use windows_sys::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Shell::{
    SHAppBarMessage, SHEmptyRecycleBinW, ABM_GETSTATE, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA,
    SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowExW, FindWindowW, GetClassNameW, GetForegroundWindow, GetWindowLongW,
    GetWindowThreadProcessId, IsWindowVisible, IsZoomed, SendMessageTimeoutW, SendMessageW,
    SetWindowLongW, GWL_EXSTYLE, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_COMMAND, WM_SETTINGCHANGE,
    WS_EX_LAYERED,
};

const EXPLORER_TAP_DLL: &[u8] = include_bytes!("../assets/ExplorerTAP.dll");

// {5bcf9150-c28a-4ef2-913c-4c3ea2f5ead0}
const IID_ITASKBAR_APPEARANCE_SERVICE: GUID = GUID {
    data1: 0x5BCF9150,
    data2: 0xC28A,
    data3: 0x4EF2,
    data4: [0x91, 0x3C, 0x4C, 0x3E, 0xA2, 0xF5, 0xEA, 0xD0],
};

#[repr(C)]
struct AccentPolicy {
    accent_state: u32,
    accent_flags: u32,
    gradient_color: u32,
    animation_id: u32,
}

#[repr(C)]
struct WindowCompositionAttribData {
    attrib: u32,
    pv_data: *mut AccentPolicy,
    cb_data: usize,
}

type SetWcaFn = unsafe extern "system" fn(HWND, *mut WindowCompositionAttribData) -> BOOL;
type InjectExplorerTapFn = unsafe extern "system" fn(HWND, *const GUID, *mut *mut c_void) -> i32;

#[derive(Clone, Copy, PartialEq)]
pub struct TbCfg {
    pub mode: u8,     // 0=Normal, 1=Transparente, 2=Desenfoque, 3=Acrílico, 4=Sólido
    pub color: u32,   // 0xRRGGBB
    pub alpha: u8,    // 0..=100
    pub blur: u8,     // 1..=25 px
    pub border: bool, // mostrar línea superior
}

#[derive(Clone, Copy, PartialEq)]
pub struct TbRules {
    pub dynamic: bool,
    pub desk: TbCfg,
    pub max_win: TbCfg,
    pub start_menu: TbCfg,
    pub search_menu: TbCfg,
}

static TX: OnceLock<Sender<TbCfg>> = OnceLock::new();
static RULES: std::sync::Mutex<Option<TbRules>> = std::sync::Mutex::new(None);
static LAST_CMD: std::sync::Mutex<Option<TbCfg>> = std::sync::Mutex::new(None);

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn ensure_tap_file() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(|p| std::path::PathBuf::from(p).join("Zenth"))
        .or_else(|| std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())))?;
    let _ = std::fs::create_dir_all(&base);
    let dll = base.join("ExplorerTAP.dll");
    let need = std::fs::metadata(&dll)
        .map(|m| m.len() != EXPLORER_TAP_DLL.len() as u64)
        .unwrap_or(true);
    if need {
        let _ = std::fs::write(&dll, EXPLORER_TAP_DLL);
    }
    Some(dll)
}

unsafe extern "system" fn enum_secondary_cb(hwnd: HWND, lp: LPARAM) -> BOOL {
    let mut cls = [0u16; 64];
    let n = GetClassNameW(hwnd, cls.as_mut_ptr(), 64) as usize;
    if String::from_utf16_lossy(&cls[..n]) == "Shell_SecondaryTrayWnd" {
        let list = &mut *(lp as *mut Vec<HWND>);
        list.push(hwnd);
    }
    1
}

unsafe fn all_taskbars() -> Vec<HWND> {
    let mut roots = Vec::new();
    let main_tb = FindWindowW(w("Shell_TrayWnd").as_ptr(), null());
    if !main_tb.is_null() {
        roots.push(main_tb);
    }
    EnumWindows(Some(enum_secondary_cb), &mut roots as *mut Vec<HWND> as LPARAM);
    roots
}

unsafe fn is_xaml_taskbar(main_tb: HWND) -> bool {
    !main_tb.is_null()
        && !FindWindowExW(
            main_tb,
            null_mut(),
            w("Windows.UI.Composition.DesktopWindowContentBridge").as_ptr(),
            null(),
        )
        .is_null()
}

unsafe fn com_release(obj: *mut c_void) {
    if !obj.is_null() {
        let vt = *(obj as *const *const *const c_void);
        let rel: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vt.add(2));
        rel(obj);
    }
}

unsafe fn apply_win10(roots: &[HWND], cmd: TbCfg) {
    let user32 = GetModuleHandleW(w("user32.dll").as_ptr());
    if user32.is_null() {
        return;
    }
    let Some(proc) = GetProcAddress(user32, b"SetWindowCompositionAttribute\0".as_ptr()) else {
        return;
    };
    let set_wca: SetWcaFn = std::mem::transmute(proc);

    let r = (cmd.color >> 16) & 0xFF;
    let g = (cmd.color >> 8) & 0xFF;
    let b = cmd.color & 0xFF;
    let a = ((cmd.alpha.min(100) as u32) * 255 / 100).max(1);
    let abgr = (a << 24) | (b << 16) | (g << 8) | r;

    let (state, flags, grad): (u32, u32, u32) = match cmd.mode {
        1 => (2, 2, 0x0000_0000),
        2 => (3, 2, abgr),
        3 => (4, 2, abgr),
        4 => (1, 2, (0xFF << 24) | (b << 16) | (g << 8) | r),
        _ => (0, 0, 0),
    };

    for &root in roots {
        let ex = GetWindowLongW(root, GWL_EXSTYLE) as u32;
        if ex & WS_EX_LAYERED != 0 {
            SetWindowLongW(root, GWL_EXSTYLE, (ex & !WS_EX_LAYERED) as i32);
        }
        let mut policy = AccentPolicy {
            accent_state: state,
            accent_flags: flags,
            gradient_color: grad,
            animation_id: 0,
        };
        let mut data = WindowCompositionAttribData {
            attrib: 19,
            pv_data: &mut policy,
            cb_data: size_of::<AccentPolicy>(),
        };
        set_wca(root, &mut data);
    }
}

unsafe fn apply_xaml(svc: *mut c_void, roots: &[HWND], cmd: TbCfg) {
    if svc.is_null() {
        return;
    }
    let vt = *(svc as *const *const *const c_void);
    let set_app: unsafe extern "system" fn(*mut c_void, HWND, u32, u32) -> i32 =
        std::mem::transmute(*vt.add(3));
    let set_blur: unsafe extern "system" fn(*mut c_void, HWND, u32, f32) -> i32 =
        std::mem::transmute(*vt.add(4));
    let ret_def: unsafe extern "system" fn(*mut c_void, HWND) -> i32 =
        std::mem::transmute(*vt.add(5));
    let set_bdr: unsafe extern "system" fn(*mut c_void, HWND, BOOL) -> i32 =
        std::mem::transmute(*vt.add(6));

    let r = (cmd.color >> 16) & 0xFF;
    let g = (cmd.color >> 8) & 0xFF;
    let b = cmd.color & 0xFF;
    let a = ((cmd.alpha.min(100) as u32) * 255 / 100).max(1);
    let abgr = (a << 24) | (b << 16) | (g << 8) | r;
    let bdr: BOOL = if cmd.border { 1 } else { 0 };
    let blur_r = (cmd.blur.clamp(1, 25)) as f32;

    for &tb in roots {
        let ex = GetWindowLongW(tb, GWL_EXSTYLE) as u32;
        if ex & WS_EX_LAYERED != 0 {
            SetWindowLongW(tb, GWL_EXSTYLE, (ex & !WS_EX_LAYERED) as i32);
        }
        match cmd.mode {
            0 => {
                let _ = ret_def(svc, tb);
                let _ = set_bdr(svc, tb, 1);
            }
            1 => {
                let _ = set_app(svc, tb, 1, 0x0000_0000);
                let _ = set_bdr(svc, tb, bdr);
            }
            2 => {
                let _ = set_blur(svc, tb, abgr, blur_r);
                let _ = set_bdr(svc, tb, bdr);
            }
            3 => {
                let _ = set_app(svc, tb, 1, abgr);
                let _ = set_bdr(svc, tb, bdr);
            }
            4 => {
                let _ = set_app(svc, tb, 1, (0xFF << 24) | (b << 16) | (g << 8) | r);
                let _ = set_bdr(svc, tb, bdr);
            }
            _ => {}
        }
    }
}

fn worker(rx: mpsc::Receiver<TbCfg>) {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        );
        let mut svc: *mut c_void = null_mut();
        let mut svc_pid: u32 = 0;
        let mut inject_fn: Option<InjectExplorerTapFn> = None;

        while let Ok(mut cmd) = rx.recv() {
            while let Ok(next) = rx.try_recv() {
                cmd = next;
            }
            let roots = all_taskbars();
            let Some(&main_tb) = roots.first() else { continue };

            if !is_xaml_taskbar(main_tb) {
                apply_win10(&roots, cmd);
                continue;
            }

            if cmd.mode == 0 && svc.is_null() {
                continue;
            }

            let mut pid: u32 = 0;
            GetWindowThreadProcessId(main_tb, &mut pid);
            if pid != 0 && (svc.is_null() || svc_pid != pid) {
                if !svc.is_null() {
                    com_release(svc);
                    svc = null_mut();
                }
                if inject_fn.is_none() {
                    if let Some(dll) = ensure_tap_file() {
                        let h = LoadLibraryW(w(&dll.to_string_lossy()).as_ptr());
                        if !h.is_null() {
                            if let Some(p) = GetProcAddress(h, b"InjectExplorerTAP\0".as_ptr()) {
                                inject_fn = Some(std::mem::transmute(p));
                            }
                        }
                    }
                }
                if let Some(inject) = inject_fn {
                    let mut out = null_mut();
                    let hr = inject(main_tb, &IID_ITASKBAR_APPEARANCE_SERVICE, &mut out);
                    if hr == S_OK && !out.is_null() {
                        svc = out;
                        svc_pid = pid;
                        let vt = *(svc as *const *const *const c_void);
                        let on_die: unsafe extern "system" fn(*mut c_void, u32) -> i32 =
                            std::mem::transmute(*vt.add(8));
                        let _ = on_die(svc, GetCurrentProcessId());
                    }
                }
            }

            if !svc.is_null() {
                apply_xaml(svc, &roots, cmd);
            }
        }
    }
}

pub unsafe fn apply(cfg: TbCfg) {
    {
        let mut last = LAST_CMD.lock().unwrap();
        if *last == Some(cfg) {
            return;
        }
        *last = Some(cfg);
    }
    let tx = TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<TbCfg>();
        std::thread::spawn(move || worker(rx));
        tx
    });
    let _ = tx.send(cfg);
}

pub unsafe fn force_apply(cfg: TbCfg) {
    *LAST_CMD.lock().unwrap() = None;
    apply(cfg);
}

unsafe fn detect_dynamic_cfg(r: &TbRules) -> TbCfg {
    let fg = GetForegroundWindow();
    if !fg.is_null() && IsWindowVisible(fg) != 0 {
        let mut cls = [0u16; 64];
        let n = GetClassNameW(fg, cls.as_mut_ptr(), 64) as usize;
        let cname = String::from_utf16_lossy(&cls[..n]);
        if cname == "Windows.UI.Core.CoreWindow" || cname.contains("StartMenu") {
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(fg, &mut pid);
            if cname.contains("StartMenu") {
                return r.start_menu;
            }
            // Check if SearchHost or StartMenuExperienceHost via title/class fallback
            return r.start_menu;
        }
        if cname.contains("Search") {
            return r.search_menu;
        }
        if IsZoomed(fg) != 0 && cname != "Progman" && cname != "WorkerW" {
            return r.max_win;
        }
    }
    r.desk
}

pub unsafe fn set_rules(rules: TbRules) {
    let was_dyn = RULES.lock().map(|g| g.map(|x| x.dynamic).unwrap_or(false)).unwrap_or(false);
    if let Ok(mut g) = RULES.lock() {
        *g = Some(rules);
    }
    if rules.dynamic {
        let cfg = detect_dynamic_cfg(&rules);
        apply(cfg);
        if !was_dyn {
            std::thread::spawn(|| unsafe {
                loop {
                    std::thread::sleep(std::time::Duration::from_millis(240));
                    let cur = RULES.lock().ok().and_then(|g| *g);
                    let Some(r) = cur else { break };
                    if !r.dynamic {
                        break;
                    }
                    let cfg = detect_dynamic_cfg(&r);
                    apply(cfg);
                }
            });
        }
    } else {
        apply(rules.desk);
    }
}

/// Auto-ocultar barra de tareas estilo Lucent (SHAppBarMessage ABS_AUTOHIDE)
pub unsafe fn set_autohide(enable: bool) {
    let main_tb = FindWindowW(w("Shell_TrayWnd").as_ptr(), null());
    if main_tb.is_null() {
        return;
    }
    let mut abd: APPBARDATA = zeroed();
    abd.cbSize = size_of::<APPBARDATA>() as u32;
    abd.hWnd = main_tb;
    let cur = SHAppBarMessage(ABM_GETSTATE, &mut abd) as u32;
    let has = (cur & ABS_AUTOHIDE) != 0;
    if has == enable {
        return;
    }
    abd.lParam = if enable { (cur | ABS_AUTOHIDE) as isize } else { (cur & !ABS_AUTOHIDE) as isize };
    SHAppBarMessage(ABM_SETSTATE, &mut abd);
}

unsafe fn reg_dword(subkey: &str, name: &str, val: u32) {
    RegSetKeyValueW(
        HKEY_CURRENT_USER,
        w(subkey).as_ptr(),
        w(name).as_ptr(),
        REG_DWORD,
        &val as *const u32 as *const _,
        size_of::<u32>() as u32,
    );
    let mut res: usize = 0;
    let tray = w("TraySettings");
    SendMessageTimeoutW(
        HWND_BROADCAST,
        WM_SETTINGCHANGE,
        0,
        tray.as_ptr() as LPARAM,
        SMTO_ABORTIFHUNG,
        250,
        &mut res,
    );
}

/// Alineación de iconos en Windows 11 (0 = Izquierda, 1 = Centro)
pub unsafe fn set_align(center: bool) {
    reg_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced",
        "TaskbarAl",
        if center { 1 } else { 0 },
    );
}

/// Barra de búsqueda de Windows (0 = Oculta, 1 = Icono, 2 = Cuadro)
pub unsafe fn set_search_mode(mode: u8) {
    reg_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Search",
        "SearchboxTaskbarMode",
        mode.min(2) as u32,
    );
}

/// Botón Vista de tareas en Windows 11/10
pub unsafe fn set_taskview(show: bool) {
    reg_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced",
        "ShowTaskViewButton",
        if show { 1 } else { 0 },
    );
}

/// Botón Widgets de Windows 11
pub unsafe fn set_win_widgets(show: bool) {
    reg_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced",
        "TaskbarDa",
        if show { 1 } else { 0 },
    );
}

/// Mostrar segundos en el reloj del sistema de Windows
pub unsafe fn set_clock_sec(show: bool) {
    reg_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced",
        "ShowSecondsInSystemClock",
        if show { 1 } else { 0 },
    );
}

/// Tamaño de la barra de tareas en Windows 11 (0 = Pequeña, 1 = Normal, 2 = Grande)
pub unsafe fn set_tb_size(sz: u8) {
    reg_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced",
        "TaskbarSi",
        sz.min(2) as u32,
    );
}

/// Mostrar insignias (badges) de notificaciones en iconos
pub unsafe fn set_tb_badges(show: bool) {
    reg_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced",
        "TaskbarBadges",
        if show { 1 } else { 0 },
    );
}

/// Botón "Mostrar escritorio" en la esquina de la barra
pub unsafe fn set_tb_show_desk(show: bool) {
    reg_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced",
        "TaskbarSd",
        if show { 1 } else { 0 },
    );
}

/// Combinar botones de la barra (0 = Siempre, 1 = Cuando esté llena, 2 = Nunca)
pub unsafe fn set_tb_combine(mode: u8) {
    reg_dword(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced",
        "TaskbarGlomLevel",
        mode.min(2) as u32,
    );
}

/// Alternar iconos del escritorio (Modo Enfoque)
unsafe extern "system" fn find_defview_cb(hwnd: HWND, lp: LPARAM) -> BOOL {
    let sv = FindWindowExW(hwnd, null_mut(), w("SHELLDLL_DefView").as_ptr(), null());
    if !sv.is_null() {
        *(lp as *mut HWND) = sv;
        return 0;
    }
    1
}
pub unsafe fn toggle_desktop_icons() {
    let mut sv: HWND = null_mut();
    let prog = FindWindowW(w("Progman").as_ptr(), null());
    if !prog.is_null() {
        sv = FindWindowExW(prog, null_mut(), w("SHELLDLL_DefView").as_ptr(), null());
    }
    if sv.is_null() {
        EnumWindows(Some(find_defview_cb), &mut sv as *mut HWND as LPARAM);
    }
    if !sv.is_null() {
        SendMessageW(sv, WM_COMMAND, 0x7402, 0);
    }
}

/// Mantener PC despierta (Modo Cafeína)
pub unsafe fn set_awake(on: bool) {
    if on {
        SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED);
    } else {
        SetThreadExecutionState(ES_CONTINUOUS);
    }
}

/// Vaciar Papelera de reciclaje silenciosamente
pub unsafe fn empty_recycle_bin() {
    SHEmptyRecycleBinW(
        null_mut(),
        null(),
        SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
    );
}
