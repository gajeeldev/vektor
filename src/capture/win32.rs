//! Captura y ventanas propias con Win32. El código `unsafe` de Vektor está aquí, en `prefs` y en `update`.

use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::sleep;
use std::time::Duration;

use windows_sys::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::{Mode, Shot};
use crate::core::image::Img;

mod gdi;
mod name;
pub mod preview;
mod select;

use select::Pick;

/// Una captura a la vez.
static BUSY: Mutex<()> = Mutex::new(());
/// `take` minimizó la ventana de Vektor y `bring_back` tiene que devolverla.
static MINIMIZED: AtomicBool = AtomicBool::new(false);

/// Píxeles BGRA de arriba abajo de un rectángulo del escritorio virtual.
struct Screen {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    bgra: Vec<u8>,
}

pub fn take(mode: Mode, sound: bool) -> Result<Option<Shot>, String> {
    let Ok(_guard) = BUSY.try_lock() else { return Ok(None) };
    // SAFETY: afecta solo a este hilo; sin esto las coordenadas saldrían escaladas.
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let preview = preview::hide();
    let result = shoot(mode);
    let taken = matches!(result, Ok(Some(_)));
    if taken && sound {
        shutter();
    }
    preview::settle(preview, taken);
    result
}

/// El sonido de captura, al volumen del sistema. No espera a que termine.
fn shutter() -> bool {
    static SOUND: &[u8] = include_bytes!("../../assets/captura.wav");
    // SAFETY: con SND_MEMORY el puntero es un WAV completo, y al ser estático dura lo que suene.
    unsafe { PlaySoundW(SOUND.as_ptr().cast(), null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) != 0 }
}

fn shoot(mode: Mode) -> Result<Option<Shot>, String> {
    // SAFETY: consultas y mensajes a ventanas; un HWND inválido solo hace fallar la llamada.
    let front = unsafe { GetForegroundWindow() };
    if is_ours(front) {
        MINIMIZED.store(true, Ordering::SeqCst);
        unsafe { ShowWindowAsync(front, SW_MINIMIZE) };
        // Hasta que acabe la animación y Windows active la ventana siguiente.
        sleep(Duration::from_millis(400));
    }
    let shot = |img: Img, what: &str| Ok(Some(Shot { img, name: name::dated(what), saved: None }));
    match mode {
        Mode::Full => shot(grab_all()?.image([0, 0, i32::MAX, i32::MAX])?, "Pantalla"),
        Mode::Window => {
            let target = unsafe { GetForegroundWindow() };
            let r = frame_of(target).ok_or("no hay ninguna ventana activa que capturar")?;
            let screen = grab_all()?;
            shot(screen.image(screen.relative(r))?, &name::of_window(target))
        }
        Mode::Select => {
            let screen = grab_all()?;
            let windows: Vec<_> = windows().into_iter().map(|(hwnd, r)| (hwnd, screen.relative(r))).collect();
            let monitors = monitors().into_iter().map(|r| screen.relative(r)).collect();
            let picked = select::select(&screen, monitors, windows.iter().map(|w| w.1).collect())?;
            let Some((pick, rect)) = picked else { return Ok(None) };
            let what = match pick {
                Pick::Zone => name::random(),
                Pick::Window => windows.iter().find(|w| w.1 == rect).map_or("Ventana".into(), |w| name::of_window(w.0)),
                _ => "Pantalla".into(),
            };
            shot(screen.image(rect)?, &what)
        }
    }
}

