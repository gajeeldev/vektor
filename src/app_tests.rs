//! La aplicación completa, sin ventana: entrada simulada y estado resultante.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rune::{App, AppSpec, Env, Key, KeyEvent, Mods, Runtime, WheelEvent};

use crate::annotate::{Kind, Tool};
use crate::app::{self, Media, Vektor};
use crate::core::image::{self, Img};
use crate::capture::Shot;
use crate::update::Ready;

const SIZE: (f32, f32) = (1100.0, 720.0);

fn start(shot: Option<Img>) -> Runtime<Vektor> {
    let spec = AppSpec {
        setup: Some(app::setup),
        poll: Some(app::poll),
        on_key: Some(app::on_key),
        ..AppSpec::new("Vektor", SIZE, Vektor::new, crate::ui::view)
    };
    let init = move || {
        let mut s = Vektor::new();
        if let Some(img) = shot {
            s.media = Media::Picture(Box::new(app::Picture::new(img, false)));
        }
        s
    };
    let mut rt = App::new_with(spec, init).on_close_request(app::on_close).headless_runtime(SIZE, Env::new(true, 1.0));
    rt.frame(0.0);
    rt
}

fn white(w: u32, h: u32) -> Img { Img::new(w, h, vec![255; (w * h * 4) as usize]) }

