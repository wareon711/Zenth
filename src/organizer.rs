use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;
use windows_sys::Win32::System::Registry::{
    RegDeleteTreeW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
};

pub const CATEGORY_FOLDERS: &[&str] = &[
    "Carpetas",
    "Imagenes",
    "Word",
    "PDF",
    "Excel",
    "PowerPoint",
    "Comprimidos",
    "Codigo",
    "Audio",
    "Videos",
    "Instaladores",
    "Bases_De_Datos",
    "Fuentes",
    "Diagramas",
    "Diseno",
    "Maquinas_Virtuales",
    "Seguridad_y_Credenciales",
    "Libros",
    "Subtitulos",
    "Torrents",
    "3D_CAD_Arquitectura",
    "Correos_y_Contactos",
    "Texto_Plano",
    "Mapas",
    "Configuracion",
    "Medicina_Salud",
    "Edicion_Audio_Video",
    "Finanzas_Contabilidad",
    "Juegos_y_ROMs",
    "Ciencia_y_Datos",
    "Sin_Extension",
];

#[derive(Clone)]
pub struct OrgCfg {
    pub clean_empty: bool,
    pub move_dirs: bool,
    pub ignore_links: bool,
    pub fallback_ext: bool,
    pub by_date: bool,
    pub skip_conflict: bool,
    pub custom_rules: String, // "pdf,docx => Escuela; psd,fig => Clientes"
    pub ignore_names: String, // "MiProyecto, importante.pdf"
}

impl Default for OrgCfg {
    fn default() -> Self {
        Self {
            clean_empty: true,
            move_dirs: true,
            ignore_links: true,
            fallback_ext: true,
            by_date: false,
            skip_conflict: false,
            custom_rules: String::new(),
            ignore_names: String::new(),
        }
    }
}

static LAST_UNDO: Mutex<Vec<(PathBuf, PathBuf)>> = Mutex::new(Vec::new());

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn default_folder(kind: &str) -> PathBuf {
    let home = std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\Users\\Public"));
    match kind {
        "desktop" => home.join("Desktop"),
        "documents" => home.join("Documents"),
        "downloads" | "" => home.join("Downloads"),
        custom => PathBuf::from(custom),
    }
}

fn is_temp_ext(e: &str) -> bool {
    matches!(e, "crdownload" | "part" | "tmp" | "download" | "opdownload" | "partial")
}

fn is_link_ext(e: &str) -> bool {
    matches!(e, "lnk" | "url" | "webloc")
}

fn parse_custom_rules(raw: &str) -> Vec<(Vec<String>, String)> {
    let mut out = Vec::new();
    for line in raw.split([';', '\n']) {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        let pair = l.split_once("=>").or_else(|| l.split_once('=')).or_else(|| l.split_once(':'));
        if let Some((exts, folder)) = pair {
            let f = sanitize_folder_name(folder);
            if f.is_empty() {
                continue;
            }
            let list: Vec<String> = exts
                .split(',')
                .map(|x| x.trim().trim_start_matches('.').to_lowercase())
                .filter(|x| !x.is_empty())
                .collect();
            if !list.is_empty() {
                out.push((list, f));
            }
        }
    }
    out
}

fn parse_ignore_names(raw: &str) -> Vec<String> {
    raw.split([',', ';', '\n'])
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect()
}

fn sanitize_folder_name(raw: &str) -> String {
    let raw = raw.trim();
    if raw
        .split(['\\', '/'])
        .any(|part| part == ".." || part == ".")
    {
        return String::new();
    }
    let name = raw
        .trim_matches(['\\', '/'])
        .replace([':', '*', '?', '"', '<', '>', '|', '\\', '/'], "_")
        .replace(['\r', '\n'], " ");
    let name = name.trim().trim_end_matches('.');
    if name.is_empty()
        || name == "."
        || name == ".."
        || name.contains("..\\")
        || name.contains("../")
    {
        return String::new();
    }
    name.chars().filter(|c| *c != '\0').take(120).collect()
}

fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let mut dp = vec![vec![false; t.len() + 1]; p.len() + 1];
    dp[0][0] = true;
    for i in 1..=p.len() {
        if p[i - 1] == '*' {
            dp[i][0] = dp[i - 1][0];
        }
        for j in 1..=t.len() {
            dp[i][j] = if p[i - 1] == '*' {
                dp[i - 1][j] || dp[i][j - 1]
            } else {
                (p[i - 1] == '?' || p[i - 1] == t[j - 1]) && dp[i - 1][j - 1]
            };
        }
    }
    dp[p.len()][t.len()]
}

fn matches_ignored(name: &str, ignored: &[String]) -> bool {
    let name = name.to_lowercase();
    ignored.iter().any(|pattern| wildcard_match(pattern, &name))
}

fn copy_dir_recursive(from: &Path, to: &Path) -> std::io::Result<u64> {
    fs::create_dir_all(to)?;
    let mut copied = 0;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copied += copy_dir_recursive(&entry.path(), &dest)?;
        } else {
            copied += fs::copy(entry.path(), dest)?;
        }
    }
    Ok(copied)
}

fn move_path(from: &Path, to: &Path) -> std::io::Result<u64> {
    if fs::rename(from, to).is_ok() {
        return match fs::metadata(to) {
            Ok(meta) => Ok(meta.len()),
            Err(_) => Ok(0),
        };
    }

    if let Ok(meta) = fs::metadata(from) {
        if meta.is_dir() {
            let copied = copy_dir_recursive(from, to)?;
            fs::remove_dir_all(from)?;
            return Ok(copied);
        }
        let copied = fs::copy(from, to)?;
        fs::remove_file(from)?;
        return Ok(copied);
    }
    Err(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "Origen no encontrado",
    ))
}

