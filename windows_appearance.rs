use std::fs;
use std::mem::size_of;
use std::path::PathBuf;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::LPARAM;
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD,
    RRF_RT_REG_DWORD,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE,
};

const KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize";
const VALUES: [&str; 3] = [
    "AppsUseLightTheme",
    "SystemUsesLightTheme",
    "EnableTransparency",
];
const DWM_KEY: &str = "Software\\Microsoft\\Windows\\DWM";
const EXPLORER_ACCENT_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent";
const ACCENT_VALUES: [(&str, &str); 4] = [
    (DWM_KEY, "ColorizationColor"),
    (DWM_KEY, "ColorPrevalence"),
    (EXPLORER_ACCENT_KEY, "AccentColorMenu"),
    (EXPLORER_ACCENT_KEY, "StartColorMenu"),
];
const ACCENT_BACKUP_NAMES: [&str; 4] = [
    "DwmColorizationColor",
    "DwmColorPrevalence",
    "AccentColorMenu",
    "StartColorMenu",
];

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn backup_path() -> Result<PathBuf, String> {
    std::env::current_exe()
        .map_err(|e| format!("No se pudo localizar Zenth: {e}"))?
        .parent()
        .map(|dir| dir.join("windows_appearance_backup.txt"))
        .ok_or_else(|| "No se pudo localizar la carpeta de Zenth".to_string())
}

fn accent_backup_path() -> Result<PathBuf, String> {
    std::env::current_exe()
        .map_err(|e| format!("No se pudo localizar Zenth: {e}"))?
        .parent()
        .map(|dir| dir.join("windows_accent_backup.txt"))
        .ok_or_else(|| "No se pudo localizar la carpeta de Zenth".to_string())
}

fn read_value(name: &str) -> Result<Option<u32>, String> {
    let key = w(KEY);
    let name = w(name);
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            &mut value as *mut u32 as *mut _,
            &mut size,
        )
    };
    match result {
        0 => Ok(Some(value)),
        2 => Ok(None),
        code => Err(format!(
            "No se pudo leer la configuración de Windows (código {code})"
        )),
    }
}

fn read_registry_value(key: &str, name: &str) -> Result<Option<u32>, String> {
    let key = w(key);
    let name = w(name);
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            &mut value as *mut u32 as *mut _,
            &mut size,
        )
    };
    match result {
        0 => Ok(Some(value)),
        2 => Ok(None),
        code => Err(format!(
            "No se pudo leer el color de Windows (código {code})"
        )),
    }
}

fn write_value(name: &str, value: Option<u32>) -> Result<(), String> {
    let key = w(KEY);
    let name_w = w(name);
    let result = unsafe {
        match value {
            Some(value) => RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name_w.as_ptr(),
                REG_DWORD,
                &value as *const u32 as *const _,
                size_of::<u32>() as u32,
            ),
            None => RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name_w.as_ptr()),
        }
    };
    if result == 0 || (value.is_none() && result == 2) {
        Ok(())
    } else {
        Err(format!(
            "No se pudo cambiar la configuración de Windows (código {result})"
        ))
    }
}

fn write_registry_value(key: &str, name: &str, value: Option<u32>) -> Result<(), String> {
    let key = w(key);
    let name = w(name);
    let result = unsafe {
        match value {
            Some(value) => RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_DWORD,
                &value as *const u32 as *const _,
                size_of::<u32>() as u32,
            ),
            None => RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()),
        }
    };
    if result == 0 || (value.is_none() && result == 2) {
        Ok(())
    } else {
        Err(format!(
            "No se pudo cambiar el color de Windows (código {result})"
        ))
    }
}

fn save_backup(path: &PathBuf) -> Result<(), String> {
    let values = VALUES
        .iter()
        .map(|name| {
            read_value(name).map(|value| {
                format!(
                    "{name}={}",
                    value
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "missing".into())
                )
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let temp = path.with_extension("tmp");
    fs::write(&temp, values.join("\n"))
        .map_err(|e| format!("No se pudo guardar la copia reversible: {e}"))?;
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!("No se pudo guardar la copia reversible: {error}"));
    }
    Ok(())
}

fn load_backup(path: &PathBuf) -> Result<[Option<Option<u32>>; 3], String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("No se pudo leer la copia de configuración: {e}"))?;
    let mut result = [None, None, None];
    for (index, key) in VALUES.iter().enumerate() {
        let value = text
            .lines()
            .find_map(|line| line.strip_prefix(&format!("{key}=")))
            .ok_or_else(|| "La copia de configuración está incompleta".to_string())?;
        result[index] = Some(if value == "missing" {
            None
        } else {
            Some(
                value
                    .parse::<u32>()
                    .map_err(|_| "La copia de configuración no es válida".to_string())?,
            )
        });
    }
    Ok(result)
}

