//! Vektor: visor de imágenes y video, anotación rápida y capturas de pantalla.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod annotate;
mod app;
mod capture;
mod core;
mod prefs;
mod ui;
mod update;
mod video;
mod viewer;

use std::path::{Path, PathBuf};
use std::time::Duration;

use app::{Intent, Vektor};
use capture::Mode;
use rune::{App, AppHandle, AppSpec, Tray, TrayEvent, TrayIcon, TrayItem, TraySpec, Tx};

const ID: &str = "dev.vektor.app";
const USAGE: &str = "uso: vektor [ruta] | --capture select|window|full | --background | --quit";

/// Lo que pide una línea de comandos.
enum Launch {
    Window(Option<PathBuf>),
    Capture(Mode),
    /// Solo la bandeja y los atajos: así arranca con Windows.
    Background,
    /// Cierra el Vektor abierto. Lo usa el instalador al actualizar.
    Quit,
}

impl Launch {
    fn parse(args: &[String], dir: Option<&Path>) -> Result<Launch, &'static str> {
        match args {
            [flag, rest @ ..] if flag == "--capture" => {
                rest.first().and_then(|m| Mode::parse(m)).map(Launch::Capture).ok_or(USAGE)
            }
            [flag, ..] if flag == "--background" => Ok(Launch::Background),
            [flag, ..] if flag == "--quit" => Ok(Launch::Quit),
            // La ruta es relativa a la carpeta de quien la escribió, no a la de este proceso.
            [path, ..] => Ok(Launch::Window(Some(dir.map_or_else(|| path.into(), |d| d.join(path))))),
            [] => Ok(Launch::Window(None)),
        }
    }

    fn run(self, s: &mut Vektor, tx: &mut Tx) {
        match self {
            Launch::Capture(mode) => s.capture(mode, tx),
            Launch::Background => {}
            Launch::Quit => {
                s.forget_update();
                quit(s, tx);
            }
            Launch::Window(path) => {
                s.show();
                if let Some(path) = path {
                    s.request(Intent::Open(path), tx);
                }
            }
        }
    }
}