fn classify_ext(e: &str) -> Option<&'static str> {
    Some(match e {
        // Documentos
        "pdf" | "xps" | "oxps" => "PDF",
        "doc" | "docx" | "docm" | "dot" | "dotx" | "rtf" | "odt" | "wps" | "pages" | "abw" | "tex" | "bib" => "Word",
        "xls" | "xlsx" | "xlsm" | "xlsb" | "ods" | "csv" | "tsv" | "numbers" => "Excel",
        "ppt" | "pptx" | "pptm" | "pps" | "ppsx" | "odp" | "key" => "PowerPoint",
        // Multimedia
        "jpg" | "jpeg" | "jpe" | "png" | "gif" | "bmp" | "tiff" | "tif" | "webp" | "avif"
        | "heic" | "heif" | "jxl" | "raw" | "cr2" | "cr3" | "nef" | "arw" | "dng" | "orf"
        | "rw2" | "svg" | "ico" | "icns" | "cur" | "tga" | "dds" | "exr" | "hdr" | "pcx" => "Imagenes",
        "mp3" | "wav" | "flac" | "ogg" | "oga" | "opus" | "m4a" | "m4b" | "m4r" | "aac" | "wma"
        | "aiff" | "aif" | "alac" | "amr" | "ape" | "ac3" | "dts" | "midi" | "mid" | "sf2" => "Audio",
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "flv" | "webm" | "m4v" | "3gp" | "3g2" | "mpeg"
        | "mpg" | "m2ts" | "mts" | "vob" | "ogv" | "rmvb" | "asf" | "f4v" => "Videos",
        // 3D / CAD / Arquitectura
        "dwg" | "dxf" | "dwf" | "rvt" | "rfa" | "skp" | "ifc" | "obj" | "fbx" | "stl" | "blend"
        | "3ds" | "max" | "c4d" | "ma" | "mb" | "dae" | "ply" | "step" | "stp" | "igs" | "iges"
        | "gtf" | "gltf" | "glb" | "usdz" | "usd" | "3mf" | "gcode" | "sldprt" | "sldasm" => "3D_CAD_Arquitectura",
        // Diseño gráfico / UX
        "psd" | "psb" | "ai" | "eps" | "indd" | "idml" | "cdr" | "sketch" | "xd" | "fig"
        | "afdesign" | "afphoto" | "afpub" | "clip" | "kra" | "xcf" | "sai" | "sai2" | "procreate" => "Diseno",
        // Edición Audio / Video
        "aep" | "aet" | "prproj" | "drp" | "vpj" | "veg" | "kdenlive" | "mlt" | "als" | "flp"
        | "cpr" | "ptx" | "logic" | "logicx" | "rpp" | "band" | "vst" | "vst3" | "aup3" => "Edicion_Audio_Video",
        // Medicina / Salud
        "dcm" | "dicom" | "nii" | "niigz" | "mha" | "mhd" | "nrrd" | "hl7" | "edf" => "Medicina_Salud",
        // Finanzas / Contabilidad
        "qbw" | "qbb" | "qbo" | "ofx" | "qfx" | "kmy" | "gnucash" | "iif" | "mt940" => "Finanzas_Contabilidad",
        // Ciencia / Datos / Estadística
        "ipynb" | "parquet" | "feather" | "hdf5" | "h5" | "nc" | "mat" | "sav" | "dta" | "sas"
        | "rds" | "rdata" | "fits" | "ris" | "enw" => "Ciencia_y_Datos",
        // Código y programación
        "py" | "pyw" | "java" | "jar" | "class" | "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx"
        | "html" | "htm" | "css" | "scss" | "sass" | "less" | "cpp" | "cc" | "cxx" | "c" | "cs"
        | "sql" | "php" | "rb" | "go" | "rs" | "swift" | "kt" | "kts" | "dart" | "json" | "jsonc"
        | "xml" | "yaml" | "yml" | "sh" | "bash" | "zsh" | "bat" | "cmd" | "ps1" | "md" | "mdx"
        | "m" | "h" | "hpp" | "r" | "lua" | "pl" | "scala" | "groovy" | "vue" | "svelte" | "astro"
        | "zig" | "nim" | "ex" | "exs" | "erl" | "hs" | "ml" | "clj" | "wasm" | "graphql"
        | "proto" | "dockerfile" | "makefile" | "cmake" => "Codigo",
        // Comprimidos
        "zip" | "rar" | "rar5" | "7z" | "tar" | "gz" | "tgz" | "bz2" | "tbz2" | "xz" | "txz"
        | "zst" | "lz4" | "lzma" | "cab" | "z" | "iso" | "img" | "dmg" | "wim" | "esd" => "Comprimidos",
        // Instaladores y ejecutables
        "exe" | "msi" | "msix" | "msixbundle" | "appx" | "appxbundle" | "apk" | "xapk" | "apkm"
        | "aab" | "ipa" | "pkg" | "deb" | "rpm" | "appimage" | "flatpak" | "snap" | "vsix"
        | "crx" | "xpi" => "Instaladores",
        // Bases de datos y backups
        "bak" | "dump" | "db" | "sqlite" | "sqlite3" | "db3" | "mdf" | "ldf" | "accdb" | "mdb"
        | "backup" | "ibd" | "frm" => "Bases_De_Datos",
        // Fuentes
        "ttf" | "otf" | "woff" | "woff2" | "eot" | "fon" | "fnt" | "pfb" | "pfm" => "Fuentes",
        // Diagramas
        "drawio" | "bpm" | "bpmn" | "mdj" | "vsdx" | "vsd" | "mermaid" | "mmd" | "puml" | "erd"
        | "dia" | "xmind" | "mm" => "Diagramas",
        // Máquinas virtuales
        "ova" | "ovf" | "vdi" | "vmdk" | "vbox" | "qcow2" | "vhd" | "vhdx" | "vmx" => "Maquinas_Virtuales",
        // Seguridad y credenciales
        "pem" | "pub" | "crt" | "cer" | "der" | "env" | "keystore" | "jks" | "p12" | "pfx"
        | "p7b" | "seb" | "gpg" | "pgp" | "asc" | "kdbx" | "ovpn" | "ppk" => "Seguridad_y_Credenciales",
        // Libros y cómics
        "epub" | "mobi" | "azw" | "azw3" | "fb2" | "djvu" | "cbz" | "cbr" | "cb7" | "lit" => "Libros",
        // Subtítulos
        "srt" | "sub" | "ass" | "ssa" | "vtt" | "idx" | "sbv" => "Subtitulos",
        // Torrents
        "torrent" | "magnet" => "Torrents",
        // Correos y contactos
        "eml" | "msg" | "vcf" | "vcard" | "ics" | "ical" | "mbox" | "pst" | "ost" => "Correos_y_Contactos",
        // Texto plano
        "txt" | "log" | "nfo" | "readme" | "rst" | "org" => "Texto_Plano",
        // Mapas / GIS
        "kml" | "kmz" | "gpx" | "geojson" | "shp" | "shx" | "dbf" | "gpkg" | "mbtiles" => "Mapas",
        // Configuración
        "reg" | "ini" | "cfg" | "conf" | "config" | "properties" | "gradle" | "toml" | "inf"
        | "plist" | "lock" => "Configuracion",
        // Juegos y ROMs
        "rom" | "nes" | "snes" | "sfc" | "gba" | "gbc" | "gb" | "nds" | "3dsx" | "cia" | "nsp"
        | "xci" | "xap" | "wbfs" | "rvz" | "chd" | "cso" | "pbp" | "vpk" | "mcpack" | "mcworld"
        | "mcaddon" | "pak" | "wad" => "Juegos_y_ROMs",
        _ => return None,
    })
}

