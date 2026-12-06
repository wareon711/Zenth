// Servidor local mínimo: existe SOLO mientras el panel está abierto.
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::net::{TcpListener, TcpStream};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime};
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IsWindowVisible, LoadIconW, PostMessageW, SendMessageW,
    WM_APP, WM_SETICON,
};

pub static QUEUE: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub static STATE: Mutex<String> = Mutex::new(String::new());
static VIDEO_CACHE: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
static OPEN: AtomicBool = AtomicBool::new(false);
static NOTIFY: AtomicIsize = AtomicIsize::new(0);
const HTML: &str = include_str!("ui.html");
const ICO: &[u8] = include_bytes!("zenth.ico");

pub fn init(h: isize) {
    NOTIFY.store(h, SeqCst);
}
pub fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}
fn push(c: String) {
    QUEUE.lock().unwrap().push(c);
    unsafe {
        PostMessageW(NOTIFY.load(SeqCst) as HWND, WM_APP + 2, 0, 0);
    }
}
fn dec(s: &str) -> String {
    let b = s.as_bytes();
    let (mut o, mut i) = (Vec::new(), 0);
    while i < b.len() {
        if b[i] == b'+' {
            o.push(b' ');
            i += 1;
            continue;
        }
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(h) = std::str::from_utf8(&b[i + 1..i + 3]) {
                if let Ok(v) = u8::from_str_radix(h, 16) {
                    o.push(v);
                    i += 3;
                    continue;
                }
            }
        }
        o.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&o).to_string()
}
fn ext(n: &str) -> String {
    Path::new(n).extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase()
}
fn is_media(n: &str) -> bool {
    matches!(
        ext(n).as_str(),
        "mp4" | "webm" | "mkv" | "mov" | "gif" | "apng" | "webp" | "png" | "jpg" | "jpeg" | "bmp"
    )
}
fn mime(n: &str) -> &'static str {
    match ext(n).as_str() {
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mkv" => "video/x-matroska",
        "mov" => "video/quicktime",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "png" | "apng" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "bmp" => "image/bmp",
        _ => "application/octet-stream",
    }
}
fn send(s: &mut TcpStream, code: &str, ct: &str, body: &[u8]) {
    let h = format!(
        "HTTP/1.1 {code}\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = s.write_all(h.as_bytes());
    let _ = s.write_all(body);
}
fn serve(s: &mut TcpStream, p: PathBuf, range: Option<String>) {
    let name = p.to_string_lossy().to_string();
    let Ok(mut f) = fs::File::open(&p) else { return send(s, "404 Not Found", "text/plain", b"") };
    let total = f.metadata().map(|m| m.len()).unwrap_or(0);
    if total == 0 {
        return send(s, "404 Not Found", "text/plain", b"");
    }
    let (mut a, mut b, mut code) = (0u64, total - 1, "200 OK");
    if let Some(r) = range.and_then(|r| r.strip_prefix("bytes=").map(String::from)) {
        if let Some((x, y)) = r.split_once('-') {
            a = x.parse().unwrap_or(0).min(total - 1);
            if let Ok(v) = y.parse::<u64>() {
                b = v.min(total - 1).max(a);
            }
            code = "206 Partial Content";
        }
    }
    let h = format!(
        "HTTP/1.1 {code}\r\nContent-Type: {}\r\nContent-Length: {}\r\nContent-Range: bytes {a}-{b}/{total}\r\nAccept-Ranges: bytes\r\nConnection: close\r\n\r\n",
        mime(&name),
        b - a + 1
    );
    let _ = s.write_all(h.as_bytes());
    let _ = f.seek(SeekFrom::Start(a));
    let _ = io::copy(&mut f.take(b - a + 1), s);
}

fn handle(mut s: TcpStream, vids: PathBuf) {
    let _ = s.set_nonblocking(false);
    let _ = s.set_read_timeout(Some(Duration::from_secs(30)));
    let Ok(c) = s.try_clone() else { return };
    let mut r = BufReader::new(c);
    let mut line = String::new();
    if r.read_line(&mut line).unwrap_or(0) == 0 {
        return;
    }
    let mut it = line.split_whitespace();
    let m = it.next().unwrap_or("").to_string();
    let target = it.next().unwrap_or("/").to_string();
    let (mut len, mut range, mut host, mut origin, mut fetch_site) = (0u64, None, String::new(), String::new(), String::new());
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).unwrap_or(0) == 0 || h.trim().is_empty() {
            break;
        }
        let l = h.to_lowercase();
        if let Some(v) = l.strip_prefix("content-length:") {
            len = v.trim().parse().unwrap_or(0);
        } else if let Some(v) = l.strip_prefix("range:") {
            range = Some(v.trim().to_string());
        } else if let Some(v) = l.strip_prefix("host:") {
            host = v.trim().to_string();
        } else if let Some(v) = l.strip_prefix("origin:") {
            origin = v.trim().to_string();
        } else if let Some(v) = l.strip_prefix("sec-fetch-site:") {
            fetch_site = v.trim().to_string();
        }
    }
    let (path, q) = target.split_once('?').unwrap_or((&target, ""));
    if path.starts_with("/api/") {
        if !host.starts_with("127.0.0.1:") {
            return send(&mut s, "403 Forbidden", "text/plain", b"forbidden");
        }
        if m == "POST" {
            let bad_origin = !origin.is_empty() && !origin.starts_with("http://127.0.0.1:");
            let bad_site = !fetch_site.is_empty() && fetch_site != "same-origin";
            if bad_origin || bad_site {
                return send(&mut s, "403 Forbidden", "text/plain", b"forbidden");
            }
        }
    }
    let arg = |k: &str| -> String {
        q.split('&')
            .find_map(|p| p.split_once('=').filter(|(a, _)| *a == k).map(|(_, v)| dec(v)))
            .unwrap_or_default()
    };
    let safe = |n: &str| !n.is_empty() && Path::new(n).file_name().map(|f| f == n).unwrap_or(false);
    let ok = |s: &mut TcpStream| send(s, "200 OK", "text/plain", b"ok");

    match (m.as_str(), path) {
        ("GET", "/") => send(&mut s, "200 OK", "text/html; charset=utf-8", HTML.as_bytes()),
        ("GET", "/favicon.ico") => send(&mut s, "200 OK", "image/x-icon", ICO),
        ("GET", "/api/state") => {
            let j = STATE.lock().unwrap().clone();
            send(&mut s, "200 OK", "application/json", j.as_bytes());
        }
        ("GET", "/api/windows/appearance") => {
            let j = match crate::windows_appearance::status_json() {
                Ok(j) => j,
                Err(e) => format!("{{\"ok\":false,\"error\":\"{}\"}}", esc(&e)),
            };
            send(&mut s, "200 OK", "application/json", j.as_bytes());
        }
        ("POST", "/api/windows/appearance") => {
            let j = match crate::windows_appearance::apply(
                &arg("system"),
                &arg("apps"),
                &arg("transparency"),
                &arg("accent"),
            ) {
                Ok(j) => j,
                Err(e) => format!("{{\"ok\":false,\"error\":\"{}\"}}", esc(&e)),
            };
            send(&mut s, "200 OK", "application/json", j.as_bytes());
        }
        ("POST", "/api/windows/appearance/restore") => {
            let j = match crate::windows_appearance::restore() {
                Ok(j) => j,
                Err(e) => format!("{{\"ok\":false,\"error\":\"{}\"}}", esc(&e)),
            };
            send(&mut s, "200 OK", "application/json", j.as_bytes());
        }
        ("GET", "/api/list") => {
            let mut v: Vec<String> = fs::read_dir(&vids)
                .map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect())
                .unwrap_or_default();
            v.retain(|n| is_media(n));
            v.sort();
            let j = format!("[{}]", v.iter().map(|n| format!("\"{}\"", esc(n))).collect::<Vec<_>>().join(","));
            send(&mut s, "200 OK", "application/json", j.as_bytes());
        }
        ("GET", p) if p.starts_with("/media/") => {
            let n = dec(&p[7..]);
            if safe(&n) {
                serve(&mut s, vids.join(n), range);
            } else {
                send(&mut s, "404 Not Found", "text/plain", b"");
            }
        }
        ("POST", "/api/set") => {
            push(format!("set|{}", arg("name")));
            ok(&mut s);
        }
        ("POST", "/api/del") => {
            push(format!("del|{}", arg("name")));
            ok(&mut s);
        }
        ("POST", "/api/cfg") => {
            push(format!("cfg|{}|{}", arg("k"), arg("v")));
            ok(&mut s);
        }
        ("POST", "/api/org/run") => {
            let folder = crate::organizer::default_folder(&arg("folder"));
            let dry = arg("dry") == "1";
            let cfg = crate::organizer::OrgCfg {
                clean_empty: arg("empty") != "0",
                move_dirs: arg("dirs") != "0",
                ignore_links: arg("links") != "0",
                fallback_ext: arg("fb") != "0",
                by_date: arg("date") == "1",
                skip_conflict: arg("skip") == "1",
                custom_rules: arg("rules"),
                ignore_names: arg("ignore"),
            };
            let j = crate::organizer::run(&folder, &cfg, dry);
            send(&mut s, "200 OK", "application/json", j.as_bytes());
        }
        ("POST", "/api/org/undo") => {
            let j = crate::organizer::undo();
            send(&mut s, "200 OK", "application/json", j.as_bytes());
        }
        ("GET", "/api/update/check") => {
            let url = arg("url");
            let target = if url.trim().is_empty() {
                crate::updater::DEFAULT_UPDATE_URL.to_string()
            } else {
                url
            };
            let j = crate::updater::check_json(&target);
            send(&mut s, "200 OK", "application/json", j.as_bytes());
        }
        ("POST", "/api/update/apply") => {
            let j = crate::updater::apply_latest_async();
            send(&mut s, "200 OK", "application/json", j.as_bytes());
        }
        ("GET", "/api/update/status") => {
            let j = crate::updater::status_json();
            send(&mut s, "200 OK", "application/json", j.as_bytes());
        }
        ("POST", "/api/update/cancel") => {
            let j = crate::updater::cancel_update();
            send(&mut s, "200 OK", "application/json", j.as_bytes());
        }
        ("POST", "/api/util/temp") => {
            let j = crate::organizer::clean_temp();
            send(&mut s, "200 OK", "application/json", j.as_bytes());
        }
        ("POST", "/api/util/open") => {
            let folder = arg("folder");
            let path = match folder.as_str() {
                "desktop" => crate::organizer::default_folder("desktop"),
                "documents" => crate::organizer::default_folder("documents"),
                "videos" => std::env::current_exe()
                    .ok()
                    .and_then(|p| p.parent().map(|p| p.join("videos")))
                    .unwrap_or_else(|| std::env::current_dir().unwrap_or_default().join("videos")),
                _ => crate::organizer::default_folder("downloads"),
            };
            let _ = std::fs::create_dir_all(&path);
            let _ = Command::new("explorer.exe")
                .arg(&path)
                .creation_flags(0x0800_0000)
                .spawn();
            send(&mut s, "200 OK", "application/json", b"{\"ok\":true}");
        }
        ("POST", "/api/util/recycle") => {
            unsafe { crate::taskbar::empty_recycle_bin() };
            send(&mut s, "200 OK", "application/json", b"{\"ok\":true}");
        }
        ("POST", "/api/util/icons") => {
            unsafe { crate::taskbar::toggle_desktop_icons() };
            send(&mut s, "200 OK", "application/json", b"{\"ok\":true}");
        }
        ("POST", "/api/util/ram") => {
            push("trim".to_string());
            send(&mut s, "200 OK", "application/json", b"{\"ok\":true}");
        }
        ("POST", "/api/util/explorer") => {
            let _ = Command::new("cmd")
                .args(["/C", "taskkill /F /IM explorer.exe && start explorer.exe"])
                .creation_flags(0x0800_0000)
                .spawn();
            send(&mut s, "200 OK", "application/json", b"{\"ok\":true}");
        }
        ("GET", "/api/win/status") => {
            match crate::windows_appearance::status_json() {
                Ok(j) => send(&mut s, "200 OK", "application/json", j.as_bytes()),
                Err(e) => {
                    let j = format!("{{\"ok\":false,\"error\":\"{}\"}}", esc(&e));
                    send(&mut s, "500 Internal Server Error", "application/json", j.as_bytes());
                }
            }
        }
        ("POST", "/api/win/apply") => {
            let sys = arg("system");
            let apps = arg("apps");
            let tr = arg("transparency");
            let acc = arg("accent");
            match crate::windows_appearance::apply(
                if sys.is_empty() { "keep" } else { &sys },
                if apps.is_empty() { "keep" } else { &apps },
                if tr.is_empty() { "keep" } else { &tr },
                if acc.is_empty() { "keep" } else { &acc },
            ) {
                Ok(j) => send(&mut s, "200 OK", "application/json", j.as_bytes()),
                Err(e) => {
                    let j = format!("{{\"ok\":false,\"error\":\"{}\"}}", esc(&e));
                    send(&mut s, "400 Bad Request", "application/json", j.as_bytes());
                }
            }
        }
        ("POST", "/api/win/restore") => {
            match crate::windows_appearance::restore() {
                Ok(j) => send(&mut s, "200 OK", "application/json", j.as_bytes()),
                Err(e) => {
                    let j = format!("{{\"ok\":false,\"error\":\"{}\"}}", esc(&e));
                    send(&mut s, "400 Bad Request", "application/json", j.as_bytes());
                }
            }
        }
        ("POST", "/api/upload") => {
            let n = arg("name");
            if safe(&n) && is_media(&n) {
                if let Ok(mut f) = fs::File::create(vids.join(&n)) {
                    let _ = io::copy(&mut (&mut r).take(len), &mut f);
                }
            }
            ok(&mut s);
        }
        ("GET", "/api/workshop/catalog") => {
            match workshop_catalog(&vids, arg("refresh") == "1") {
                Ok(data) => send(&mut s, "200 OK", "application/json; charset=utf-8", &data),
                Err(e) => {
                    let j = format!("{{\"error\":\"{}\"}}", esc(&e));
                    send(&mut s, "502 Bad Gateway", "application/json", j.as_bytes());
                }
            }
        }
        ("GET", "/api/workshop/lively") => {
            match lively_catalog(&vids, arg("refresh") == "1") {
                Ok(data) => send(&mut s, "200 OK", "application/json; charset=utf-8", &data),
                Err(e) => {
                    let j = format!("{{\"error\":\"{}\"}}", esc(&e));
                    send(&mut s, "502 Bad Gateway", "application/json", j.as_bytes());
                }
            }
        }
        ("POST", "/api/workshop/download_direct") => {
            let url = arg("url");
            let title = arg("title");
            let apply = arg("apply") == "1";
            match download_direct(&vids, &url, &title, apply) {
                Ok(name) => {
                    let j = format!("{{\"ok\":true,\"name\":\"{}\"}}", esc(&name));
                    send(&mut s, "200 OK", "application/json", j.as_bytes());
                }
                Err(e) => {
                    let j = format!("{{\"ok\":false,\"error\":\"{}\"}}", esc(&e));
                    send(&mut s, "502 Bad Gateway", "application/json", j.as_bytes());
                }
            }
        }
        ("GET", "/api/workshop/video") => {
            let slug = arg("slug");
            match resolve_video_url(&slug) {
                Ok(u) => {
                    let j = format!("{{\"url\":\"{}\"}}", esc(&u));
                    send(&mut s, "200 OK", "application/json", j.as_bytes());
                }
                Err(e) => {
                    let j = format!("{{\"error\":\"{}\"}}", esc(&e));
                    send(&mut s, "404 Not Found", "application/json", j.as_bytes());
                }
            }
        }
        ("POST", "/api/workshop/download") => {
            let slug = arg("slug");
            let title = arg("title");
            let apply = arg("apply") == "1";
            match download_workshop(&vids, &slug, &title, apply) {
                Ok(name) => {
                    let j = format!("{{\"ok\":true,\"name\":\"{}\"}}", esc(&name));
                    send(&mut s, "200 OK", "application/json", j.as_bytes());
                }
                Err(e) => {
                    let j = format!("{{\"ok\":false,\"error\":\"{}\"}}", esc(&e));
                    send(&mut s, "502 Bad Gateway", "application/json", j.as_bytes());
                }
            }
        }
        _ => send(&mut s, "404 Not Found", "text/plain", b""),
    }
}