/// Sale, o enseña la ventana si hay cambios sin guardar por los que preguntar.
fn quit(s: &mut Vektor, tx: &mut Tx) {
    s.request(Intent::Quit, tx);
    if s.pending.is_some() {
        s.show();
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let launch = match Launch::parse(&args, None) {
        Ok(launch) => launch,
        Err(usage) => {
            eprintln!("{usage}");
            std::process::exit(2);
        }
    };
    // Si Vektor ya está abierto, atiende él esta orden: solo uno puede tener los atajos.
    if !cfg!(feature = "snap") && !rune::single_instance(ID) {
        return;
    }
    let (windowless, capture) = match launch {
        Launch::Quit => return,
        Launch::Capture(mode) => (true, Some(mode)),
        Launch::Background => (true, None),
        Launch::Window(_) => (false, None),
    };
    #[cfg(windows)]
    rune::set_app_icon_resource(1);

    let spec = AppSpec {
        min_size: Some((900.0, 480.0)),
        setup: Some(app::setup),
        poll: Some(startup_poll),
        on_key: Some(app::on_key),
        ..AppSpec::new("Vektor", (1060.0, 620.0), Vektor::new, ui::view)
    };
    let mut app = App::new(spec)
        .args(if windowless { vec![] } else { args })
        .centered()
        .color_scheme(rune::ColorScheme::Dark)
        .keep_running()
        .release_gpu_when_closed()
        .on_close_request(app::on_close)
        .on_open_args(|s: &mut Vektor, launch, tx| {
            let args: Vec<String> = launch.args().iter().map(|a| a.to_string_lossy().into_owned()).collect();
            match Launch::parse(&args, launch.cwd()) {
                Ok(launch) => launch.run(s, tx),
                Err(usage) => s.say(usage, tx),
            }
        })
        .global_shortcut("Ctrl+PrintScreen", |s: &mut Vektor, tx| s.capture(Mode::Select, tx))
        .global_shortcut("Alt+PrintScreen", |s: &mut Vektor, tx| s.capture(Mode::Window, tx))
        .global_shortcut("PrintScreen", |s: &mut Vektor, tx| s.capture(Mode::Full, tx));
    if windowless {
        app = app.windowless();
    }
    let handle = app.handle();
    app.handle().update(move |s, tx| {
        s.app = Some(handle);
        s.window = !windowless;
        s.prefs = prefs::Prefs::load();
        if let Some(mode) = capture {
            s.capture(mode, tx);
        }
    });
    let tray = if cfg!(feature = "snap") { None } else { tray(app.handle()) };
    if !cfg!(feature = "snap") && update::installed() {
        watch(app.handle());
    }
    app.run();
    drop(tray);
}

/// Busca versiones nuevas al abrir, y cada pocas horas porque en la bandeja puede pasar días.
fn watch(app: AppHandle<Vektor>) {
    std::thread::spawn(move || {
        loop {
            let result = update::check();
            // Al arrancar con Windows la red puede tardar.
            let minutes = if result.is_err() { 10 } else { 6 * 60 };
            app.update(move |s, _| s.checked(result, false));
            std::thread::sleep(Duration::from_secs(minutes * 60));
        }
    });
}

/// El icono junto al reloj: Vektor sigue ahí al cerrar la ventana, atento a los atajos.
fn tray(app: AppHandle<Vektor>) -> Option<Tray> {
    let icon = TrayIcon::from_png(include_bytes!("../assets/vektor-16.png")).ok()?
        .with_representation(TrayIcon::from_png(include_bytes!("../assets/vektor-24.png")).ok()?)
        .with_representation(TrayIcon::from_png(include_bytes!("../assets/vektor-32.png")).ok()?);
    let item = |id: &str, label: &str| TrayItem::Action { id: id.into(), label: label.into(), enabled: true };
    let menu = vec![
        item("open", "Abrir Vektor"),
        TrayItem::Separator,
        item("select", "Capturar… (Ctrl+Impr Pant)"),
        item("window", "Ventana activa (Alt+Impr Pant)"),
        item("full", "Todas las pantallas (Impr Pant)"),
        TrayItem::Separator,
        item("settings", "Configuración…"),
        item("update", "Buscar actualizaciones"),
        item("quit", "Salir"),
    ];
    let spec = TraySpec::new(ID, "Vektor", icon).tooltip("Vektor: Ctrl+Impr Pant para capturar").menu(menu);
    let tray = Tray::new(spec, move |event| match event {
        TrayEvent::Activate { .. } => app.update(|s, _| s.show()),
        TrayEvent::Menu(id) => app.update(move |s, tx| match (id.as_str(), Mode::parse(&id)) {
            (_, Some(mode)) => s.capture(mode, tx),
            ("settings", _) => s.open_settings(),
            ("update", _) => {
                s.open_settings();
                s.check_update();
            }
            ("quit", _) => quit(s, tx),
            _ => s.show(),
        }),
        _ => {}
    });
    tray.map_err(|e| eprintln!("vektor: sin icono en la bandeja: {e}")).ok()
}

/// El primer `poll` abre el archivo de la línea de comandos: ya hay `Tx` y `Waker`.
fn startup_poll(s: &mut Vektor, now: f64, tx: &mut Tx) -> bool {
    let first = !std::mem::replace(&mut s.started, true);
    if first && let Some(path) = rune::extra_args().first() {
        s.request(Intent::Open(path.into()), tx);
    }
    app::poll(s, now, tx) || first
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_lines() {
        let parse = |args: &[&str]| Launch::parse(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>(), Some(Path::new("C:/x")));
        assert!(matches!(parse(&["--capture", "select"]), Ok(Launch::Capture(Mode::Select))));
        assert!(matches!(parse(&["--capture", "full"]), Ok(Launch::Capture(Mode::Full))));
        assert!(parse(&["--capture"]).is_err() && parse(&["--capture", "nada"]).is_err());
        assert!(matches!(parse(&["a.png"]), Ok(Launch::Window(Some(p))) if p == Path::new("C:/x/a.png")));
        assert!(matches!(parse(&["--background"]), Ok(Launch::Background)));
        assert!(matches!(parse(&["--quit"]), Ok(Launch::Quit)));
        assert!(matches!(parse(&[]), Ok(Launch::Window(None))));
    }
}

#[cfg(test)]
mod app_tests;
