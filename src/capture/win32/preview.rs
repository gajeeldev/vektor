//! La miniatura de la esquina inferior derecha, con los botones Copiar y Editar.

use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Instant;

use windows_sys::Win32::Foundation::{GlobalFree, HANDLE};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmFlush, DwmSetWindowAttribute};
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};

use super::gdi::{ACCENT, Bitmap, font, inside, label, panel};
use super::*;
use crate::capture::Choice;

const WM_MOUSELEAVE: u32 = 0x02a3;
const CF_DIB: u32 = 8;
const BACK: COLORREF = 0x002a_211e;
const RAISED: COLORREF = 0x0050_433d;
const GOOD: COLORREF = 0x004d_9d1f;
const FAILED: COLORREF = 0x0030_30c8;

/// Temporizadores: el dibujo de la marca y el cierre.
const ANIMATE: usize = 1;
const FINISH: usize = 2;
/// Lo que tarda en dibujarse la marca, en segundos.
const DRAWN: f32 = 0.35;

/// La vista previa abierta, o 0. Solo hay una.
static OPEN: AtomicIsize = AtomicIsize::new(0);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Part {
    Close,
    Copy,
    Edit,
    Thumb,
}

struct Preview {
    img: Img,
    thumb: Bitmap,
    size: [i32; 2],
    scale: f32,
    hover: Option<Part>,
    /// Resultado de copiar, mientras se enseña.
    copied: Option<(bool, Instant)>,
    choice: Choice,
}

thread_local! {
    static PREVIEW: RefCell<Option<Preview>> = const { RefCell::new(None) };
}

impl Preview {
    fn area(&self, part: Part) -> [i32; 4] {
        let px = |v: f32| (v * self.scale) as i32;
        let [w, h] = self.size;
        let (pad, top, mid) = (px(8.0), h - px(42.0), w / 2);
        match part {
            Part::Thumb => [pad, pad, w - pad, top - pad],
            Part::Close => [w - pad - px(28.0), pad + px(4.0), w - pad - px(4.0), pad + px(28.0)],
            Part::Copy => [pad, top, mid - pad / 2, h - pad],
            Part::Edit => [mid + pad / 2, top, w - pad, h - pad],
        }
    }

    fn at(&self, p: POINT) -> Option<Part> {
        [Part::Close, Part::Copy, Part::Edit, Part::Thumb].into_iter().find(|&part| inside(self.area(part), p))
    }
}

/// Oculta la vista previa para que no salga en la captura siguiente.
pub fn hide() -> HWND {
    let hwnd = OPEN.load(Ordering::SeqCst) as HWND;
    if !hwnd.is_null() {
        // SAFETY: si la ventana ya se cerró, las llamadas solo fallan.
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
            DwmFlush();
        }
        sleep(Duration::from_millis(50));
    }
    hwnd
}

/// Tras `hide`: la cierra si hay una captura nueva, o la vuelve a enseñar.
pub fn settle(hwnd: HWND, replaced: bool) {
    if !hwnd.is_null() {
        // SAFETY: como en `hide`.
        unsafe {
            if replaced { PostMessageW(hwnd, WM_CLOSE, 0, 0) } else { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        }
    }
}

/// Enseña la miniatura y bloquea hasta que se elija algo o se cierre.
pub fn show(img: Img) -> Choice {
    let mut cursor = POINT { x: 0, y: 0 };
    // SAFETY: consultas con punteros válidos; el DPI afecta solo a este hilo.
    let (work, scale) = unsafe {
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        GetCursorPos(&mut cursor);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST), &mut mi);
        (mi.rcWork, gdi::scale_at(cursor))
    };
    let px = |v: f32| (v * scale) as i32;
    let (w, h) = (px(288.0), px(211.0));
    let (tw, th) = (w - 2 * px(8.0), h - px(42.0) - 2 * px(8.0));
    let preview = Preview {
        thumb: thumbnail(&img, tw, th),
        img,
        size: [w, h],
        scale,
        hover: None,
        copied: None,
        choice: Choice::Dismiss,
    };
    PREVIEW.set(Some(preview));
    // SAFETY: la ventana y sus mensajes viven en este hilo.
    unsafe {
        let at = [work.right - w - px(16.0), work.bottom - h - px(16.0), w, h];
        let hwnd = gdi::popup("VektorPreview", Some(proc), IDC_HAND, WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, at);
        if hwnd.is_null() {
            // Sin miniatura no se pierde la captura: se abre en el visor.
            PREVIEW.set(None);
            return Choice::View;
        }
        OPEN.store(hwnd as isize, Ordering::SeqCst);
        let round = DWMWCP_ROUND;
        DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE as u32, (&raw const round).cast(), 4);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        gdi::pump();
        let _ = OPEN.compare_exchange(hwnd as isize, 0, Ordering::SeqCst, Ordering::SeqCst);
    }
    PREVIEW.take().map_or(Choice::Dismiss, |p| p.choice)
}