pub fn bring_back() {
    if !MINIMIZED.swap(false, Ordering::SeqCst) {
        return;
    }
    if let Some(hwnd) = main_window() {
        // SAFETY: el HWND es de este proceso.
        unsafe {
            if IsIconic(hwnd) != 0 {
                ShowWindowAsync(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd);
        }
    }
}

fn is_ours(hwnd: HWND) -> bool {
    let mut pid = 0;
    // SAFETY: `pid` vive durante la llamada; un HWND nulo deja el 0.
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    // SAFETY: sin argumentos.
    pid != 0 && pid == unsafe { GetCurrentProcessId() }
}

fn main_window() -> Option<HWND> {
    unsafe extern "system" fn visit(hwnd: HWND, out: LPARAM) -> i32 {
        // SAFETY: `out` apunta al `found` de abajo mientras dura EnumWindows.
        unsafe {
            let tool = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0;
            let normal = !tool && IsWindowVisible(hwnd) != 0 && GetWindow(hwnd, GW_OWNER).is_null() && GetWindowTextLengthW(hwnd) > 0;
            if normal && is_ours(hwnd) {
                *(out as *mut HWND) = hwnd;
                return 0;
            }
        }
        1
    }
    let mut found: HWND = null_mut();
    // SAFETY: EnumWindows es síncrona, así que el puntero sigue siendo válido.
    unsafe { EnumWindows(Some(visit), &raw mut found as LPARAM) };
    (!found.is_null()).then_some(found)
}

/// Las ventanas que se ven, de delante hacia atrás.
fn windows() -> Vec<(HWND, RECT)> {
    unsafe extern "system" fn visit(hwnd: HWND, out: LPARAM) -> i32 {
        // SAFETY: `out` apunta al `found` de abajo mientras dura EnumWindows.
        unsafe {
            // Las que dejan pasar los clics son adornos invisibles de otros programas.
            let through = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT != 0;
            // El escritorio cubre todas las pantallas: ahí se elige la pantalla.
            let desktop = ["Progman", "WorkerW"].contains(&name::class(hwnd).as_str());
            if !through && !desktop && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 {
                (*(out as *mut Vec<(HWND, RECT)>)).extend(frame_of(hwnd).map(|r| (hwnd, r)));
            }
        }
        1
    }
    let mut found = vec![];
    // SAFETY: EnumWindows es síncrona, así que el puntero sigue siendo válido.
    unsafe { EnumWindows(Some(visit), &raw mut found as LPARAM) };
    found
}

fn monitors() -> Vec<RECT> {
    unsafe extern "system" fn visit(_: HMONITOR, _: HDC, r: *mut RECT, out: LPARAM) -> i32 {
        // SAFETY: `out` apunta al `found` de abajo y Windows pasa un RECT válido.
        unsafe { (*(out as *mut Vec<RECT>)).push(*r) };
        1
    }
    let mut found = vec![];
    // SAFETY: EnumDisplayMonitors es síncrona.
    unsafe { EnumDisplayMonitors(null_mut(), null(), Some(visit), &raw mut found as LPARAM) };
    found
}

/// El borde visible de la ventana, sin la sombra invisible que añade Windows.
fn frame_of(hwnd: HWND) -> Option<RECT> {
    if hwnd.is_null() || is_ours(hwnd) {
        return None;
    }
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut cloaked = 0u32;
    // SAFETY: los tamaños coinciden con los tipos de cada atributo.
    unsafe {
        DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, (&raw mut cloaked).cast(), 4);
        let size = size_of::<RECT>() as u32;
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS as u32, (&raw mut r).cast(), size) != 0
            && GetWindowRect(hwnd, &mut r) == 0
        {
            return None;
        }
    }
    (cloaked == 0 && r.right > r.left && r.bottom > r.top).then_some(r)
}

fn info(w: i32, h: i32) -> BITMAPINFO {
    // SAFETY: BITMAPINFO es un struct C para el que todo ceros es válido.
    let mut bi: BITMAPINFO = unsafe { std::mem::zeroed() };
    bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -h;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = BI_RGB;
    bi
}

