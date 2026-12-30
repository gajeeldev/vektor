//! El nombre de cada captura: cuándo se hizo y de qué es.

use std::hash::{BuildHasher, RandomState};
use std::path::Path;

use windows_sys::Win32::Foundation::{CloseHandle, HWND, SYSTEMTIME};
use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetWindowTextW, GetWindowThreadProcessId};

use super::gdi::wide;

/// `2026-12-30 10-15-42 Paint`: la fecha delante, para que las capturas se ordenen solas.
pub fn dated(what: &str) -> String {
    // SAFETY: SYSTEMTIME son enteros, así que todo ceros es válido.
    let mut t: SYSTEMTIME = unsafe { std::mem::zeroed() };
    // SAFETY: `t` vive durante la llamada.
    unsafe { GetLocalTime(&mut t) };
    let date = format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    format!("{date} {}", clean(what)).trim_end().to_string()
}

/// La carpeta si es una ventana del Explorador; si no, la aplicación.
pub fn of_window(hwnd: HWND) -> String {
    let (class, title) = (class(hwnd), title(hwnd));
    if ["Progman", "WorkerW"].contains(&class.as_str()) {
        return "Escritorio".into();
    }
    if class == "CabinetWClass" {
        return Some(folder(&title)).filter(|f| !f.is_empty()).unwrap_or("Explorador").into();
    }
    // Las de la Tienda comparten un proceso anfitrión: solo el título dice cuál es.
    if class == "ApplicationFrameWindow" && !title.is_empty() {
        return title;
    }
    app(hwnd).or(Some(title)).filter(|n| !n.is_empty()).unwrap_or_else(|| "Ventana".into())
}

/// Dos palabras al azar, como `zorro-azul`, para distinguir unas zonas de otras.
pub fn random() -> String {
    const ANIMALS: [&str; 16] = [
        "zorro", "lince", "gato", "lobo", "oso", "halcón", "delfín", "tigre", "búho", "ciervo", "pulpo", "erizo", "koala", "colibrí",
        "tucán", "castor",
    ];
    const TRAITS: [&str; 16] = [
        "azul", "rojo", "verde", "dorado", "veloz", "audaz", "sereno", "curioso", "gris", "blanco", "brillante", "alegre", "tranquilo",
        "valiente", "plateado", "naranja",
    ];
    // La semilla de RandomState cambia en cada uso.
    let n = RandomState::new().hash_one(0) as usize;
    format!("{}-{}", ANIMALS[n % 16], TRAITS[n / 16 % 16])
}

/// La carpeta que hay en el título de una ventana del Explorador.
fn folder(title: &str) -> &str {
    let mut name = title;
    for tail in [" - File Explorer", " - Explorador de archivos", ": Explorador de archivos"] {
        name = name.strip_suffix(tail).unwrap_or(name);
    }
    // Con varias pestañas: «Fotos y 2 pestañas más».
    for (and, more) in [(" and ", " more tab"), (" y ", " pestaña")] {
        if let Some((first, rest)) = name.rsplit_once(and)
            && rest.split_once(more).is_some_and(|(n, _)| n.parse::<u32>().is_ok())
        {
            name = first;
        }
    }
    // Windows puede mostrar la ruta completa.
    let path = name.trim_end_matches('\\');
    path.rsplit('\\').next().unwrap_or(path)
}

/// Sin lo que Windows no admite en un nombre de archivo, y sin pasarse de largo.
fn clean(name: &str) -> String {
    let plain: String = name.chars().map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { ' ' } else { c }).collect();
    let short: String = plain.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
    short.trim_end_matches([' ', '.']).to_string()
}

fn text(read: impl FnOnce(*mut u16, i32) -> i32) -> String {
    let mut buf = [0u16; 512];
    let n = read(buf.as_mut_ptr(), buf.len() as i32).clamp(0, 512) as usize;
    String::from_utf16_lossy(&buf[..n])
}

// SAFETY: el búfer mide lo que se dice; un HWND inválido devuelve 0.
pub fn class(hwnd: HWND) -> String { text(|p, n| unsafe { GetClassNameW(hwnd, p, n) }) }

// SAFETY: como arriba.
fn title(hwnd: HWND) -> String { text(|p, n| unsafe { GetWindowTextW(hwnd, p, n) }) }

/// El nombre que el programa declara de sí mismo, o el de su archivo.
fn app(hwnd: HWND) -> Option<String> {
    let path = text(|p, n| {
        let (mut pid, mut len) = (0, n as u32);
        // SAFETY: el búfer mide `len`, y el proceso se cierra tras usarlo.
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return 0;
            }
            let ok = QueryFullProcessImageNameW(process, 0, p, &mut len);
            CloseHandle(process);
            if ok != 0 { len as i32 } else { 0 }
        }
    });
    let file = Path::new(&path).file_stem()?.to_string_lossy().into_owned();
    Some(description(&path).unwrap_or(file))
}

fn description(path: &str) -> Option<String> {
    let path = wide(path);
    // SAFETY: `data` mide lo que Windows pidió, y `value` apunta dentro de `data`, que sigue vivo.
    unsafe {
        let size = GetFileVersionInfoSizeW(path.as_ptr(), std::ptr::null_mut());
        let mut data = vec![0u8; size as usize];
        if size == 0 || GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let query = |key: &str| {
            let (mut value, mut len) = (std::ptr::null_mut(), 0);
            let ok = VerQueryValueW(data.as_ptr().cast(), wide(key).as_ptr(), &mut value, &mut len) != 0;
            (ok && len > 0 && !value.is_null()).then_some((value, len as usize))
        };
        let (lang, _) = query("\\VarFileInfo\\Translation").filter(|v| v.1 >= 4)?;
        let [a, b] = lang.cast::<[u16; 2]>().read_unaligned();
        let (value, len) = query(&format!("\\StringFileInfo\\{a:04x}{b:04x}\\FileDescription"))?;
        let name = String::from_utf16_lossy(std::slice::from_raw_parts(value.cast::<u16>(), len));
        Some(name.trim_matches(['\0', ' ']).to_string()).filter(|n| !n.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explorer_titles_give_the_folder() {
        for title in [
            "Fotos", "Fotos - File Explorer", "Fotos: Explorador de archivos", "Fotos and 2 more tabs - File Explorer",
            "Fotos y 1 pestaña más: Explorador de archivos", "C:\\Users\\yo\\Fotos",
        ] {
            assert_eq!(folder(title), "Fotos");
        }
        assert_eq!(folder("Sol y playa"), "Sol y playa");
        assert_eq!(clean(folder("C:\\")), "C");
    }

    #[test]
    fn names_are_valid_files() {
        assert_eq!(clean(" a/b: \"c\"?\t* d. "), "a b c d");
        assert_eq!(clean(&"ñ".repeat(200)).chars().count(), 60);
        let name = dated("Paint");
        assert!(name.len() == 25 && name.ends_with(" Paint") && name.starts_with("20"), "{name}");
        assert!((0..20).map(|_| random()).collect::<std::collections::HashSet<_>>().len() > 1);
        assert_eq!(description("C:\\Windows\\explorer.exe").is_some(), true);
    }
}