/// La captura entera, centrada en `w`×`h` y sin ampliar.
fn thumbnail(img: &Img, w: i32, h: i32) -> Bitmap {
    let (iw, ih) = (img.w as i32, img.h as i32);
    let k = (w as f32 / iw as f32).min(h as f32 / ih as f32).min(1.0);
    let (tw, th) = (((iw as f32 * k) as i32).max(1), ((ih as f32 * k) as i32).max(1));
    let back = [0x17, 0x11, 0x10, 0].repeat(w as usize * h as usize);
    let out = Bitmap::new(w, h, &back);
    let bgra = swap_red_blue(&img.rgba);
    // SAFETY: `bgra` mide lo que declara `info`.
    unsafe {
        SetStretchBltMode(out.dc, HALFTONE);
        SetBrushOrgEx(out.dc, 0, 0, null_mut());
        let (x, y) = ((w - tw) / 2, (h - th) / 2);
        StretchDIBits(out.dc, x, y, tw, th, 0, 0, iw, ih, bgra.as_ptr().cast(), &info(iw, ih), DIB_RGB_COLORS, SRCCOPY);
    }
    out
}

fn swap_red_blue(rgba: &[u8]) -> Vec<u8> {
    let mut out = rgba.to_vec();
    out.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
    out
}

/// Cabecera y píxeles de abajo arriba, que es lo que todos los programas entienden.
fn dib(img: &Img) -> Vec<u8> {
    let (w, h) = (img.w as i32, img.h as i32);
    let mut out = vec![];
    for v in [40, w, h, 1 | 32 << 16, 0, w * h * 4, 0, 0, 0, 0] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    let bgra = swap_red_blue(&img.rgba);
    for row in bgra.chunks_exact(img.w as usize * 4).rev() {
        out.extend_from_slice(row);
    }
    out
}

fn copy(hwnd: HWND, img: &Img) -> bool {
    let data = dib(img);
    // Otro programa puede tener el portapapeles abierto un instante.
    // SAFETY: `hwnd` es de este hilo.
    let opened = (0..10).any(|i| unsafe { OpenClipboard(hwnd) != 0 } || {
        sleep(Duration::from_millis(10 * i));
        false
    });
    if !opened {
        return false;
    }
    // SAFETY: el bloque mide `data.len()`; si SetClipboardData lo acepta, pasa a ser de Windows.
    unsafe {
        let block = GlobalAlloc(GMEM_MOVEABLE, data.len());
        let to = if block.is_null() { null_mut() } else { GlobalLock(block) };
        let mut ok = false;
        if !to.is_null() {
            std::ptr::copy_nonoverlapping(data.as_ptr(), to.cast(), data.len());
            GlobalUnlock(block);
            EmptyClipboard();
            ok = !SetClipboardData(CF_DIB, block as HANDLE).is_null();
        }
        if !ok && !block.is_null() {
            GlobalFree(block);
        }
        CloseClipboard();
        ok
    }
}

