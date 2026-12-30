//! Actualizaciones: busca la última versión en GitHub, la descarga, comprueba su suma y lanza el
//! instalador en silencio. Usa el `curl` que trae Windows, que ya valida los certificados.

use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::Mutex;

#[cfg(windows)]
mod win32;

const RELEASES: &str = "https://github.com/gajeeldev/vektor/releases";
pub const CURRENT: &str = env!("CARGO_PKG_VERSION");

/// Una versión nueva, ya descargada y comprobada.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ready {
    pub version: String,
    setup: PathBuf,
    sha256: String,
}

/// Lo que se abre al terminar de instalar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reopen {
    Window,
    Background,
    Nothing,
}

/// Si esta copia la puso el instalador. Las demás, como las compiladas a mano, no se tocan.
pub fn installed() -> bool {
    let exe = std::env::current_exe().unwrap_or_default();
    cfg!(windows) && exe.with_file_name("unins000.exe").is_file()
}

/// Bloquea mientras consulta y descarga, así que se llama desde un hilo propio. `Ok(None)` si
/// esta es la última versión.
pub fn check() -> Result<Option<Ready>, String> {
    // La búsqueda automática y la de la bandeja no deben escribir el mismo archivo a la vez.
    static ONE: Mutex<()> = Mutex::new(());
    let _guard = ONE.lock().unwrap_or_else(|e| e.into_inner());

    // `latest` redirige a la etiqueta de la última versión publicada.
    let page = curl(&["-o", "NUL", "-w", "%{redirect_url}", &format!("{RELEASES}/latest")])?;
    let version = tagged(&page).ok_or("GitHub no indica cuál es la última versión")?;
    let dir = std::env::temp_dir().join("vektor-update");
    if !newer(version, CURRENT) {
        let _ = std::fs::remove_dir_all(&dir);
        return Ok(None);
    }
    let name = format!("VektorSetup-{version}.exe");
    let url = format!("{RELEASES}/download/v{version}/{name}");
    let sums = curl(&["-L", &format!("{url}.sha256")])?;
    let sha256 = checksum(&sums).ok_or("la suma de comprobación no es válida")?;
    let ready = Ready { version: version.into(), setup: dir.join(&name), sha256 };
    if verify(&ready).is_err() {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let setup = ready.setup.to_str().ok_or("la carpeta temporal tiene un nombre no válido")?;
        curl(&["-L", "-o", setup, &url])?;
        verify(&ready).inspect_err(|_| {
            let _ = std::fs::remove_file(&ready.setup);
        })?;
    }
    Ok(Some(ready))
}

/// Lanza el instalador, que cierra este Vektor, instala y abre lo que diga `reopen`.
pub fn launch(ready: &Ready, reopen: Reopen) -> Result<Child, String> {
    // Otra vez, por si el archivo cambió desde que se descargó.
    verify(ready)?;
    let reopen = match reopen {
        Reopen::Window => "window",
        Reopen::Background => "background",
        Reopen::Nothing => "nothing",
    };
    std::process::Command::new(&ready.setup)
        .args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"])
        .arg(format!("/RELAUNCH={reopen}"))
        .spawn()
        .map_err(|e| e.to_string())
}

/// Espera al instalador. Si todo va bien no vuelve, porque para entonces este proceso ya terminó.
pub fn wait(mut setup: Child) -> Result<(), String> {
    let status = setup.wait().map_err(|e| e.to_string())?;
    if status.success() { Ok(()) } else { Err(format!("el instalador terminó con {status}")) }
}

fn verify(ready: &Ready) -> Result<(), String> {
    let bytes = std::fs::read(&ready.setup).map_err(|e| e.to_string())?;
    if sha256(&bytes)? == ready.sha256 { Ok(()) } else { Err("la descarga no coincide con la publicada".into()) }
}

fn curl(args: &[&str]) -> Result<String, String> {
    let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
    let mut command = std::process::Command::new(Path::new(&root).join("System32").join("curl.exe"));
    command.args(["-q", "-fsS", "--proto", "=https", "--connect-timeout", "20", "--max-time", "900"]).args(args);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: sin una consola que parpadee.
        command.creation_flags(0x0800_0000);
    }
    let out = command.output().map_err(|e| format!("no se pudo usar curl: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    String::from_utf8(out.stdout).map_err(|_| "respuesta no válida".into())
}

/// La versión de `…/releases/tag/v1.2.3`.
fn tagged(url: &str) -> Option<&str> {
    let version = url.trim().strip_prefix(RELEASES)?.strip_prefix("/tag/v")?;
    parts(version).map(|_| version)
}

fn parts(version: &str) -> Option<[u32; 3]> {
    let mut numbers = version.split('.').map(|n| n.parse().ok().filter(|_| n.bytes().all(|b| b.is_ascii_digit())));
    let out = [numbers.next()??, numbers.next()??, numbers.next()??];
    numbers.next().is_none().then_some(out)
}

fn newer(version: &str, than: &str) -> bool { parts(version) > parts(than) }

/// La suma de una línea como las de `sha256sum`.
fn checksum(text: &str) -> Option<String> {
    let sum = text.split_whitespace().next()?.to_lowercase();
    (sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit())).then_some(sum)
}

#[cfg(windows)]
fn sha256(bytes: &[u8]) -> Result<String, String> {
    let hash = win32::sha256(bytes).ok_or("Windows no pudo calcular la suma")?;
    Ok(hash.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(not(windows))]
fn sha256(_: &[u8]) -> Result<String, String> { Err("solo disponible en Windows".into()) }

#[cfg(test)]
impl Ready {
    /// Una que no se puede instalar: el archivo no existe.
    pub fn fake() -> Ready { Ready { version: "99.0.0".into(), setup: "no-existe.exe".into(), sha256: String::new() } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number() {
        assert!(newer("0.10.0", "0.9.9") && newer("1.0.0", "0.99.0"));
        assert!(!newer("0.1.0", "0.1.0") && !newer("0.1.0", "0.2.0"));
        assert!(!newer("basura", "0.1.0") && !newer("1.0", "0.1.0") && !newer("1.0.+1", "0.1.0"));
    }

    #[test]
    fn only_our_releases_count() {
        assert_eq!(tagged("https://github.com/gajeeldev/vektor/releases/tag/v1.2.3\n"), Some("1.2.3"));
        assert_eq!(tagged("https://github.com/gajeeldev/vektor/releases/tag/v1.2.3/../x"), None);
        assert_eq!(tagged("https://example.com/releases/tag/v1.2.3"), None);
        assert_eq!(tagged(""), None);
    }

    #[test]
    fn a_changed_download_is_refused() {
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256(b"abc").unwrap(), abc);
        assert_eq!(checksum(&format!("{} *VektorSetup.exe\n", abc.to_uppercase())).as_deref(), Some(abc));
        assert_eq!(checksum("<html>"), None);
        let setup = std::env::temp_dir().join(format!("vektor-sum-{}", std::process::id()));
        std::fs::write(&setup, "abc").unwrap();
        let ready = Ready { version: "9.9.9".into(), setup: setup.clone(), sha256: abc.into() };
        assert!(verify(&ready).is_ok());
        std::fs::write(&setup, "abd").unwrap();
        assert!(verify(&ready).is_err() && launch(&ready, Reopen::Nothing).is_err());
        std::fs::remove_file(&setup).unwrap();
    }
}