fn year_month_of(path: &Path) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    let secs = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    // Conversión exacta de días desde 1970-01-01 (algoritmo civil de Howard Hinnant)
    let z = (secs / 86400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let yr = if m <= 2 { y + 1 } else { y };
    Some(format!("{yr:04}-{m:02}"))
}

fn unique_dest(dir: &Path, name: &str) -> PathBuf {
    let cand = dir.join(name);
    if !cand.exists() {
        return cand;
    }
    let p = Path::new(name);
    let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or(name);
    let ext = p.extension().and_then(|s| s.to_str());
    for i in 1..10_000 {
        let next = match ext {
            Some(e) if !e.is_empty() => format!("{stem}_{i}.{e}"),
            _ => format!("{stem}_{i}"),
        };
        let c = dir.join(next);
        if !c.exists() {
            return c;
        }
    }
    cand
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', " ").replace('\r', "")
}

/// Ejecuta el organizador (o simula si `dry_run == true`) y devuelve un JSON con el resumen
pub fn run(target: &Path, cfg: &OrgCfg, dry_run: bool) -> String {
    if !target.exists() || !target.is_dir() {
        return format!(
            "{{\"ok\":false,\"error\":\"La carpeta no existe: {}\"}}",
            esc(&target.to_string_lossy())
        );
    }

    let Ok(rd) = fs::read_dir(target) else {
        return "{\"ok\":false,\"error\":\"No se pudo leer la carpeta\"}".to_string();
    };

    let custom_rules = parse_custom_rules(&cfg.custom_rules);
    let ignored = parse_ignore_names(&cfg.ignore_names);
    let mut custom_folder_names: Vec<String> = custom_rules.iter().map(|(_, f)| f.clone()).collect();
    custom_folder_names.sort();
    custom_folder_names.dedup();

    let mut moved: usize = 0;
    let mut dirs_moved: usize = 0;
    let mut empty_removed: usize = 0;
    let mut skipped: usize = 0;
    let mut moved_bytes: u64 = 0;
    let mut log_items: Vec<String> = Vec::new();
    let mut undo_batch: Vec<(PathBuf, PathBuf)> = Vec::new();

    for entry in rd.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name.eq_ignore_ascii_case("desktop.ini") {
            continue;
        }
        let name_low = name.to_lowercase();
        if matches_ignored(&name_low, &ignored) {
            skipped += 1;
            continue;
        }

        if path.is_dir() {
            if cfg.clean_empty {
                if let Ok(mut it) = fs::read_dir(&path) {
                    if it.next().is_none() {
                        if !dry_run {
                            let _ = fs::remove_dir(&path);
                        }
                        empty_removed += 1;
                        if log_items.len() < 50 {
                            log_items.push(format!("Carpeta vacía eliminada: {name}"));
                        }
                        continue;
                    }
                }
            }
            let is_master = CATEGORY_FOLDERS.iter().any(|c| c.eq_ignore_ascii_case(&name))
                || custom_folder_names.iter().any(|c| c.eq_ignore_ascii_case(&name));
            if cfg.move_dirs && !is_master {
                let dest_dir = target.join("Carpetas");
                let dest = if cfg.skip_conflict && dest_dir.join(&name).exists() {
                    skipped += 1;
                    continue;
                } else {
                    unique_dest(&dest_dir, &name)
                };
                if !dry_run {
                    let _ = fs::create_dir_all(&dest_dir);
                    if let Ok(bytes) = move_path(&path, &dest) {
                        undo_batch.push((dest.clone(), path.clone()));
                        dirs_moved += 1;
                        moved_bytes = moved_bytes.saturating_add(bytes);
                    }
                } else {
                    dirs_moved += 1;
                    moved_bytes = moved_bytes.saturating_add(
                        fs::read_dir(&path)
                            .ok()
                            .into_iter()
                            .flat_map(|rd| rd.flatten())
                            .filter_map(|e| e.metadata().ok().map(|m| m.len()))
                            .sum(),
                    );
                }
                if log_items.len() < 50 {
                    log_items.push(format!("{name}/ → Carpetas/"));
                }
            }
            continue;
        }

        let ext_s = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        if is_temp_ext(&ext_s) {
            skipped += 1;
            continue;
        }
        if cfg.ignore_links && is_link_ext(&ext_s) {
            skipped += 1;
            continue;
        }

        // Prioridad 1: Reglas personalizadas del usuario
        let mut cat: Option<String> = None;
        for (exts, folder) in &custom_rules {
            if exts.iter().any(|e| e == &ext_s) {
                cat = Some(folder.clone());
                break;
            }
        }
        // Prioridad 2: 31 categorías universales
        if cat.is_none() {
            if ext_s.is_empty() {
                if cfg.fallback_ext {
                    cat = Some("Sin_Extension".to_string());
                }
            } else if let Some(c) = classify_ext(&ext_s) {
                cat = Some(c.to_string());
            } else if cfg.fallback_ext {
                cat = Some(ext_s.to_uppercase());
            }
        }

        let Some(cat_name) = cat else {
            skipped += 1;
            continue;
        };

        let mut dest_dir = target.join(&cat_name);
        let mut display_cat = cat_name;
        if cfg.by_date {
            if let Some(ym) = year_month_of(&path) {
                dest_dir = dest_dir.join(&ym);
                display_cat = format!("{display_cat}/{ym}");
            }
        }

        if cfg.skip_conflict && dest_dir.join(&name).exists() {
            skipped += 1;
            continue;
        }
        let dest = unique_dest(&dest_dir, &name);
        if !dry_run {
            let _ = fs::create_dir_all(&dest_dir);
            match move_path(&path, &dest) {
                Ok(bytes) => {
                    undo_batch.push((dest.clone(), path.clone()));
                    moved += 1;
                    moved_bytes = moved_bytes.saturating_add(bytes);
                }
                Err(_) => skipped += 1,
            }
        } else {
            moved += 1;
            moved_bytes = moved_bytes.saturating_add(
                fs::metadata(&path).map(|m| m.len()).unwrap_or(0),
            );
        }
        if log_items.len() < 50 {
            log_items.push(format!("{name} → {display_cat}/"));
        }
    }

    if !dry_run && !undo_batch.is_empty() {
        if let Ok(mut g) = LAST_UNDO.lock() {
            *g = undo_batch;
        }
    }

    let can_undo = LAST_UNDO.lock().map(|g| !g.is_empty()).unwrap_or(false);
    let items_j = log_items
        .iter()
        .map(|s| format!("\"{}\"", esc(s)))
        .collect::<Vec<_>>()
        .join(",");

    format!(
        "{{\"ok\":true,\"dry\":{},\"target\":\"{}\",\"moved\":{},\"dirs\":{},\"empty\":{},\"skipped\":{},\"bytes\":{},\"can_undo\":{},\"items\":[{}]}}",
        dry_run,
        esc(&target.to_string_lossy()),
        moved,
        dirs_moved,
        empty_removed,
        skipped,
        moved_bytes,
        can_undo,
        items_j
    )
}

