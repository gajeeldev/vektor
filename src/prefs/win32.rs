use std::path::PathBuf;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Shell::{FOLDERID_Pictures, SHGetKnownFolderPath};

const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
/// Donde el Administrador de tareas apunta lo que el usuario desactivó: primer byte impar.
const APPROVED: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run";
const NAME: &str = "Vektor";

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

fn bytes(key: &str, name: &str, kind: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let (key, name) = (wide(key), wide(name));
    let mut data = vec![0u8; 4096];
    let mut len = data.len() as u32;
    // SAFETY: las cadenas acaban en cero y `len` es lo que mide `data`.
    let status = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), kind, null_mut(), data.as_mut_ptr().cast(), &mut len)
    };
    data.truncate(len as usize);
    (status == ERROR_SUCCESS).then_some(data)
}

pub fn read(key: &str, name: &str) -> Option<String> {
    let units: Vec<u16> = bytes(key, name, RRF_RT_REG_SZ)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
    Some(String::from_utf16_lossy(&units).trim_end_matches('\0').to_string())
}

pub fn write(key: &str, name: &str, value: &str) -> Result<(), String> {
    let (key, name, value) = (wide(key), wide(name), wide(value));
    // SAFETY: las cadenas acaban en cero, y la longitud en bytes incluye ese cero.
    let status = unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), REG_SZ, value.as_ptr().cast(), value.len() as u32 * 2)
    };
    result(status)
}

fn delete(key: &str, name: &str) -> Result<(), String> {
    let (key, name) = (wide(key), wide(name));
    // SAFETY: las cadenas acaban en cero.
    let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
    if status == ERROR_FILE_NOT_FOUND { Ok(()) } else { result(status) }
}

fn result(status: u32) -> Result<(), String> {
    if status == ERROR_SUCCESS { Ok(()) } else { Err(std::io::Error::from_raw_os_error(status as i32).to_string()) }
}

pub fn startup() -> bool {
    let off = bytes(APPROVED, NAME, RRF_RT_REG_BINARY).is_some_and(|b| b.first().is_some_and(|b| b & 1 == 1));
    read(RUN, NAME).is_some() && !off
}

/// Escribe lo mismo que la casilla del instalador.
pub fn set_startup(on: bool) -> Result<(), String> {
    if !on {
        return delete(RUN, NAME);
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    write(RUN, NAME, &format!("\"{}\" --background", exe.display()))?;
    delete(APPROVED, NAME)
}

/// La carpeta Imágenes, esté donde esté: OneDrive suele moverla.
pub fn pictures() -> Option<PathBuf> {
    let mut path = null_mut();
    // SAFETY: Windows devuelve una cadena acabada en cero, que se libera tras copiarla.
    unsafe {
        let ok = SHGetKnownFolderPath(&FOLDERID_Pictures, 0, null_mut(), &mut path) == 0 && !path.is_null();
        let text = ok.then(|| {
            let len = (0..).take_while(|&i| *path.add(i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(path, len))
        });
        CoTaskMemFree(path.cast());
        text.map(PathBuf::from)
    }
}

#[cfg(test)]
pub fn forget(key: &str) {
    // SAFETY: la cadena acaba en cero.
    unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, wide(key).as_ptr()) };
}
