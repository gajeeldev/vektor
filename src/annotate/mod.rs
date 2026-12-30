//! Herramientas y dibujo de anotaciones. Las coordenadas son píxeles de la imagen.

use rune::tok::{Family, TextStyle};
use rune::{Color, El, LineCap, Shape, canvas, el, text};

pub const COLORS: [u32; 6] = [0xff3b30, 0xffcc00, 0x34c759, 0x0a84ff, 0xffffff, 0x111111];
pub const FONTS: [(&str, Family); 4] = [
    ("Inter", Family::Sans),
    ("Segoe UI", Family::Named("Segoe UI")),
    ("Georgia", Family::Named("Georgia")),
    ("Mono", Family::SystemMono),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Pan,
    Crop,
    Text,
    Rect,
    Ellipse,
    Arrow,
    Line,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub color: u32,
    pub width: f32,
    pub font: usize,
    pub size: f32,
}

impl Default for Style {
    fn default() -> Self { Style { color: COLORS[0], width: 4.0, font: 0, size: 32.0 } }
}

impl Style {
    pub fn text(&self, zoom: f32) -> TextStyle {
        TextStyle { family: FONTS[self.font].1, ..TextStyle::new(self.size * zoom, 600.0) }
    }

    pub fn ink(&self) -> Color { Color::srgb(self.color) }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Shape { tool: Tool, a: [f32; 2], b: [f32; 2] },
    Text { at: [f32; 2], text: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Annotation {
    pub kind: Kind,
    pub style: Style,
}

impl Annotation {
    pub fn shifted(&self, dx: f32, dy: f32) -> Annotation {
        let mv = |p: [f32; 2]| [p[0] + dx, p[1] + dy];
        let kind = match &self.kind {
            Kind::Shape { tool, a, b } => Kind::Shape { tool: *tool, a: mv(*a), b: mv(*b) },
            Kind::Text { at, text } => Kind::Text { at: mv(*at), text: text.clone() },
        };
        Annotation { kind, style: self.style }
    }
}

/// Con Mayús: cuadrado o círculo, y líneas cada 45°.
pub fn constrain(tool: Tool, a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    if matches!(tool, Tool::Line | Tool::Arrow) {
        let step = std::f32::consts::FRAC_PI_4;
        let angle = (dy.atan2(dx) / step).round() * step;
        let len = dx.hypot(dy);
        [a[0] + len * angle.cos(), a[1] + len * angle.sin()]
    } else {
        let side = dx.abs().max(dy.abs());
        [a[0] + side.copysign(dx), a[1] + side.copysign(dy)]
    }
}

pub fn rect_of(a: [f32; 2], b: [f32; 2]) -> [f32; 4] {
    [a[0].min(b[0]), a[1].min(b[1]), (a[0] - b[0]).abs(), (a[1] - b[1]).abs()]
}

/// La capa de anotaciones, del tamaño de la imagen a `zoom`. La pantalla y el archivo guardado
/// usan esta misma función, así que coinciden.
pub fn layer<'a>(items: impl Iterator<Item = &'a Annotation>, size: [f32; 2], zoom: f32) -> El {
    let (w, h) = (size[0] * zoom, size[1] * zoom);
    let mut root = el().size(w, h).clip_rounded(0.0);
    let mut shape = Shape::new();
    let mut pending = false;
    // Se respeta el orden en que se dibujaron, también entre formas y textos.
    for item in items {
        match &item.kind {
            Kind::Shape { tool, a, b } => {
                let at = |p: [f32; 2]| [p[0] * zoom, p[1] * zoom];
                shape = draw(shape, *tool, at(*a), at(*b), item.style.width * zoom, item.style.ink());
                pending = true;
            }
            Kind::Text { at, text: content } => {
                if pending {
                    root = root.child(canvas(std::mem::take(&mut shape)).size(w, h).absolute(0.0, 0.0));
                    pending = false;
                }
                root = root.child(
                    text(content.as_str())
                        .font(item.style.text(zoom))
                        .color(item.style.ink())
                        .nowrap()
                        .absolute(at[0] * zoom, at[1] * zoom),
                );
            }
        }
    }
    if pending {
        root = root.child(canvas(shape).size(w, h).absolute(0.0, 0.0));
    }
    root
}

fn draw(shape: Shape, tool: Tool, a: [f32; 2], b: [f32; 2], width: f32, ink: Color) -> Shape {
    let [x, y, w, h] = rect_of(a, b);
    match tool {
        Tool::Rect => {
            let points = vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x, y]];
            shape.stroke(points, width, ink)
        }
        Tool::Ellipse => {
            let steps = ((w + h) / 6.0).clamp(48.0, 360.0) as usize;
            let points: Vec<[f32; 2]> = (0..=steps)
                .map(|i| {
                    let t = i as f32 / steps as f32 * std::f32::consts::TAU;
                    [x + w / 2.0 * (1.0 + t.cos()), y + h / 2.0 * (1.0 + t.sin())]
                })
                .collect();
            shape.stroke(points, width, ink)
        }
        Tool::Arrow => {
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let len = dx.hypot(dy);
            if len < 0.5 {
                return shape;
            }
            let (ux, uy) = (dx / len, dy / len);
            let head = (width * 4.5).min(len);
            let half = head * 0.45;
            let base = [b[0] - ux * head, b[1] - uy * head];
            let shaft = [b[0] - ux * head * 0.8, b[1] - uy * head * 0.8];
            let tip = vec![b, [base[0] - uy * half, base[1] + ux * half], [base[0] + uy * half, base[1] - ux * half]];
            shape.line(a, shaft, width, LineCap::Round, ink).fill(tip, ink)
        }
        Tool::Line => shape.line(a, b, width, LineCap::Round, ink),
        Tool::Pan | Tool::Crop | Tool::Text => shape,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shift_makes_squares_and_straight_lines() {
        assert_eq!(constrain(Tool::Rect, [10.0, 10.0], [30.0, 5.0]), [30.0, -10.0]);
        let p = constrain(Tool::Line, [0.0, 0.0], [100.0, 4.0]);
        assert!(p[0] > 100.0 && p[1].abs() < 0.001, "{p:?}");
    }

    #[test]
    fn rects_normalise_and_items_shift() {
        assert_eq!(rect_of([8.0, 2.0], [3.0, 6.0]), [3.0, 2.0, 5.0, 4.0]);
        let kind = Kind::Shape { tool: Tool::Line, a: [5.0, 5.0], b: [9.0, 9.0] };
        let moved = Annotation { kind, style: Style::default() }.shifted(-5.0, 1.0);
        assert_eq!(moved.kind, Kind::Shape { tool: Tool::Line, a: [0.0, 6.0], b: [4.0, 10.0] });
    }
}
