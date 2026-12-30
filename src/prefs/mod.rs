//! Lo que el usuario elige en Configuración. Se guarda en el registro, en `HKCU\Software\Vektor`,
//! que el desinstalador borra.

use std::path::{Path, PathBuf};

#[cfg(windows)]
mod win32;

#[cfg(windows)]
const KEY: &str = "Software\\Vektor";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prefs {
    /// Sonar al capturar.
    pub sound: bool,
    /// Guardar cada captura en `folder` sin preguntar.
    pub auto_save: bool,
    pub folder: PathBuf,
}

impl Default for Prefs {
    fn default() -> Self { Prefs { sound: true, auto_save: false, folder: pictures().join("Vektor") } }
}

impl Prefs {
    #[cfg(windows)]
    pub fn load() -> Self { Self::load_from(KEY) }

    #[cfg(not(windows))]
    pub fn load() -> Self { Self::default() }

    pub fn save(&self) -> Result<(), String> {
        // Las pruebas no tocan las preferencias de quien las ejecuta.
        #[cfg(all(windows, not(test)))]
        self.save_to(KEY)?;
        Ok(())
    }

    #[cfg(windows)]
    fn load_from(key: &str) -> Self {
        let base = Self::default();
        let flag = |name, or: bool| win32::read(key, name).map_or(or, |v| v == "1");
        let folder = win32::read(key, "ShotFolder").filter(|f| !f.is_empty()).map_or(base.folder, PathBuf::from);
        Prefs { sound: flag("ShotSound", base.sound), auto_save: flag("ShotAutoSave", base.auto_save), folder }
    }

    #[cfg(windows)]
    fn save_to(&self, key: &str) -> Result<(), String> {
        let flag = |on: bool| if on { "1" } else { "0" };
        win32::write(key, "ShotSound", flag(self.sound))?;
        win32::write(key, "ShotAutoSave", flag(self.auto_save))?;
        win32::write(key, "ShotFolder", &self.folder.to_string_lossy())
    }
}

/// Un nombre libre en `folder` para `name`, que va sin extensión.
pub fn free_path(folder: &Path, name: &str) -> PathBuf {
    let numbered = (2..).map(|i| folder.join(format!("{name} ({i}).png")));
    std::iter::once(folder.join(format!("{name}.png"))).chain(numbered).find(|p| !p.exists()).expect("hay infinitos nombres")
}

/// Si Vektor arranca con Windows.
#[cfg(windows)]
pub fn startup() -> bool { win32::startup() }

#[cfg(windows)]
pub fn set_startup(on: bool) -> Result<(), String> { win32::set_startup(on) }

#[cfg(windows)]
fn pictures() -> PathBuf { win32::pictures().unwrap_or_else(home_pictures) }

#[cfg(not(windows))]
pub fn startup() -> bool { false }

#[cfg(not(windows))]
pub fn set_startup(_: bool) -> Result<(), String> { Err("solo disponible en Windows".into()) }

#[cfg(not(windows))]
fn pictures() -> PathBuf { home_pictures() }

fn home_pictures() -> PathBuf { std::env::home_dir().unwrap_or_default().join("Pictures") }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(windows)]
    fn choices_survive_a_restart() {
        let key = format!("Software\\Vektor-prueba-{}", std::process::id());
        assert_eq!(Prefs::load_from(&key), Prefs::default());
        let mine = Prefs { sound: false, auto_save: true, folder: "D:\\Capturas ñ".into() };
        mine.save_to(&key).unwrap();
        let read = Prefs::load_from(&key);
        win32::forget(&key);
        assert_eq!(read, mine);
        assert_eq!(Prefs::load_from(&key), Prefs::default());
    }

    #[test]
    fn names_are_never_reused() {
        let dir = std::env::temp_dir().join(format!("vektor-names-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // Un punto en el nombre no es una extensión.
        assert_eq!(free_path(&dir, "paint.net"), dir.join("paint.net.png"));
        std::fs::write(dir.join("paint.net.png"), "").unwrap();
        assert_eq!(free_path(&dir, "paint.net"), dir.join("paint.net (2).png"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