fn grab_all() -> Result<Screen, String> {
    // SAFETY: cada objeto GDI creado se libera antes de salir, y el búfer mide w*h*4.
    unsafe {
        let (x, y) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN));
        let (w, h) = (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
        if w <= 0 || h <= 0 {
            return Err("no hay ninguna pantalla".into());
        }
        let desktop = GetDC(null_mut());
        let mem = CreateCompatibleDC(desktop);
        let bitmap = CreateCompatibleBitmap(desktop, w, h);
        let old = SelectObject(mem, bitmap);
        let copied = BitBlt(mem, 0, 0, w, h, desktop, x, y, SRCCOPY | CAPTUREBLT);
        SelectObject(mem, old);
        let mut bgra = vec![0u8; w as usize * h as usize * 4];
        let mut bi = info(w, h);
        let lines = GetDIBits(mem, bitmap, 0, h as u32, bgra.as_mut_ptr().cast(), &mut bi, DIB_RGB_COLORS);
        DeleteObject(bitmap);
        DeleteDC(mem);
        ReleaseDC(null_mut(), desktop);
        if copied == 0 || lines != h {
            return Err("Windows no permitió copiar la pantalla".into());
        }
        Ok(Screen { x, y, w, h, bgra })
    }
}

impl Screen {
    /// De coordenadas del escritorio a las de esta captura, sin salirse de ella.
    fn relative(&self, r: RECT) -> [i32; 4] {
        let (x, y) = (|v: i32| (v - self.x).clamp(0, self.w), |v: i32| (v - self.y).clamp(0, self.h));
        [x(r.left), y(r.top), x(r.right), y(r.bottom)]
    }

    /// Recorta `[izquierda, arriba, derecha, abajo]` y lo pasa a RGBA opaco.
    fn image(&self, r: [i32; 4]) -> Result<Img, String> {
        let (x0, y0) = (r[0].clamp(0, self.w), r[1].clamp(0, self.h));
        let (x1, y1) = (r[2].clamp(0, self.w), r[3].clamp(0, self.h));
        if x1 <= x0 || y1 <= y0 {
            return Err("la zona está fuera de la pantalla".into());
        }
        let mut rgba = Vec::with_capacity(((x1 - x0) * (y1 - y0)) as usize * 4);
        for y in y0..y1 {
            let at = |x: i32| (y as usize * self.w as usize + x as usize) * 4;
            for p in self.bgra[at(x0)..at(x1)].chunks_exact(4) {
                rgba.extend_from_slice(&[p[2], p[1], p[0], 255]);
            }
        }
        Ok(Img::new((x1 - x0) as u32, (y1 - y0) as u32, rgba))
    }
}

#[cfg(test)]
mod tests {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;

    use super::*;
    use crate::capture::Choice;

    #[test]
    fn crops_and_swaps_channels() {
        let bgra = (0..12u8).flat_map(|i| [i, 100, 200, 0]).collect();
        let s = Screen { x: 0, y: 0, w: 4, h: 3, bgra };
        let img = s.image([-5, 1, 2, 99]).unwrap();
        assert_eq!((img.w, img.h), (2, 2));
        assert_eq!(&img.rgba[..8], &[200, 100, 4, 255, 200, 100, 5, 255]);
        assert!(s.image([10, 0, 20, 2]).is_err());
    }

    #[test]
    #[ignore = "suena"]
    fn the_shutter_plays() {
        assert!(shutter());
        sleep(Duration::from_millis(400));
    }

    /// Usa la pantalla real y muestra el selector un instante: `cargo test -- --ignored`.
    #[test]
    #[ignore = "usa la pantalla real"]
    fn captures_the_real_screen() {
        let varied = |img: &Img| img.rgba.chunks_exact(4).any(|p| p != &img.rgba[..4]);
        let Shot { img: full, name, .. } = take(Mode::Full, false).unwrap().unwrap();
        assert!(name.ends_with(" Pantalla"));
        // SAFETY: consultas sin argumentos con punteros.
        let size = unsafe { (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)) };
        assert_eq!((full.w as i32, full.h as i32), size);
        assert!(varied(&full), "la captura sale de un solo color");

        let Shot { img: window, name: active, .. } = take(Mode::Window, false).unwrap().unwrap();
        assert!(window.w <= full.w && window.h <= full.h && varied(&window));

