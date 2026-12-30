//! El selector: congela la pantalla y resalta lo que hay bajo el ratón. Un clic lo captura y
//! arrastrar captura una zona. Los botones lo limitan a pantallas, ventanas o zonas.

use std::cell::RefCell;

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, VK_ESCAPE};

use super::gdi::{ACCENT, Bitmap, font, inside, label, panel, rect};
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    /// La ventana bajo el ratón, o la pantalla si no hay ninguna; arrastrando, una zona.
    Auto,
    Screen,
    Window,
    Zone,
}

/// Trazos en una cuadrícula de 18×18.
type Icon = &'static [&'static [[f32; 2]]];

const SCREEN: Icon = &[&[[2.0, 3.0], [16.0, 3.0], [16.0, 12.0], [2.0, 12.0], [2.0, 3.0]], &[[9.0, 12.0], [9.0, 15.5]], &[[6.0, 15.5], [12.0, 15.5]]];
const WINDOW: Icon = &[&[[2.0, 3.0], [16.0, 3.0], [16.0, 15.0], [2.0, 15.0], [2.0, 3.0]], &[[2.0, 6.7], [16.0, 6.7]]];
const ZONE: Icon = &[
    &[[2.5, 6.0], [2.5, 2.5], [6.0, 2.5]],
    &[[12.0, 2.5], [15.5, 2.5], [15.5, 6.0]],
    &[[15.5, 12.0], [15.5, 15.5], [12.0, 15.5]],
    &[[6.0, 15.5], [2.5, 15.5], [2.5, 12.0]],
    &[[9.0, 6.5], [9.0, 11.5]],
    &[[6.5, 9.0], [11.5, 9.0]],
];

/// En el orden de los botones. Las teclas 1, 2 y 3 también los eligen.
const PICKS: [(Pick, &str, Icon); 3] = [(Pick::Screen, "Pantalla", SCREEN), (Pick::Window, "Ventana", WINDOW), (Pick::Zone, "Zona", ZONE)];

struct Picker {
    w: i32,
    h: i32,
    bright: Bitmap,
    dim: Bitmap,
    pick: Pick,
    screens: Vec<[i32; 4]>,
    /// De delante hacia atrás.
    windows: Vec<[i32; 4]>,
    scale: f32,
    bar: [i32; 4],
    start: Option<POINT>,
    cursor: POINT,
    result: Option<(Pick, [i32; 4])>,
}

thread_local! {
    static PICKER: RefCell<Option<Picker>> = const { RefCell::new(None) };
}

impl Picker {
    fn button(&self, i: usize) -> [i32; 4] {
        let [l, t, r, b] = self.bar;
        let pad = (6.0 * self.scale) as i32;
        let w = (r - l - pad) / 3;
        let x = l + pad + w * i as i32;
        [x, t + pad, x + w - pad, b - pad]
    }

    fn button_at(&self, p: POINT) -> Option<usize> { (0..3).find(|&i| inside(self.button(i), p)) }

    /// Si se está arrastrando una zona, y no solo haciendo clic con pulso.
    fn dragging(&self) -> bool {
        let far = |s: POINT| (s.x - self.cursor.x).abs() > 3 || (s.y - self.cursor.y).abs() > 3;
        matches!(self.pick, Pick::Auto | Pick::Zone) && self.start.is_some_and(far)
    }

    /// Lo que se capturaría ahora mismo, y a qué botón corresponde.
    fn found(&self) -> Option<(Pick, [i32; 4])> {
        let c = self.cursor;
        if let Some(s) = self.start.filter(|_| self.dragging()) {
            return Some((Pick::Zone, [s.x.min(c.x), s.y.min(c.y), s.x.max(c.x), s.y.max(c.y)]));
        }
        if self.start.is_none() && inside(self.bar, c) {
            return None;
        }
        let at = |kind: Pick, list: &[[i32; 4]]| list.iter().find(|r| inside(**r, c)).map(|r| (kind, *r));
        match self.pick {
            Pick::Auto => at(Pick::Window, &self.windows).or_else(|| at(Pick::Screen, &self.screens)),
            Pick::Screen => at(Pick::Screen, &self.screens),
            Pick::Window => at(Pick::Window, &self.windows),
            Pick::Zone => None,
        }
    }

    fn target(&self) -> Option<[i32; 4]> { self.found().map(|(_, r)| r) }

