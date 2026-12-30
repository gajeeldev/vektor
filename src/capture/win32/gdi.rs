//! Lo que comparten el selector y la vista previa para dibujar con GDI.

use windows_sys::Win32::Foundation::SIZE;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

use super::*;

pub const ACCENT: COLORREF = 0x00ff_840a;

/// Un mapa de bits seleccionado en su propio DC.
pub struct Bitmap {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
}

impl Bitmap {
    /// `bgra` mide `w * h * 4`, de arriba abajo.
    pub fn new(w: i32, h: i32, bgra: &[u8]) -> Bitmap {
        assert_eq!(bgra.len(), w as usize * h as usize * 4);
        // SAFETY: el búfer tiene el tamaño que declara `info`; Drop libera lo creado.
        unsafe {
            let desktop = GetDC(null_mut());
            let dc = CreateCompatibleDC(desktop);
            let bitmap = CreateCompatibleBitmap(desktop, w, h);
            SetDIBits(desktop, bitmap, 0, h as u32, bgra.as_ptr().cast(), &info(w, h), DIB_RGB_COLORS);
            ReleaseDC(null_mut(), desktop);
            Bitmap { dc, bitmap, old: SelectObject(dc, bitmap) }
        }
    }
}

impl Drop for Bitmap {
    fn drop(&mut self) {
        // SAFETY: los creó `new` y nadie más los libera.
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

pub fn inside(r: [i32; 4], p: POINT) -> bool { p.x >= r[0] && p.x < r[2] && p.y >= r[1] && p.y < r[3] }

pub fn rect(r: [i32; 4]) -> RECT { RECT { left: r[0], top: r[1], right: r[2], bottom: r[3] } }

pub fn point(lp: LPARAM) -> POINT { POINT { x: (lp & 0xffff) as i16 as i32, y: (lp >> 16 & 0xffff) as i16 as i32 } }

/// Escala de la pantalla que contiene `p`: 1.0 al 100 %.
pub fn scale_at(p: POINT) -> f32 {
    let (mut x, mut y) = (96, 96);
    // SAFETY: los punteros viven durante la llamada.
    unsafe { GetDpiForMonitor(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    x as f32 / 96.0
}

pub fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

/// Ventana sin marco ni título. Nula si falla.
///
/// # Safety
/// `proc` debe ser un procedimiento de ventana correcto y `cursor` un cursor del sistema.
pub unsafe fn popup(class: &str, proc: WNDPROC, cursor: *const u16, ex: u32, [x, y, w, h]: [i32; 4]) -> HWND {
    let class = wide(class);
    // SAFETY: `class` vive durante las llamadas; registrar dos veces la misma clase solo falla.
    unsafe {
        let instance = GetModuleHandleW(null());
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = proc;
        wc.hInstance = instance;
        wc.hCursor = LoadCursorW(null_mut(), cursor);
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        CreateWindowExW(ex, class.as_ptr(), null(), WS_POPUP, x, y, w, h, null_mut(), null_mut(), instance, null())
    }
}

/// Atiende los mensajes de este hilo hasta `PostQuitMessage`.
pub fn pump() {
    // SAFETY: `msg` vive durante el bucle.
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Dibuja fuera de pantalla y copia el resultado, para que no parpadee.
///
/// # Safety
/// `dc` debe ser válido.
pub unsafe fn buffered(dc: HDC, w: i32, h: i32, draw: impl FnOnce(HDC)) {
    // SAFETY: lo que se crea aquí se libera aquí.
    unsafe {
        let mem = CreateCompatibleDC(dc);
        let bitmap = CreateCompatibleBitmap(dc, w, h);
        let old = SelectObject(mem, bitmap);
        draw(mem);
        BitBlt(dc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
        SelectObject(mem, old);
        DeleteObject(bitmap);
        DeleteDC(mem);
    }
}

/// Hay que liberarla con `DeleteObject`.
pub fn font(px: f32, bold: bool) -> HFONT {
    let face = wide("Segoe UI");
    let weight = if bold { FW_SEMIBOLD } else { FW_NORMAL } as i32;
    // SAFETY: `face` acaba en cero.
    unsafe { CreateFontW(-(px as i32), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, CLEARTYPE_QUALITY as u32, 0, face.as_ptr()) }
}

/// Rectángulo redondeado.
///
/// # Safety
/// `dc` debe ser válido.
pub unsafe fn panel(dc: HDC, r: [i32; 4], fill: COLORREF, border: COLORREF, radius: f32) {
    // SAFETY: el pincel y el lápiz se liberan tras quitarlos del DC.
    unsafe {
        let (brush, pen) = (CreateSolidBrush(fill), CreatePen(PS_SOLID, 1, border));
        let old = (SelectObject(dc, brush), SelectObject(dc, pen));
        RoundRect(dc, r[0], r[1], r[2], r[3], radius as i32, radius as i32);
        SelectObject(dc, old.0);
        SelectObject(dc, old.1);
        DeleteObject(brush);
        DeleteObject(pen);
    }
}

/// Dibuja con los bordes suavizados en el cuadrado de lado `side` que empieza en `x`, `y`. GDI no
/// los suaviza, así que `draw` recibe el fondo cuatro veces más grande, con su lado, y se reduce.
///
/// # Safety
/// `dc` debe ser válido.
pub unsafe fn smooth(dc: HDC, [x, y, side]: [i32; 3], draw: impl FnOnce(HDC, i32)) {
    let big = side * 4;
    let canvas = Bitmap::new(big, big, &vec![0; (big * big * 4) as usize]);
    let scale = |to: HDC, [dx, dy, dw]: [i32; 3], from: HDC, [sx, sy, sw]: [i32; 3]| {
        // SAFETY: lo garantiza quien llama.
        unsafe {
            SetStretchBltMode(to, HALFTONE);
            SetBrushOrgEx(to, 0, 0, null_mut());
            StretchBlt(to, dx, dy, dw, dw, from, sx, sy, sw, sw, SRCCOPY);
        }
    };
    scale(canvas.dc, [0, 0, big], dc, [x, y, side]);
    draw(canvas.dc, big);
    scale(dc, [x, y, side], canvas.dc, [0, 0, big]);
}

/// Texto de una línea centrado en `r`.
///
/// # Safety
/// `dc` y `font` deben ser válidos.
pub unsafe fn label(dc: HDC, r: [i32; 4], text: &str, font: HFONT, color: COLORREF) {
    let text = wide(text);
    // SAFETY: `text` acaba en cero, así que -1 mide bien.
    unsafe {
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, color);
        DrawTextW(dc, text.as_ptr(), -1, &mut rect(r), DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(dc, old);
    }
}

/// Ancho de `text` en una línea.
///
/// # Safety
/// `dc` y `font` deben ser válidos.
pub unsafe fn width(dc: HDC, text: &str, font: HFONT) -> i32 {
    let text: Vec<u16> = text.encode_utf16().collect();
    let mut size = SIZE { cx: 0, cy: 0 };
    // SAFETY: la longitud es la de `text`, y `size` vive durante la llamada.
    unsafe {
        let old = SelectObject(dc, font);
        GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size);
        SelectObject(dc, old);
    }
    size.cx
}

/// Lo que dibuja `draw` en memoria. Con `VEKTOR_SNAP=carpeta` lo guarda además para verlo.
#[cfg(test)]
pub fn drawn(w: i32, h: i32, draw: impl FnOnce(HDC), name: &str) -> Img {
    let to = Bitmap::new(w, h, &vec![0; w as usize * h as usize * 4]);
    draw(to.dc);
    let mut bgra = vec![0u8; w as usize * h as usize * 4];
    // SAFETY: el búfer mide w*h*4 y el mapa de bits no está seleccionado mientras se lee.
    unsafe {
        SelectObject(to.dc, to.old);
        GetDIBits(to.dc, to.bitmap, 0, h as u32, bgra.as_mut_ptr().cast(), &mut info(w, h), DIB_RGB_COLORS);
    }
    let img = Screen { x: 0, y: 0, w, h, bgra }.image([0, 0, w, h]).unwrap();
    if let Some(dir) = std::env::var_os("VEKTOR_SNAP") {
        let path = std::path::Path::new(&dir).join(format!("{name}.png"));
        crate::core::image::save(&path, img.w, img.h, &img.rgba).unwrap();
    }
    img
}