fn with<R>(f: impl FnOnce(&mut Preview) -> R) -> Option<R> { PREVIEW.with_borrow_mut(|p| p.as_mut().map(f)) }

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // Ninguna llamada a Win32 que envíe mensajes ocurre con PREVIEW prestado.
    // SAFETY: Windows pasa un HWND válido y todo corre en el hilo de la ventana.
    unsafe {
        match msg {
            // Un clic no le quita el foco al programa que se está usando.
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
            WM_MOUSEMOVE | WM_MOUSELEAVE => {
                let over = msg == WM_MOUSEMOVE;
                let changed = with(|p| {
                    let hover = if over { p.at(gdi::point(lp)) } else { None };
                    std::mem::replace(&mut p.hover, hover) != hover
                });
                if over {
                    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    TrackMouseEvent(&mut track);
                }
                if changed == Some(true) {
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            WM_LBUTTONUP => match with(|p| (p.at(gdi::point(lp)), p.img.clone())) {
                Some((Some(Part::Copy), img)) => {
                    let ok = copy(hwnd, &img);
                    with(|p| p.copied = Some((ok, Instant::now())));
                    SetTimer(hwnd, ANIMATE, 15, None);
                    SetTimer(hwnd, FINISH, 1500, None);
                    InvalidateRect(hwnd, null(), 0);
                }
                Some((Some(part), _)) => {
                    with(|p| {
                        p.choice = match part {
                            Part::Edit => Choice::Edit,
                            Part::Thumb => Choice::View,
                            _ => Choice::Dismiss,
                        }
                    });
                    DestroyWindow(hwnd);
                }
                _ => {}
            },
            WM_TIMER if wp == ANIMATE => {
                InvalidateRect(hwnd, null(), 0);
                if with(|p| p.copied.is_none_or(|(_, at)| at.elapsed().as_secs_f32() > DRAWN)) == Some(true) {
                    KillTimer(hwnd, ANIMATE);
                }
            }
            WM_TIMER => {
                KillTimer(hwnd, FINISH);
                // Copiada, ya cumplió. Si falló, se queda para reintentar.
                if with(|p| p.copied.take().is_some_and(|(ok, _)| ok)) == Some(true) { DestroyWindow(hwnd) } else { InvalidateRect(hwnd, null(), 0) };
            }
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(hwnd, &mut ps);
                with(|p| gdi::buffered(dc, p.size[0], p.size[1], |mem| paint(mem, p)));
                EndPaint(hwnd, &ps);
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
    0
}

/// # Safety
/// `mem` debe ser un DC válido.
unsafe fn paint(mem: HDC, p: &Preview) {
    let [w, h] = p.size;
    let radius = 8.0 * p.scale;
    // SAFETY: lo garantiza quien llama; las fuentes se liberan aquí.
    unsafe {
        panel(mem, [-1, -1, w + 1, h + 1], BACK, BACK, 0.0);
        let [l, t, r, b] = p.area(Part::Thumb);
        BitBlt(mem, l, t, r - l, b - t, p.thumb.dc, 0, 0, SRCCOPY);
        if p.hover == Some(Part::Thumb) {
            let brush = CreateSolidBrush(ACCENT);
            FrameRect(mem, &gdi::rect([l, t, r, b]), brush);
            FrameRect(mem, &gdi::rect([l + 1, t + 1, r - 1, b - 1]), brush);
            DeleteObject(brush);
        }
        if let Some((true, at)) = p.copied {
            badge(mem, [l, t, r, b], p.scale, (at.elapsed().as_secs_f32() / DRAWN).min(1.0));
        }
        let face = font(13.0 * p.scale, true);
        let copy = match p.copied {
            None => "Copiar",
            Some((true, _)) => "Copiado",
            Some((false, _)) => "No se pudo copiar",
        };
        for (part, name) in [(Part::Copy, copy), (Part::Edit, "Editar"), (Part::Close, "×")] {
            let fill = match p.copied {
                Some((ok, _)) if part == Part::Copy => if ok { GOOD } else { FAILED },
                _ if p.hover == Some(part) => ACCENT,
                _ => RAISED,
            };
            panel(mem, p.area(part), fill, fill, radius);
            label(mem, p.area(part), name, face, 0x00ff_ffff);
        }
        DeleteObject(face);
    }
}

/// Oscurece la miniatura y dibuja encima una marca verde; `k` va de 0 a 1.
///
/// # Safety
/// `mem` debe ser un DC válido.
unsafe fn badge(mem: HDC, [l, t, r, b]: [i32; 4], scale: f32, k: f32) {
    // GDI no suaviza bordes: se dibuja cuatro veces más grande y se reduce.
    const FINE: i32 = 4;
    let side = (84.0 * scale) as i32;
    let (x, y) = ((l + r - side) / 2, (t + b - side) / 2);
    let shade = Bitmap::new(1, 1, &[0; 4]);
    let big = side * FINE;
    let canvas = Bitmap::new(big, big, &vec![0; (big * big * 4) as usize]);
    // SAFETY: lo garantiza quien llama; el lápiz se libera tras quitarlo del DC.
    unsafe {
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: (150.0 * k) as u8, AlphaFormat: 0 };
        AlphaBlend(mem, l, t, r - l, b - t, shade.dc, 0, 0, 1, 1, blend);
        for (to, from, [dx, dy, dw], [sx, sy, sw]) in
            [(canvas.dc, mem, [0, 0, big], [x, y, side]), (mem, canvas.dc, [x, y, side], [0, 0, big])]
        {
            if to == mem {
                // Crece pasándose un poco y vuelve; el trazo empieza cuando el círculo ya se ve.
                let grow = (1.0 + 1.9 * (k - 1.0).powi(3) + 0.9 * (k - 1.0).powi(2)).max(0.0);
                let radius = big as f32 * 0.42 * grow;
                let c = big as f32 / 2.0;
                let at = |v: f32| (c + v) as i32;
                panel(canvas.dc, [at(-radius), at(-radius), at(radius), at(radius)], GOOD, GOOD, radius * 2.0);
                let pen = CreatePen(PS_SOLID, (radius * 0.2) as i32, 0x00ff_ffff);
                let old = SelectObject(canvas.dc, pen);
                let drawn = ((k - 0.3) / 0.7).clamp(0.0, 1.0) * 3.0;
                if drawn > 0.0 {
                    // Un tercio del recorrido baja y dos tercios suben.
                    let leg = |a: [f32; 2], b: [f32; 2], f: f32| [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f];
                    let (p, q, s) = ([-0.42, 0.04], [-0.12, 0.34], [0.44, -0.3]);
                    let line = |v: [f32; 2]| LineTo(canvas.dc, at(v[0] * radius), at(v[1] * radius));
                    MoveToEx(canvas.dc, at(p[0] * radius), at(p[1] * radius), null_mut());
                    line(leg(p, q, drawn.min(1.0)));
                    if drawn > 1.0 {
                        line(leg(q, s, (drawn - 1.0) / 2.0));
                    }
                }
                SelectObject(canvas.dc, old);
                DeleteObject(pen);
            }
            SetStretchBltMode(to, HALFTONE);
            SetBrushOrgEx(to, 0, 0, null_mut());
            StretchBlt(to, dx, dy, dw, dw, from, sx, sy, sw, sw, SRCCOPY);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_rows_go_bottom_up_in_bgr() {
        let img = Img::new(1, 2, vec![1, 2, 3, 255, 4, 5, 6, 255]);
        let out = dib(&img);
        assert_eq!(out.len(), 48);
        assert_eq!(&out[..16], &[40, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0, 1, 0, 32, 0]);
        assert_eq!(&out[40..], &[6, 5, 4, 255, 3, 2, 1, 255]);
    }

    #[test]
    fn paints_thumbnail_and_buttons() {
        let rgba = (0..900 * 1600).flat_map(|i| [(i % 1600 / 8) as u8, 90, (i / 1600 / 4) as u8, 255]).collect();
        let img = Img::new(1600, 900, rgba);
        let mut p = Preview {
            thumb: thumbnail(&img, 408, 231),
            img,
            size: [432, 316],
            scale: 1.5,
            hover: Some(Part::Edit),
            copied: None,
            choice: Choice::Dismiss,
        };
        // SAFETY: `paint` recibe el DC que crea `drawn`.
        let out = gdi::drawn(432, 316, |dc| unsafe { paint(dc, &p) }, "preview");
        let [x, y] = [216, 120];
        assert_eq!(out.rgba[(y * 432 + x) * 4 + 1], 90, "se ve la captura");
        p.hover = None;
        p.copied = Some((true, Instant::now() - Duration::from_secs(1)));
        // SAFETY: como arriba.
        let done = gdi::drawn(432, 316, |dc| unsafe { paint(dc, &p) }, "copied");
        let at = |x: usize, y: usize| { let i = (y * 432 + x) * 4; [done.rgba[i], done.rgba[i + 1], done.rgba[i + 2]] };
        assert_eq!(at(216, 90), [0x1f, 0x9d, 0x4d], "la marca verde");
        assert!(at(30, 100)[1] < 60, "la captura se oscurece detrás");
        p.size = [288, 211];
        p.scale = 1.0;
        for (at, part) in [((140, 100), Part::Thumb), ((264, 24), Part::Close), ((70, 186), Part::Copy), ((216, 186), Part::Edit)] {
            assert!(p.at(POINT { x: at.0, y: at.1 }) == Some(part));
        }
    }
}