fn frames(rt: &mut Runtime<Vektor>, n: usize) {
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

/// Espera a los hilos de trabajo.
fn wait(rt: &mut Runtime<Vektor>, what: &str, done: impl Fn(&Vektor) -> bool) {
    let limit = Instant::now() + Duration::from_secs(20);
    while !done(&rt.state) {
        assert!(Instant::now() < limit, "no llegó: {what} ({:?})", rt.state.status);
        std::thread::sleep(Duration::from_millis(5));
        rt.frame(1.0 / 60.0);
    }
    rt.frame(1.0 / 60.0);
}

fn key(rt: &mut Runtime<Vektor>, key: Key) {
    let cmd = matches!(key, Key::Command(_));
    rt.key(KeyEvent { key, mods: Mods { cmd, ctrl: cmd, ..Mods::default() } });
    rt.frame(1.0 / 60.0);
}

fn letter(rt: &mut Runtime<Vektor>, c: &str) { key(rt, Key::Text(c.into())) }

fn drag(rt: &mut Runtime<Vektor>, a: (f32, f32), b: (f32, f32)) {
    rt.pointer_move(a.0, a.1);
    rt.pointer_down(a.0, a.1);
    rt.pointer_move((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
    rt.pointer_move(b.0, b.1);
    rt.frame(1.0 / 60.0);
    rt.pointer_up(b.0, b.1);
    rt.frame(1.0 / 60.0);
}

fn items(rt: &Runtime<Vektor>) -> usize { rt.state.picture().unwrap().doc().items.len() }

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let dir = std::env::temp_dir().join(format!("vektor-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }

    fn image(&self, name: &str, w: u32, h: u32) -> PathBuf {
        let path = self.0.join(name);
        image::save(&path, w, h, &white(w, h).rgba).unwrap();
        path
    }
}

impl Drop for Dir {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

fn open(rt: &mut Runtime<Vektor>, path: &Path) {
    rt.drop_files(vec![path.to_path_buf()], Some((500.0, 300.0)));
    let expected = path.to_path_buf();
    wait(rt, "imagen abierta", move |s| s.path.as_ref() == Some(&expected) && !s.files.is_empty());
}

#[test]
fn drop_then_arrows_walk_the_folder() {
    let dir = Dir::new("walk");
    let paths = ["a1.png", "a2.bmp", "a10.webp"].map(|n| dir.image(n, 40, 30));
    std::fs::write(dir.0.join("notas.txt"), "x").unwrap();
    let mut rt = start(None);
    open(&mut rt, &paths[0]);
    assert_eq!(rt.state.files, paths);
    for (k, expected) in [(Key::Right, 1), (Key::Right, 2), (Key::Right, 0), (Key::Left, 2)] {
        key(&mut rt, k);
        let path = paths[expected].clone();
        wait(&mut rt, "siguiente", move |s| s.path.as_ref() == Some(&path) && s.picture().is_some());
    }
}

#[test]
fn a_broken_file_is_reported_and_can_be_skipped() {
    let dir = Dir::new("broken");
    let bad = dir.0.join("a.png");
    std::fs::write(&bad, b"no es un png").unwrap();
    let good = dir.image("b.png", 10, 10);
    let mut rt = start(None);
    open(&mut rt, &bad);
    assert!(matches!(rt.state.media, Media::Empty) && rt.state.status.is_some());
    key(&mut rt, Key::Right);
    wait(&mut rt, "imagen buena", move |s| s.path.as_ref() == Some(&good) && s.picture().is_some());
}

#[test]
fn wheel_zooms_and_dragging_pans() {
    let mut rt = start(Some(white(2200, 1336)));
    let stage = rt.state.stage.get();
    let img = [2200.0, 1336.0];
    let before = rt.state.viewport.scale(stage, img);
    rt.wheel_event(WheelEvent::new(0.0, 100.0).at(300.0, 200.0));
    frames(&mut rt, 30);
    let after = rt.state.viewport.scale(stage, img);
    assert!(after > before, "{before} -> {after}");
    let pan = rt.state.viewport.pan();
    drag(&mut rt, (500.0, 300.0), (540.0, 330.0));
    let moved = rt.state.viewport.pan();
    assert!((moved[0] - pan[0] - 40.0).abs() < 0.1 && (moved[1] - pan[1] - 30.0).abs() < 0.1, "{pan:?} {moved:?}");
}

#[test]
fn shapes_undo_and_redo() {
    let mut rt = start(Some(white(800, 600)));
    for (i, c) in ["r", "e", "a", "l"].into_iter().enumerate() {
        letter(&mut rt, c);
        drag(&mut rt, (300.0, 200.0), (500.0, 350.0));
        assert_eq!(items(&rt), i + 1, "{c}");
    }
    // La forma cae donde se dibujó: imagen de 800 centrada en 1100 a escala 1.
    let Kind::Shape { tool, a, b } = rt.state.picture().unwrap().doc().items[0].kind.clone() else { panic!() };
    assert_eq!((tool, a, b), (Tool::Rect, [150.0, 166.0], [350.0, 316.0]));
    key(&mut rt, Key::Command('z'));
    key(&mut rt, Key::Command('z'));
    assert_eq!(items(&rt), 2);
    key(&mut rt, Key::Command('y'));
    assert_eq!(items(&rt), 3);
}

#[test]
fn typing_adds_text_without_triggering_shortcuts() {
    let mut rt = start(Some(white(800, 600)));
    letter(&mut rt, "t");
    rt.pointer_move(400.0, 300.0);
    rt.pointer_down(400.0, 300.0);
    rt.pointer_up(400.0, 300.0);
    frames(&mut rt, 3);
    for c in ["r", "e", "a", "l"] {
        letter(&mut rt, c);
    }
    assert_eq!(rt.state.tool, Tool::Text);
    key(&mut rt, Key::Enter);
    let doc = rt.state.picture().unwrap().doc();
    assert!(matches!(&doc.items[..], [i] if matches!(&i.kind, Kind::Text { text, .. } if text == "real")), "{:?}", doc.items);
}

#[test]
fn crop_shrinks_and_undoes() {
    let mut rt = start(Some(white(800, 600)));
    letter(&mut rt, "c");
    drag(&mut rt, (250.0, 132.0), (450.0, 232.0));
    assert!(rt.state.crop.is_some());
    key(&mut rt, Key::Enter);
    let size = |rt: &Runtime<Vektor>| rt.state.image_size();
    assert_eq!(size(&rt), [200.0, 100.0]);
    key(&mut rt, Key::Command('z'));
    assert_eq!(size(&rt), [800.0, 600.0]);
}

#[test]
fn saving_writes_the_annotation_and_leaves_the_rest_exact() {
    let dir = Dir::new("save");
    let path = dir.image("foto.png", 800, 600);
    let mut rt = start(None);
    open(&mut rt, &path);
    letter(&mut rt, "l");
    drag(&mut rt, (250.0, 332.0), (650.0, 332.0));
    assert!(rt.state.dirty());
    key(&mut rt, Key::Command('s'));
    wait(&mut rt, "guardado", |s| !s.dirty());
    let out = image::load(&path).unwrap();
    let at = |x: usize, y: usize| { let i = (y * 800 + x) * 4; [out.rgba[i], out.rgba[i + 1], out.rgba[i + 2], out.rgba[i + 3]] };
    assert!(rt.state.just(app::Done::Save).is_some(), "se celebra en su botón");
    assert!(rt.find("toasts").is_some());
    assert_eq!((out.w, out.h), (800, 600));
    assert_eq!(at(300, 297), [255, 59, 48, 255], "la línea roja está en su sitio");
    assert_eq!(at(300, 200), [255; 4], "el resto no cambia");
    assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 1);
}

#[test]
fn unsaved_changes_ask_before_leaving() {
    let dir = Dir::new("ask");
    let (a, b) = (dir.image("a.png", 400, 300), dir.image("b.png", 400, 300));
    let mut rt = start(None);
    open(&mut rt, &a);
    letter(&mut rt, "r");
    drag(&mut rt, (450.0, 300.0), (600.0, 380.0));
    key(&mut rt, Key::Right);
    assert!(rt.state.pending.is_some() && rt.state.path.as_ref() == Some(&a));
    key(&mut rt, Key::Escape);
    assert!(rt.state.pending.is_none() && rt.state.dirty());
    key(&mut rt, Key::Right);
    frames(&mut rt, 40);
    let (x, y) = rt.find("unsaved-save").expect("botón Guardar");
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    wait(&mut rt, "guardar y seguir", |s| s.path.as_ref() == Some(&b));
    assert!(image::load(&a).unwrap().rgba.iter().any(|v| *v < 200), "se guardó antes de seguir");
}

/// Reproduce de verdad con Media Foundation: necesita los códecs de Windows.
fn plays(name: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media").join(name);
    let mut rt = start(None);
    rt.state.muted = true;
    rt.drop_files(vec![path], Some((500.0, 300.0)));
    wait(&mut rt, "avanza", |s| {
        let Some(v) = s.video() else { return false };
        assert!(v.error().is_none(), "{:?}", v.error());
        v.player.time() > 0.3
    });
    assert_eq!(rt.state.video().unwrap().player.natural_size(), Some((640, 360)), "{name}");
    letter(&mut rt, " ");
    assert!(!rt.state.video().unwrap().player.is_playing());
    let before = rt.state.video().unwrap().player.time();
    rt.state.video().unwrap().skip(2.0);
    wait(&mut rt, "salto", |s| s.video().unwrap().player.time() > before + 1.5);
    let duration = rt.state.video().unwrap().duration();
    println!("{name}: duración {duration:.2}");
    assert!(duration > 4.5, "{name}: {duration}");
    letter(&mut rt, " ");
    wait(&mut rt, "final", |s| matches!(s.video().unwrap().player.state(), rune::PlayerState::Ended));
    let end = rt.state.video().unwrap().player.time();
    assert!(end > 4.5, "{name} acaba en {end}");
    letter(&mut rt, " ");
    wait(&mut rt, "vuelve a empezar", |s| s.video().unwrap().player.time() < 1.0);
}

#[test]
fn plays_mp4() { plays("h264.mp4"); }

#[test]
fn plays_mkv() { plays("h264.mkv"); }

#[test]
fn plays_webm_vp9() { plays("vp9.webm"); }

#[test]
fn plays_webm_vp8() { plays("vp8.webm"); }

#[test]
fn closing_the_window_asks_and_then_lets_go() {
    let mut rt = start(Some(white(400, 300)));
    let close = |rt: &mut Runtime<Vektor>| {
        let mut tx = rune::Tx::default();
        app::on_close(&mut rt.state, &mut tx)
    };
    assert!(matches!(close(&mut rt), rune::CloseResponse::Defer), "la captura no está guardada");
    // Lo mismo que hace el botón Descartar.
    let intent = rt.state.pending.take().expect("pregunta antes de cerrar");
    rt.state.run(intent, &mut rune::Tx::default());
    assert!(matches!(rt.state.media, Media::Empty) && rt.state.pending.is_none());
    assert!(matches!(close(&mut rt), rune::CloseResponse::Close));
}

#[test]
fn preview_choice_opens_with_its_tool() {
    let mut rt = start(None);
    for tool in [Tool::Pan, Tool::Arrow] {
        rt.state.run(app::Intent::Shot(Shot { img: white(40, 30), name: "2026-12-30 10-15-42 Paint".into(), saved: None }, tool), &mut rune::Tx::default());
        assert!(rt.state.tool == tool && rt.state.dirty());
    }
}

#[test]
fn updates_wait_for_the_window() {
    let mut rt = start(Some(white(400, 300)));
    let mut tx = rune::Tx::default();
    rt.state.checked(Ok(Some(Ready::fake())), false);
    assert!(rt.state.offer && !rt.state.updating(), "con la ventana abierta solo avisa");
    rt.state.offer = false;
    rt.state.checked(Ok(Some(Ready::fake())), false);
    assert!(!rt.state.offer, "«Más tarde» no vuelve a preguntar");
    rt.state.checked(Err("sin red".into()), false);
    assert!(rt.state.status.is_none(), "un fallo automático no molesta");
    rt.state.request(app::Intent::Update, &mut tx);
    assert!(rt.state.pending.is_some() && !rt.state.updating(), "no se pierden cambios");
    rt.state.pending = None;
    rt.state.run(app::Intent::Close, &mut tx);
    assert!(rt.state.updating(), "al cerrar la ventana se instala");
    wait(&mut rt, "fin del instalador", |s| !s.updating());
    assert!(rt.state.update.is_none(), "si falla no insiste");
}

#[test]
fn the_viewer_copies_at_once() {
    // Del tamaño de dos pantallas: prepararla lleva un rato, y copiar no debe adelantarse.
    let mut rt = start(Some(white(3840, 1080)));
    key(&mut rt, Key::Command('c'));
    let mut copy = rt.take_copy_request().expect("Ctrl+C pide copiar");
    assert!(copy.encode_image().is_ok());
}

#[test]
fn settings_show_the_version_search() {
    let mut rt = start(Some(white(400, 300)));
    key(&mut rt, Key::Command(','));
    assert!(rt.state.settings);
    // La copia de las pruebas no la puso el instalador.
    rt.state.check_update();
    assert!(matches!(rt.state.search, app::Search::Failed(_)));
    rt.state.checked(Ok(None), true);
    assert!(rt.state.search == app::Search::Latest);
    rt.state.checked(Err("sin red".into()), false);
    assert!(rt.state.search == app::Search::Latest, "la búsqueda automática no cambia lo que se lee");
    letter(&mut rt, "r");
    assert!(rt.state.tool == Tool::Pan, "los atajos no actúan detrás del panel");
    frames(&mut rt, 2);
    key(&mut rt, Key::Escape);
    assert!(!rt.state.settings);
}

#[test]
fn a_kept_shot_opens_as_its_file() {
    let dir = std::env::temp_dir().join(format!("vektor-kept-{}", std::process::id()));
    let path = app::keep(&dir.join("nueva"), "2026-12-30 10-15-42 Paint", &white(40, 30)).unwrap();
    let mut rt = start(None);
    let shot = Shot { img: white(40, 30), name: "x".into(), saved: Some(path.clone()) };
    rt.state.run(app::Intent::Shot(shot, Tool::Arrow), &mut rune::Tx::default());
    assert!(!rt.state.dirty(), "ya está guardada");
    assert_eq!(rt.state.path.as_ref(), Some(&path));
    assert_eq!(image::load(&path).unwrap().w, 40);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn settings_switches_change_what_they_say() {
    let mut rt = start(None);
    key(&mut rt, Key::Command(','));
    assert!(rt.state.prefs.sound && !rt.state.prefs.auto_save, "de serie suena y no escribe archivos");
    // El de inicio con Windows no se pulsa: cambiaría el equipo de quien prueba.
    rt.click("sound");
    rt.click("auto-save");
    frames(&mut rt, 2);
    assert!(!rt.state.prefs.sound && rt.state.prefs.auto_save && rt.state.status.is_none());
    rt.click("settings-update");
    assert!(matches!(rt.state.search, app::Search::Failed(_)));
    frames(&mut rt, 2);
    rt.click("settings-close");
    assert!(!rt.state.settings);
}