fn save_accent_backup(path: &PathBuf) -> Result<(), String> {
    let values = ACCENT_VALUES
        .iter()
        .enumerate()
        .map(|(index, (key, name))| {
            read_registry_value(key, name).map(|value| {
                format!(
                    "{}={}",
                    ACCENT_BACKUP_NAMES[index],
                    value
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "missing".into())
                )
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let temp = path.with_extension("tmp");
    fs::write(&temp, values.join("\n"))
        .map_err(|e| format!("No se pudo guardar la copia del color: {e}"))?;
    if let Err(error) = fs::rename(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(format!("No se pudo guardar la copia del color: {error}"));
    }
    Ok(())
}

fn load_accent_backup(path: &PathBuf) -> Result<[Option<Option<u32>>; 4], String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("No se pudo leer la copia del color: {e}"))?;
    let mut result = [None; 4];
    for (index, value) in result.iter_mut().enumerate() {
        let raw = text
            .lines()
            .find_map(|line| line.strip_prefix(&format!("{}=", ACCENT_BACKUP_NAMES[index])))
            .ok_or_else(|| "La copia del color está incompleta".to_string())?;
        *value = Some(if raw == "missing" {
            None
        } else {
            Some(
                raw.parse::<u32>()
                    .map_err(|_| "La copia del color no es válida".to_string())?,
            )
        });
    }
    Ok(result)
}

fn notify_windows() {
    let setting = w("ImmersiveColorSet");
    let mut result = 0usize;
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            setting.as_ptr() as LPARAM,
            SMTO_ABORTIFHUNG,
            1000,
            &mut result,
        );
    }
}

fn parse_setting(value: &str) -> Result<Option<u32>, String> {
    match value {
        "keep" => Ok(None),
        "light" | "on" => Ok(Some(1)),
        "dark" | "off" => Ok(Some(0)),
        _ => Err("Opción de apariencia desconocida".into()),
    }
}

fn parse_accent(value: &str) -> Result<Option<u32>, String> {
    if value == "keep" {
        return Ok(None);
    }
    let hex = value.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err("El color de acento debe tener el formato #RRGGBB".into());
    }
    u32::from_str_radix(hex, 16)
        .map(Some)
        .map_err(|_| "El color de acento no es válido".into())
}

fn apply_accent(rgb: u32) -> Result<(), String> {
    let backup = accent_backup_path()?;
    if !backup.exists() {
        save_accent_backup(&backup)?;
    }
    let before = ACCENT_VALUES
        .iter()
        .map(|(key, name)| read_registry_value(key, name))
        .collect::<Result<Vec<_>, _>>()?;
    let values = [
        Some(0xC400_0000 | rgb),
        Some(1),
        Some(0xFF00_0000 | rgb),
        Some(0xFF00_0000 | rgb),
    ];
    let mut changed = Vec::new();
    for (index, value) in values.iter().enumerate() {
        let (key, name) = ACCENT_VALUES[index];
        if let Err(error) = write_registry_value(key, name, *value) {
            let rollback_errors: Vec<String> = changed
                .iter()
                .rev()
                .filter_map(|&i| {
                    let (key, name) = ACCENT_VALUES[i];
                    write_registry_value(key, name, before[i]).err()
                })
                .collect();
            return if rollback_errors.is_empty() {
                Err(error)
            } else {
                Err(format!(
                    "{error}; además falló la reversión: {}",
                    rollback_errors.join("; ")
                ))
            };
        }
        changed.push(index);
    }
    Ok(())
}

fn restore_accent(path: &PathBuf) -> Result<(), String> {
    let backup = load_accent_backup(path)?;
    for (index, value) in backup.iter().enumerate() {
        let (key, name) = ACCENT_VALUES[index];
        write_registry_value(key, name, value.unwrap())?;
    }
    fs::remove_file(path)
        .map_err(|e| format!("El color se restauró, pero no se pudo quitar la copia: {e}"))?;
    Ok(())
}