pub fn undo() -> String {
    let batch = match LAST_UNDO.lock() {
        Ok(mut g) => std::mem::take(&mut *g),
        Err(_) => Vec::new(),
    };
    if batch.is_empty() {
        return "{\"ok\":false,\"error\":\"No hay nada para deshacer\"}".to_string();
    }
    let mut restored = 0usize;
    for (cur, orig) in batch.into_iter().rev() {
        if cur.exists() {
            if let Some(p) = orig.parent() {
                let _ = fs::create_dir_all(p);
            }
            if fs::rename(&cur, &orig).is_ok() {
                restored += 1;
            }
        }
    }
    format!("{{\"ok\":true,\"restored\":{restored}}}")
}

/// Registra o elimina "Organizar archivos con Aura" en el menú contextual de carpetas de Windows
pub unsafe fn set_context_menu(enable: bool) {
    let keys = [
        "Software\\Classes\\Directory\\shell\\AuraOrganize",
        "Software\\Classes\\Directory\\Background\\shell\\AuraOrganize",
    ];
    // Limpiar clave antigua si existía
    for old in [
        "Software\\Classes\\Directory\\shell\\FondoOrganize",
        "Software\\Classes\\Directory\\Background\\shell\\FondoOrganize",
    ] {
        RegDeleteTreeW(HKEY_CURRENT_USER, w(old).as_ptr());
    }
    if !enable {
        for k in keys {
            RegDeleteTreeW(HKEY_CURRENT_USER, w(k).as_ptr());
        }
        return;
    }
    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    if exe.is_empty() {
        return;
    }
    let label = w("Organizar archivos con Zenth");
    let icon = w("shell32.dll,3");
    let cmd = w(&format!("\"{exe}\" --organize \"%V\""));
    for k in keys {
        let kw = w(k);
        let cw = w(&format!("{k}\\command"));
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            kw.as_ptr(),
            std::ptr::null(),
            REG_SZ,
            label.as_ptr() as *const _,
            (label.len() * 2) as u32,
        );
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            kw.as_ptr(),
            w("Icon").as_ptr(),
            REG_SZ,
            icon.as_ptr() as *const _,
            (icon.len() * 2) as u32,
        );
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            cw.as_ptr(),
            std::ptr::null(),
            REG_SZ,
            cmd.as_ptr() as *const _,
            (cmd.len() * 2) as u32,
        );
    }
}

