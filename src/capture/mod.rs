//! Captura de pantalla. En Windows usa GDI, con ventanas propias para elegir qué
//! capturar y para la vista previa.

use std::path::PathBuf;

use crate::core::image::Img;

#[cfg(windows)]
mod win32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Enseña el selector: pantalla, ventana o zona.
    Select,
    /// La ventana activa.
    Window,
    /// Todas las pantallas.
    Full,
}

/// Una captura y el nombre con que se propone guardarla, sin extensión.
pub struct Shot {
    pub img: Img,
    pub name: String,
    /// Dónde se guardó sola, si esa opción está activa.
    pub saved: Option<PathBuf>,
}

/// Lo que se hizo con la vista previa. Copiar no sale de ella.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    View,
    Edit,
    Dismiss,
}

impl Mode {
    pub fn parse(s: &str) -> Option<Mode> {
        Some(match s {
            "select" | "region" => Mode::Select,
            "window" | "ventana" => Mode::Window,
            "full" | "pantalla" => Mode::Full,
            _ => return None,
        })
    }
}

/// Bloquea hasta tener la captura, así que se llama desde un hilo propio. `Ok(None)` si se
/// cancela. Si Vektor está delante, se minimiza mientras tanto.
#[cfg(windows)]
pub fn take(mode: Mode, sound: bool) -> Result<Option<Shot>, String> { win32::take(mode, sound) }

#[cfg(not(windows))]
pub fn take(_: Mode, _: bool) -> Result<Option<Shot>, String> { Err("la captura solo está disponible en Windows".into()) }

/// Enseña la captura en una esquina y bloquea hasta que se elija algo, en un hilo propio.
#[cfg(windows)]
pub fn preview(img: Img) -> Choice { win32::preview::show(img) }

#[cfg(not(windows))]
pub fn preview(_: Img) -> Choice { Choice::View }

/// Vuelve a poner la ventana de Vektor delante si `take` la minimizó.
#[cfg(windows)]
pub fn bring_back() { win32::bring_back() }

#[cfg(not(windows))]
pub fn bring_back() {}