        // SAFETY: consulta sin punteros.
        let one_screen = unsafe { GetSystemMetrics(SM_CMONITORS) } == 1;
        let down = |x, y| (WM_LBUTTONDOWN, 0, x, y);
        let zone = pick(vec![down(400, 300), (WM_MOUSEMOVE, 0, 150, 200), (WM_LBUTTONUP, 0, 100, 120)]).unwrap();
        assert_eq!((zone.w, zone.h), (300, 180));
        assert!(pick(vec![(WM_KEYDOWN, VK_ESCAPE as usize, 0, 0)]).is_none(), "Esc cancela");
        if one_screen {
            let screen = pick(vec![(WM_KEYDOWN, 0x31, 0, 0)]).unwrap();
            assert_eq!((screen.w, screen.h), (full.w, full.h));
        }
        let (x, y) = (full.w as i32 / 2, full.h as i32 / 2);
        let over = pick(vec![(WM_MOUSEMOVE, 0, x, y), down(x, y), (WM_LBUTTONUP, 0, x, y)]).unwrap();
        assert!(over.w <= full.w && over.h <= full.h && over.w > 20);
        println!("nombre: {active}");
        println!("pantalla {}x{}, activa {}x{}, elegida {}x{}", full.w, full.h, window.w, window.h, over.w, over.h);
    }

    /// Manda mensajes a la ventana de esa clase en cuanto aparece.
    fn post(class: &'static str, messages: Vec<(u32, usize, i32, i32)>) {
        std::thread::spawn(move || {
            // SAFETY: solo este hilo; sin esto Windows escalaría las coordenadas enviadas.
            unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
            for _ in 0..200 {
                sleep(Duration::from_millis(20));
                // SAFETY: la clase acaba en cero; los mensajes solo llevan enteros.
                unsafe {
                    let hwnd = FindWindowW(gdi::wide(class).as_ptr(), null());
                    if !hwnd.is_null() {
                        sleep(Duration::from_millis(150));
                        for (msg, wp, x, y) in messages {
                            PostMessageW(hwnd, msg, wp, (y << 16 | x) as LPARAM);
                        }
                        return;
                    }
                }
            }
        });
    }

    fn pick(messages: Vec<(u32, usize, i32, i32)>) -> Option<Img> {
        post("VektorSelect", messages);
        take(Mode::Select, false).unwrap().map(|s| {
            println!("nombre: {}", s.name);
            s.img
        })
    }

    /// Sin tocar Copiar, que sustituiría lo que haya en el portapapeles.
    #[test]
    #[ignore = "usa la pantalla real"]
    fn preview_buttons_choose() {
        let img = Img::new(1920, 1080, [40, 90, 160, 255].repeat(1920 * 1080));
        let mut p = POINT { x: 0, y: 0 };
        // SAFETY: `p` vive durante la llamada; el DPI afecta solo a este hilo.
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            GetCursorPos(&mut p);
        }
        let k = gdi::scale_at(p);
        for (x, y, expected) in [(140.0, 100.0, Choice::View), (216.0, 186.0, Choice::Edit), (264.0, 24.0, Choice::Dismiss)] {
            post("VektorPreview", vec![(WM_LBUTTONUP, 0, (x * k) as i32, (y * k) as i32)]);
            assert_eq!(preview::show(img.clone()), expected);
        }
        // Una captura nueva sustituye a la anterior; una cancelada la deja.
        let first = std::thread::spawn({ let img = img.clone(); move || preview::show(img) });
        sleep(Duration::from_millis(400));
        assert!(pick(vec![(WM_KEYDOWN, VK_ESCAPE as usize, 0, 0)]).is_none());
        assert!(!first.is_finished(), "cancelar no pierde la captura anterior");
        assert!(take(Mode::Full, false).unwrap().is_some());
        assert_eq!(first.join().unwrap(), Choice::Dismiss);
    }
}