pub fn apply(system: &str, apps: &str, transparency: &str, accent: &str) -> Result<String, String> {
    let changes = [
        parse_setting(apps)?,
        parse_setting(system)?,
        parse_setting(transparency)?,
    ];
    let accent = parse_accent(accent)?;
    if changes.iter().all(Option::is_none) && accent.is_none() {
        return status_json();
    }

    if changes.iter().any(Option::is_some) {
        let path = backup_path()?;
        if !path.exists() {
            save_backup(&path)?;
        }
    }
    let before = [
        read_value(VALUES[0])?,
        read_value(VALUES[1])?,
        read_value(VALUES[2])?,
    ];
    let mut changed = Vec::new();
    for (index, value) in changes.iter().enumerate() {
        if let Some(value) = value {
            if let Err(error) = write_value(VALUES[index], Some(*value)) {
                let rollback_errors: Vec<String> = changed
                    .iter()
                    .rev()
                    .filter_map(|&i| write_value(VALUES[i], before[i]).err())
                    .collect();
                return if rollback_errors.is_empty() {
                    Err(error)
                } else {
                    Err(format!(
                        "{error}; además falló la reversión: {}",
                        rollback_errors.join("; ")
                    ))
                };
            }
            changed.push(index);
        }
    }
    if let Some(rgb) = accent {
        if let Err(error) = apply_accent(rgb) {
            let rollback_errors: Vec<String> = changed
                .iter()
                .rev()
                .filter_map(|&i| write_value(VALUES[i], before[i]).err())
                .collect();
            return if rollback_errors.is_empty() {
                Err(error)
            } else {
                Err(format!(
                    "{error}; además falló la reversión: {}",
                    rollback_errors.join("; ")
                ))
            };
        }
    }
    notify_windows();
    status_json()
}

pub fn restore() -> Result<String, String> {
    let path = backup_path()?;
    let accent_path = accent_backup_path()?;
    if !path.exists() && !accent_path.exists() {
        return Err("No hay una copia de apariencia para restaurar".into());
    }
    if path.exists() {
        let backup = load_backup(&path)?;
        for (index, value) in backup.iter().enumerate() {
            write_value(VALUES[index], value.unwrap())?;
        }
        fs::remove_file(&path).map_err(|e| {
            format!("La configuración se restauró, pero no se pudo quitar la copia: {e}")
        })?;
    }
    if accent_path.exists() {
        restore_accent(&accent_path)?;
    }
    notify_windows();
    status_json()
}

pub fn status_json() -> Result<String, String> {
    let apps_light = read_value(VALUES[0])?.unwrap_or(1) != 0;
    let system_light = read_value(VALUES[1])?.unwrap_or(1) != 0;
    let transparency = read_value(VALUES[2])?.unwrap_or(1) != 0;
    let accent = read_registry_value(ACCENT_VALUES[2].0, ACCENT_VALUES[2].1)?
        .unwrap_or(0xFF00_78D7)
        & 0x00FF_FFFF;
    let has_backup = backup_path()?.exists() || accent_backup_path()?.exists();
    Ok(format!(
        "{{\"ok\":true,\"apps_light\":{apps_light},\"system_light\":{system_light},\"transparency\":{transparency},\"accent\":\"#{accent:06x}\",\"has_backup\":{has_backup}}}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appearance_values_are_validated_and_mapped() {
        assert_eq!(parse_setting("keep").unwrap(), None);
        assert_eq!(parse_setting("light").unwrap(), Some(1));
        assert_eq!(parse_setting("dark").unwrap(), Some(0));
        assert_eq!(parse_setting("on").unwrap(), Some(1));
        assert_eq!(parse_setting("off").unwrap(), Some(0));
        assert!(parse_setting("unexpected").is_err());
    }

    #[test]
    fn accent_values_require_six_hex_digits() {
        assert_eq!(parse_accent("#38bdf8").unwrap(), Some(0x38bdf8));
        assert_eq!(parse_accent("keep").unwrap(), None);
        assert!(parse_accent("#fff").is_err());
        assert!(parse_accent("#zzzzzz").is_err());
    }
}