fn curl_cmd() -> Command {
    let mut c = Command::new("curl.exe");
    c.creation_flags(0x0800_0000);
    c.args([
        "-s",
        "-L",
        "--max-time",
        "120",
        "-H",
        "User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
        "-H",
        "Accept-Language: es-ES,es;q=0.9,en;q=0.8",
    ]);
    c
}

fn valid_slug(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 160
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn workshop_catalog(vids: &Path, refresh: bool) -> Result<Vec<u8>, String> {
    let cache = vids.parent().unwrap_or(vids).join("workshop_cache.json");
    if !refresh {
        if let Ok(meta) = fs::metadata(&cache) {
            let fresh = meta
                .modified()
                .ok()
                .and_then(|t| SystemTime::now().duration_since(t).ok())
                .map(|d| d.as_secs() < 86400)
                .unwrap_or(false);
            if fresh && meta.len() > 1000 {
                if let Ok(bytes) = fs::read(&cache) {
                    if bytes.first() == Some(&b'[') {
                        return Ok(bytes);
                    }
                }
            }
        }
    }
    let tmp = vids.parent().unwrap_or(vids).join("workshop_cache.tmp");
    let st = curl_cmd()
        .args([
            "-H", "Accept: application/json",
            "-H", "Referer: https://www.wallpaperengine.space/es/wallpaper",
            "-H", "Sec-Fetch-Site: same-origin",
            "-H", "Sec-Fetch-Mode: cors",
            "-o",
        ])
        .arg(&tmp)
        .arg("https://www.wallpaperengine.space/catalog-index/cards/es.json")
        .status()
        .map_err(|e| format!("No se pudo ejecutar curl: {e}"))?;
    if !st.success() {
        let _ = fs::remove_file(&tmp);
        return Err("Error al descargar el catálogo de Workshop".into());
    }
    let bytes = fs::read(&tmp).map_err(|e| format!("Error leyendo caché: {e}"))?;
    if bytes.first() != Some(&b'[') {
        let _ = fs::remove_file(&tmp);
        return Err("Respuesta inesperada del catálogo".into());
    }
    let _ = fs::rename(&tmp, &cache);
    Ok(bytes)
}

fn extract_video_url(html: &str) -> Option<String> {
    const PREFIX: &str = "https://media.wallpaperengine.space/";
    let mut rest = html;
    while let Some(i) = rest.find(PREFIX) {
        let sub = &rest[i..];
        let end = sub
            .find(|c: char| c == '"' || c == '\'' || c == '<' || c == '>' || c.is_whitespace())
            .unwrap_or(sub.len());
        let candidate = &sub[..end];
        if (candidate.contains("/wallpapers/") || candidate.contains("/fallback/live-capture/"))
            && (candidate.ends_with(".mp4") || candidate.ends_with(".webm"))
        {
            return Some(candidate.to_string());
        }
        rest = &sub[PREFIX.len()..];
    }
    None
}

fn resolve_video_url(slug: &str) -> Result<String, String> {
    if !valid_slug(slug) {
        return Err("Identificador inválido".into());
    }
    if let Some((_, cached)) = VIDEO_CACHE.lock().unwrap().iter().find(|(k, _)| k == slug) {
        return Ok(cached.clone());
    }
    let url = format!("https://www.wallpaperengine.space/es/wallpaper/{slug}");
    let out = curl_cmd()
        .args([
            "-H", "Accept: text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
            "-H", "Referer: https://www.wallpaperengine.space/es/wallpaper",
            "-H", "Sec-Fetch-Site: same-origin",
            "-H", "Sec-Fetch-Mode: navigate",
        ])
        .arg(&url)
        .output()
        .map_err(|e| format!("No se pudo ejecutar curl: {e}"))?;
    if !out.status.success() {
        return Err("No se pudo obtener la información del fondo".into());
    }
    let html = String::from_utf8_lossy(&out.stdout);
    let found = extract_video_url(&html).ok_or_else(|| "Este fondo no tiene video disponible".to_string())?;
    VIDEO_CACHE.lock().unwrap().push((slug.to_string(), found.clone()));
    Ok(found)
}

fn safe_filename(title: &str, slug: &str, video_url: &str) -> String {
    let ext = if video_url.ends_with(".webm") { "webm" } else { "mp4" };
    let raw = if title.trim().is_empty() { slug } else { title.trim() };
    let mut clean: String = raw
        .chars()
        .map(|c| match c {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    clean = clean.trim_matches(|c| c == '.' || c == ' ' || c == '-').to_string();
    if clean.is_empty() {
        clean = slug.to_string();
    }
    if clean.chars().count() > 80 {
        clean = clean.chars().take(80).collect::<String>().trim().to_string();
    }
    format!("{clean}.{ext}")
}

fn lively_catalog(vids: &Path, refresh: bool) -> Result<Vec<u8>, String> {
    let cache = vids.parent().unwrap_or(vids).join("lively_cache.json");
    if !refresh {
        if let Ok(meta) = fs::metadata(&cache) {
            let fresh = meta
                .modified()
                .ok()
                .and_then(|t| SystemTime::now().duration_since(t).ok())
                .map(|d| d.as_secs() < 86400)
                .unwrap_or(false);
            if fresh && meta.len() > 1000 {
                if let Ok(bytes) = fs::read(&cache) {
                    if bytes.first() == Some(&b'{') {
                        return Ok(bytes);
                    }
                }
            }
        }
    }
    let tmp = vids.parent().unwrap_or(vids).join("lively_cache.tmp");
    let st = curl_cmd()
        .args(["-H", "Accept: application/json", "-o"])
        .arg(&tmp)
        .arg("https://livelywallpaper.app/data/wallpaper-cards.json")
        .status()
        .map_err(|e| format!("No se pudo ejecutar curl: {e}"))?;
    if !st.success() {
        let _ = fs::remove_file(&tmp);
        return Err("Error al descargar el catálogo adicional".into());
    }
    let bytes = fs::read(&tmp).map_err(|e| format!("Error leyendo caché: {e}"))?;
    if bytes.first() != Some(&b'{') {
        let _ = fs::remove_file(&tmp);
        return Err("Respuesta inesperada del catálogo".into());
    }
    let _ = fs::rename(&tmp, &cache);
    Ok(bytes)
}

fn download_direct(vids: &Path, video_url: &str, title: &str, apply: bool) -> Result<String, String> {
    if !video_url.starts_with("https://cdn.livelywallpaper.app/wallpapers/")
        || !(video_url.ends_with(".mp4") || video_url.ends_with(".webm"))
    {
        return Err("Origen de descarga no permitido".into());
    }
    let fname = safe_filename(title, "wallpaper", video_url);
    let dest = vids.join(&fname);
    let part = vids.join(format!("{fname}.part"));
    let st = curl_cmd()
        .args(["-o"])
        .arg(&part)
        .arg(video_url)
        .status()
        .map_err(|e| format!("Error ejecutando descarga: {e}"))?;
    if !st.success() {
        let _ = fs::remove_file(&part);
        return Err("Falló la descarga del video".into());
    }
    let ok_size = fs::metadata(&part).map(|m| m.len() > 1024).unwrap_or(false);
    if !ok_size {
        let _ = fs::remove_file(&part);
        return Err("El archivo descargado está vacío".into());
    }
    if dest.exists() {
        let _ = fs::remove_file(&dest);
    }
    fs::rename(&part, &dest).map_err(|e| format!("Error guardando video: {e}"))?;
    if apply {
        push(format!("set|{fname}"));
    }
    Ok(fname)
}

fn download_workshop(vids: &Path, slug: &str, title: &str, apply: bool) -> Result<String, String> {
    let video_url = resolve_video_url(slug)?;
    let fname = safe_filename(title, slug, &video_url);
    let dest = vids.join(&fname);
    let part = vids.join(format!("{fname}.part"));
    let st = curl_cmd()
        .args(["-H", "Referer: https://www.wallpaperengine.space/", "-o"])
        .arg(&part)
        .arg(&video_url)
        .status()
        .map_err(|e| format!("Error ejecutando descarga: {e}"))?;
    if !st.success() {
        let _ = fs::remove_file(&part);
        return Err("Falló la descarga del video".into());
    }
    let ok_size = fs::metadata(&part).map(|m| m.len() > 1024).unwrap_or(false);
    if !ok_size {
        let _ = fs::remove_file(&part);
        return Err("El archivo descargado está vacío".into());
    }
    if dest.exists() {
        let _ = fs::remove_file(&dest);
    }
    fs::rename(&part, &dest).map_err(|e| format!("Error guardando video: {e}"))?;
    if apply {
        push(format!("set|{fname}"));
    }
    Ok(fname)
}

fn edge() -> String {
    for p in [
        "C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe",
        "C:\\Program Files\\Microsoft\\Edge\\Application\\msedge.exe",
    ] {
        if Path::new(p).exists() {
            return p.to_string();
        }
    }
    "msedge".to_string()
}

pub fn open(vids: PathBuf) {
    if OPEN.swap(true, SeqCst) {
        return;
    }
    let Ok(l) = TcpListener::bind("127.0.0.1:0") else {
        OPEN.store(false, SeqCst);
        return;
    };
    let port = l.local_addr().map(|a| a.port()).unwrap_or(0);
    let _ = l.set_nonblocking(true);
    let prof = vids.parent().unwrap().join("ui_profile");
    let c = Command::new(edge())
        .arg(format!("--app=http://127.0.0.1:{port}/"))
        .arg(format!("--user-data-dir={}", prof.display()))
        .args([
            "--window-size=1120,740", "--no-first-run", "--no-default-browser-check",
            "--disable-extensions", "--disable-sync", "--disable-background-networking",
        ])
        .spawn();
    let Ok(mut c) = c else {
        OPEN.store(false, SeqCst);
        return;
    };
    let pid = c.id();
    thread::spawn(move || unsafe {
        let hinst = GetModuleHandleW(std::ptr::null());
        let ico = LoadIconW(hinst, 1usize as *const u16);
        if !ico.is_null() {
            for _ in 0..25 {
                thread::sleep(Duration::from_millis(120));
                struct FindPid { pid: u32, hwnd: HWND }
                unsafe extern "system" fn cb(h: HWND, lp: LPARAM) -> BOOL {
                    let st = &mut *(lp as *mut FindPid);
                    let mut p = 0u32;
                    GetWindowThreadProcessId(h, &mut p);
                    if p == st.pid && IsWindowVisible(h) != 0 {
                        st.hwnd = h;
                        return 0;
                    }
                    1
                }
                let mut fp = FindPid { pid, hwnd: std::ptr::null_mut() };
                EnumWindows(Some(cb), &mut fp as *mut FindPid as LPARAM);
                let found = fp.hwnd;
                if !found.is_null() {
                    SendMessageW(found, WM_SETICON, 0, ico as isize);
                    SendMessageW(found, WM_SETICON, 1, ico as isize);
                    break;
                }
            }
        }
    });
    // Al cerrar la ventana: Edge termina, el servidor se apaga y no queda nada en memoria
    thread::spawn(move || {
        let _ = c.wait();
        OPEN.store(false, SeqCst);
    });
    thread::spawn(move || {
        while OPEN.load(SeqCst) {
            match l.accept() {
                Ok((s, _)) => {
                    let v = vids.clone();
                    thread::spawn(move || handle(s, v));
                }
                Err(_) => thread::sleep(Duration::from_millis(50)),
            }
        }
    });
}
