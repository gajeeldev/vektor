//! Iconos de trazo de 18×18, dibujados con rutas SVG.

use rune::{Color, El, LineCap, Shape, canvas};

pub const OPEN: &str = "M2 14V4h5l2 2h7v8z";
pub const PREV: &str = "M11 4L6 9l5 5";
pub const NEXT: &str = "M7 4l5 5-5 5";
pub const PAN: &str = "M9 2v14M2 9h14M7 4l2-2 2 2M7 14l2 2 2-2M4 7L2 9l2 2M14 7l2 2-2 2";
pub const CROP: &str = "M5 1v12h12M1 5h12v12";
pub const TEXT: &str = "M4 5V3h10v2M9 3v12M7 15h4";
pub const RECT: &str = "M3 4h12v10H3z";
pub const ELLIPSE: &str = "M2 9C2 5 5 3.5 9 3.5S16 5 16 9s-3 5.5-7 5.5S2 13 2 9z";
pub const ARROW: &str = "M3 15L15 3M8 3h7v7";
pub const LINE: &str = "M3 15L15 3";
pub const UNDO: &str = "M6 3L3 6l3 3M3 6h7c3 0 5 2 5 4.5S13 15 10 15H6";
pub const REDO: &str = "M12 3l3 3-3 3M15 6H8c-3 0-5 2-5 4.5S5 15 8 15h4";
pub const COPY: &str = "M6 6h9v9H6zM3 12V3h9";
pub const CHECK: &str = "M3.5 9.5L7.5 13.5L14.5 5";
pub const CLOSE: &str = "M4.5 4.5l9 9M13.5 4.5l-9 9";
pub const SAVE: &str = "M3 3h10l2 2v10H3zM6 3v4h5V3M6 15v-5h6v5";
pub const REGION: &str = "M3 6V3h3M12 3h3v3M15 12v3h-3M6 15H3v-3M9 7v4M7 9h4";
pub const PLAY: &str = "M5 3l10 6-10 6z";
pub const PAUSE: &str = "M6 3v12M12 3v12";
pub const SOUND: &str = "M3 7v4h3l4 3V4L6 7zM12.5 6.5c1.5 1.5 1.5 3.500 0 5";
pub const MUTE: &str = "M3 7v4h3l4 3V4L6 7zM12.5 7l4 4M16.5 7l-4 4";
pub const SETTINGS: &str = "M2 5h8M14 5h2M10 3v4h4V3zM2 13h2M8 13h8M4 11v4h4v-4z";
pub const FULL: &str = "M3 7V3h4M11 3h4v4M15 11v4h-4M7 15H3v-4";

pub fn icon(path: &str, color: Color) -> El {
    canvas(Shape::new().stroke_svg(path, 1.6, LineCap::Round, color)).size(18.0, 18.0)
}