/// Limpia archivos temporales de %TEMP% y devuelve los MB liberados y archivos eliminados
pub fn clean_temp() -> String {
    let temp = std::env::temp_dir();
    let mut freed: u64 = 0;
    let mut count: usize = 0;
    if let Ok(rd) = fs::read_dir(&temp) {
        for e in rd.flatten() {
            let p = e.path();
            if let Ok(m) = e.metadata() {
                if m.is_file() {
                    let sz = m.len();
                    if fs::remove_file(&p).is_ok() {
                        freed += sz;
                        count += 1;
                    }
                } else if m.is_dir() {
                    if fs::remove_dir_all(&p).is_ok() {
                        count += 1;
                    }
                }
            }
        }
    }
    let mb = freed as f64 / (1024.0 * 1024.0);
    format!("{{\"ok\":true,\"count\":{count},\"mb\":{mb:.1}}}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_rules_parse_extensions_and_folder_names() {
        let rules = parse_custom_rules("pdf,docx => Escuela; psd = Clientes");
        assert_eq!(rules.len(), 2);
        assert_eq!(rules[0].0, vec!["pdf", "docx"]);
        assert_eq!(rules[0].1, "Escuela");
        assert_eq!(rules[1].1, "Clientes");
    }

    #[test]
    fn ignore_names_are_normalized() {
        let ignored = parse_ignore_names(" MiProyecto, importante.pdf ; datos ");
        assert_eq!(
            ignored,
            vec!["miproyecto".to_string(), "importante.pdf".to_string(), "datos".to_string()]
        );
    }

    #[test]
    fn common_extensions_are_classified() {
        assert_eq!(classify_ext("pdf"), Some("PDF"));
        assert_eq!(classify_ext("png"), Some("Imagenes"));
        assert_eq!(classify_ext("rs"), Some("Codigo"));
        assert_eq!(classify_ext("unknown"), None);
    }

    #[test]
    fn temporary_and_link_extensions_are_detected() {
        assert!(is_temp_ext("crdownload"));
        assert!(is_temp_ext("part"));
        assert!(is_link_ext("lnk"));
        assert!(!is_link_ext("pdf"));
    }

    #[test]
    fn custom_folder_names_are_sanitized() {
        assert_eq!(sanitize_folder_name("../../Secret"), "");
        assert_eq!(sanitize_folder_name(" Clientes / 2026 "), "Clientes _ 2026");
        assert_eq!(sanitize_folder_name(""), "");
    }

    #[test]
    fn ignored_names_support_wildcards() {
        assert!(matches_ignored("proyecto-final.pdf", &parse_ignore_names("*.pdf")));
        assert!(matches_ignored("miproyecto", &parse_ignore_names("mi*")));
        assert!(!matches_ignored("foto.jpg", &parse_ignore_names("*.pdf")));
    }

    #[test]
    fn full_lifecycle_dry_run_execute_conflict_and_undo() {
        let tmp = std::env::temp_dir().join(format!("zenth_org_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).unwrap();

        fs::write(tmp.join("tarea.pdf"), b"pdf1").unwrap();
        fs::write(tmp.join("render.blend"), b"3d").unwrap();
        fs::write(tmp.join("cancion.flac"), b"audio").unwrap();
        fs::write(tmp.join("codigo.rs"), b"fn main(){}").unwrap();
        fs::write(tmp.join("raro.zenthcustom"), b"custom").unwrap();
        fs::write(tmp.join("protegido.txt"), b"keep").unwrap();
        fs::write(tmp.join("descarga.crdownload"), b"in_progress").unwrap();
        fs::create_dir_all(tmp.join("Vacia")).unwrap();

        let cfg = OrgCfg {
            clean_empty: true,
            move_dirs: false,
            ignore_links: true,
            fallback_ext: true,
            by_date: false,
            skip_conflict: false,
            custom_rules: "pdf => Escuela".into(),
            ignore_names: "protegido.txt".into(),
        };

        // 1) Dry run no debe mover nada en disco
        let dry_json = run(&tmp, &cfg, true);
        assert!(dry_json.contains("\"dry\":true"));
        assert!(tmp.join("tarea.pdf").exists());
        assert!(tmp.join("Vacia").exists());

        // 2) Ejecución real mueve cada archivo a su categoría y borra carpeta vacía
        let real_json = run(&tmp, &cfg, false);
        assert!(real_json.contains("\"ok\":true"));
        assert!(tmp.join("Escuela").join("tarea.pdf").exists());
        assert!(!tmp.join("Vacia").exists());
        // Archivos protegidos y descargas en curso nunca se tocan
        assert!(tmp.join("protegido.txt").exists());
        assert!(tmp.join("descarga.crdownload").exists());

        // 3) Conflicto de nombre: renombra automáticamente a tarea_1.pdf
        fs::write(tmp.join("tarea.pdf"), b"pdf2").unwrap();
        let _ = run(&tmp, &cfg, false);
        assert!(tmp.join("Escuela").join("tarea_1.pdf").exists());

        // 4) Undo restaura la última tanda
        let undo_json = undo();
        assert!(undo_json.contains("\"ok\":true"));
        assert!(tmp.join("tarea.pdf").exists());

        let _ = fs::remove_dir_all(&tmp);
    }
}