    /// Suelta el botón del ratón: `true` si ya hay algo elegido.
    fn release(&mut self) -> bool {
        if self.start.is_some() {
            // Una zona de un par de píxeles de ancho es un resbalón: se puede volver a intentar.
            self.result = self.found().filter(|(_, r)| r[2] - r[0] > 3 && r[3] - r[1] > 3);
            self.start = None;
        }
        self.result.is_some()
    }

    /// Las guías que cruzan la pantalla por el ratón, donde se puede trazar una zona.
    fn guides(&self) -> bool {
        matches!(self.pick, Pick::Auto | Pick::Zone) && (self.start.is_some() || !inside(self.bar, self.cursor))
    }

    /// Fija un modo, o vuelve al automático si ya estaba fijado. Con una sola pantalla no hay nada más que elegir: `true` si ya está.
    fn choose(&mut self, i: usize) -> bool {
        let pick = PICKS[i].0;
        self.pick = if self.pick == pick { Pick::Auto } else { pick };
        self.start = None;
        if self.pick == Pick::Screen && self.screens.len() == 1 {
            self.result = Some((Pick::Screen, self.screens[0]));
        }
        self.result.is_some()
    }
}

/// `Ok(None)` si se cancela con Esc o clic derecho. El rectángulo es relativo a `screen`.
pub fn select(screen: &Screen, screens: Vec<[i32; 4]>, windows: Vec<[i32; 4]>) -> Result<Option<(Pick, [i32; 4])>, String> {
    let dimmed: Vec<u8> = screen.bgra.iter().map(|&v| (u16::from(v) * 45 / 100) as u8).collect();
    let mut cursor = POINT { x: 0, y: 0 };
    // SAFETY: `cursor` vive durante la llamada.
    let scale = unsafe {
        GetCursorPos(&mut cursor);
        gdi::scale_at(cursor)
    };
    let cursor = POINT { x: cursor.x - screen.x, y: cursor.y - screen.y };
    let here = screens.iter().copied().find(|r| inside(*r, cursor)).unwrap_or([0, 0, screen.w, screen.h]);
    let (w, h) = ((372.0 * scale) as i32, (46.0 * scale) as i32);
    let left = (here[0] + here[2] - w) / 2;
    let top = here[1] + (24.0 * scale) as i32;
    let picker = Picker {
        w: screen.w,
        h: screen.h,
        bright: Bitmap::new(screen.w, screen.h, &screen.bgra),
        dim: Bitmap::new(screen.w, screen.h, &dimmed),
        pick: Pick::Auto,
        screens,
        windows,
        scale,
        bar: [left, top, left + w, top + h],
        start: None,
        cursor,
        result: None,
    };
    PICKER.set(Some(picker));
    // SAFETY: la ventana y sus mensajes viven en este hilo.
    let opened = unsafe {
        let hwnd = gdi::popup("VektorSelect", Some(proc), IDC_CROSS, WS_EX_TOPMOST | WS_EX_TOOLWINDOW, [screen.x, screen.y, screen.w, screen.h]);
        if !hwnd.is_null() {
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
            gdi::pump();
        }
        !hwnd.is_null()
    };
    let result = PICKER.take().and_then(|p| p.result);
    if opened { Ok(result) } else { Err("no se pudo abrir el selector".into()) }
}

fn with<R>(f: impl FnOnce(&mut Picker) -> R) -> Option<R> { PICKER.with_borrow_mut(|p| p.as_mut().map(f)) }

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // Ninguna llamada a Win32 que envíe mensajes ocurre con PICKER prestado.
    // SAFETY: Windows pasa un HWND válido y todo corre en el hilo de la ventana.
    unsafe {
        match msg {
            WM_LBUTTONDOWN => {
                let (done, drag) = with(|p| {
                    p.cursor = gdi::point(lp);
                    if let Some(i) = p.button_at(p.cursor) {
                        return (p.choose(i), false);
                    }
                    p.start = (!inside(p.bar, p.cursor)).then_some(p.cursor);
                    (false, p.start.is_some())
                })
                .unwrap_or((true, false));
                if drag {
                    SetCapture(hwnd);
                }
                if done { DestroyWindow(hwnd) } else { InvalidateRect(hwnd, null(), 0) };
            }
            WM_MOUSEMOVE => {
                let changed = with(|p| {
                    let before = (p.target(), p.button_at(p.cursor));
                    p.cursor = gdi::point(lp);
                    p.guides() || before != (p.target(), p.button_at(p.cursor))
                });
                if changed == Some(true) {
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            WM_LBUTTONUP => {
                let done = with(|p| {
                    p.cursor = gdi::point(lp);
                    p.release()
                });
                ReleaseCapture();
                if done == Some(true) { DestroyWindow(hwnd) } else { InvalidateRect(hwnd, null(), 0) };
            }
            WM_RBUTTONDOWN => {
                DestroyWindow(hwnd);
            }
            WM_KEYDOWN if wp == VK_ESCAPE as usize => {
                DestroyWindow(hwnd);
            }
            WM_KEYDOWN if (0x31..=0x33).contains(&wp) => {
                ReleaseCapture();
                let done = with(|p| p.choose(wp - 0x31));
                if done == Some(true) { DestroyWindow(hwnd) } else { InvalidateRect(hwnd, null(), 0) };
            }
            WM_SETCURSOR => {
                let cross = with(|p| p.guides());
                SetCursor(LoadCursorW(null_mut(), if cross == Some(true) { IDC_CROSS } else { IDC_HAND }));
                return 1;
            }
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                let dc = BeginPaint(hwnd, &mut ps);
                with(|p| gdi::buffered(dc, p.w, p.h, |mem| paint(mem, p)));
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
unsafe fn paint(mem: HDC, p: &Picker) {
    // SAFETY: lo garantiza quien llama; los mapas de bits de `p` siguen vivos.
    unsafe {
        BitBlt(mem, 0, 0, p.w, p.h, p.dim.dc, 0, 0, SRCCOPY);
        if let Some([l, t, r, b]) = p.target() {
            BitBlt(mem, l, t, r - l, b - t, p.bright.dc, l, t, SRCCOPY);
            let brush = CreateSolidBrush(ACCENT);
            // Por dentro, para que se vea también en ventanas a pantalla completa.
            FrameRect(mem, &rect([l, t, r, b]), brush);
            FrameRect(mem, &rect([l + 1, t + 1, r - 1, b - 1]), brush);
            DeleteObject(brush);
            let size = font(12.0 * p.scale, false);
            let (w, h) = ((96.0 * p.scale) as i32, (22.0 * p.scale) as i32);
            let y = if t >= h + 4 { t - h - 4 } else { t + 6 };
            let x = l.min(p.w - w).max(0);
            panel(mem, [x, y, x + w, y + h], 0x0020_2020, 0x0020_2020, 6.0 * p.scale);
            label(mem, [x, y, x + w, y + h], &format!("{} × {}", r - l, b - t), size, 0x00ff_ffff);
            DeleteObject(size);
        }
        if p.guides() {
            let pen = CreatePen(PS_DOT, 1, 0x00ff_ffff);
            let old = SelectObject(mem, pen);
            SetBkMode(mem, OPAQUE as i32);
            SetBkColor(mem, 0x0040_4040);
            for line in [[POINT { x: 0, y: p.cursor.y }, POINT { x: p.w, y: p.cursor.y }], [POINT { x: p.cursor.x, y: 0 }, POINT { x: p.cursor.x, y: p.h }]] {
                Polyline(mem, line.as_ptr(), 2);
            }
            SelectObject(mem, old);
            DeleteObject(pen);
        }
        if p.start.is_some() {
            return;
        }
        // En automático se ilumina el botón de lo que está resaltado.
        let lit = if p.pick == Pick::Auto { p.found().map(|(kind, _)| kind) } else { Some(p.pick) };
        panel(mem, p.bar, 0x002a_211e, 0x0050_433d, 14.0 * p.scale);
        let face = font(14.0 * p.scale, true);
        for (i, (pick, name, icon)) in PICKS.into_iter().enumerate() {
            let r = p.button(i);
            let fill = if Some(pick) == lit {
                ACCENT
            } else if inside(r, p.cursor) {
                0x0050_433d
            } else {
                0x002a_211e
            };
            panel(mem, r, fill, fill, 9.0 * p.scale);
            // Icono y texto, centrados juntos.
            let (side, gap) = ((18.0 * p.scale) as i32, (8.0 * p.scale) as i32);
            let x = (r[0] + r[2] - side - gap - gdi::width(mem, name, face)) / 2;
            draw_icon(mem, icon, [x, (r[1] + r[3] - side) / 2, side]);
            let text = x + side + gap;
            label(mem, [text, r[1], text + gdi::width(mem, name, face), r[3]], name, face, 0x00ff_ffff);
        }
        DeleteObject(face);
    }
}

/// # Safety
/// `mem` debe ser un DC válido.
unsafe fn draw_icon(mem: HDC, icon: Icon, at: [i32; 3]) {
    // SAFETY: lo garantiza quien llama; el lápiz se libera tras quitarlo del DC.
    unsafe {
        gdi::smooth(mem, at, |dc, big| {
            let k = big as f32 / 18.0;
            let pen = CreatePen(PS_SOLID, (1.6 * k) as i32, 0x00ff_ffff);
            let old = SelectObject(dc, pen);
            for stroke in icon {
                let points: Vec<POINT> = stroke.iter().map(|p| POINT { x: (p[0] * k) as i32, y: (p[1] * k) as i32 }).collect();
                Polyline(dc, points.as_ptr(), points.len() as i32);
            }
            SelectObject(dc, old);
            DeleteObject(pen);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picker() -> Picker {
        let bgra: Vec<u8> = (0..500 * 900).flat_map(|i| [200, (i / 900 / 2) as u8, (i % 900 / 4) as u8, 0]).collect();
        let dim: Vec<u8> = bgra.iter().map(|v| v / 2).collect();
        Picker {
            w: 900,
            h: 500,
            bright: Bitmap::new(900, 500, &bgra),
            dim: Bitmap::new(900, 500, &dim),
            pick: Pick::Auto,
            screens: vec![[0, 0, 450, 500], [450, 0, 900, 500]],
            windows: vec![[100, 150, 500, 400], [50, 100, 800, 480]],
            scale: 1.0,
            bar: [264, 24, 636, 70],
            start: None,
            cursor: POINT { x: 300, y: 300 },
            result: None,
        }
    }

    #[test]
    fn targets_follow_the_mode() {
        let mut p = picker();
        assert!(!p.choose(2));
        assert_eq!(p.target(), None, "sin arrastrar no hay zona");
        p.start = Some(POINT { x: 350, y: 120 });
        assert_eq!(p.target(), Some([300, 120, 350, 300]));
        assert!(!p.choose(1));
        assert_eq!(p.target(), Some([100, 150, 500, 400]), "la ventana de delante");
        p.cursor = POINT { x: 700, y: 300 };
        assert_eq!(p.target(), Some([50, 100, 800, 480]));
        assert!(!p.choose(0), "con dos pantallas hay que elegir");
        assert_eq!(p.target(), Some([450, 0, 900, 500]));
        p.cursor = POINT { x: 300, y: 40 };
        assert_eq!((p.target(), p.button_at(p.cursor)), (None, Some(0)), "los botones no se capturan");
        p.screens.truncate(1);
        p.pick = Pick::Auto;
        assert!(p.choose(0) && p.result == Some((Pick::Screen, [0, 0, 450, 500])));
    }

    #[test]
    fn by_itself_it_follows_the_mouse() {
        let mut p = picker();
        assert_eq!(p.target(), Some([100, 150, 500, 400]), "la ventana de delante");
        p.cursor = POINT { x: 20, y: 20 };
        assert_eq!(p.target(), Some([0, 0, 450, 500]), "sin ventana, la pantalla");
        // Un clic con pulso captura lo resaltado.
        p.start = Some(POINT { x: 22, y: 19 });
        assert!(p.release() && p.result == Some((Pick::Screen, [0, 0, 450, 500])));
        // Arrastrar captura la zona, aunque empiece sobre una ventana.
        p.start = Some(POINT { x: 300, y: 300 });
        p.cursor = POINT { x: 340, y: 380 };
        assert!(p.release() && p.result == Some((Pick::Zone, [300, 300, 340, 380])));
        // Una raya no es una zona.
        p.start = Some(POINT { x: 300, y: 300 });
        p.cursor = POINT { x: 340, y: 301 };
        assert!(!p.release() && p.start.is_none());
        p.choose(1);
        p.choose(1);
        assert!(p.pick == Pick::Auto, "pulsar otra vez vuelve al automático");
    }

    #[test]
    fn paints_the_target_bright() {
        let p = picker();
        // SAFETY: `paint` recibe el DC que crea `drawn`.
        let img = gdi::drawn(p.w, p.h, |dc| unsafe { paint(dc, &p) }, "select");
        let at = |x: usize, y: usize| img.rgba[(y * 900 + x) * 4 + 2];
        assert_eq!((at(320, 320), at(700, 450)), (200, 100));
    }
}
