//! El panel de Configuración: secciones con una fila por opción.

use rune::tok::{TextStyle, Theme, type_};
use rune::{Color, Cursor, El, Tx, col, el, row, text};

use super::{ACCENT, icons};
use crate::app::{Intent, Search, Vektor};
use crate::update;

pub fn panel(s: &Vektor, t: &Theme, w: f32, h: f32) -> El {
    let close = el().key("settings-close").role("button").label("Cerrar").focusable(true).size(30.0, 30.0).radius(7.0).center()
        .hover(Color::WHITE.alpha(0.09)).cursor(Cursor::Pointer)
        .on_press(|s: &mut Vektor| s.settings = false)
        .child(icons::icon(icons::CLOSE, t.text));
    let title = row().items_center()
        .child(text("Configuración").font(TextStyle::new(18.0, 600.0)).color(t.text).grow(1.0))
        .child(close);
    let card = col().key("settings-panel").role("dialog").label("Configuración")
        .w((w - 24.0).min(500.0)).padding(20.0).gap(14.0).radius(14.0).fill(t.card).border(1.0, t.card_border)
        .modal(true, |s: &mut Vektor| s.settings = false)
        .child(title)
        .child(section("General", t).child(option(
            "Iniciar con Windows",
            "Vektor espera en la bandeja, con los atajos listos",
            switch("startup", "Iniciar con Windows", s.startup, |s, tx| s.set_startup(!s.startup, tx)),
            t,
        )))
        .child(section("Capturas", t).child(auto_save(s, t)).child(option(
            "Sonido al capturar",
            "Suena un obturador, al volumen del sistema",
            switch("sound", "Sonido al capturar", s.prefs.sound, |s, tx| s.prefer(tx, |p| p.sound = !p.sound)),
            t,
        )))
        .child(section("Acerca de", t).child(version(s, t)));
    col().size(w, h).absolute(0.0, 0.0).center().fill(Color::srgb(0).alpha(0.5)).child(card)
}

fn section(name: &str, t: &Theme) -> El {
    col().gap(8.0).child(text(name).font(type_::LABEL).color(t.text_secondary))
}

/// Una opción: qué es, cómo está y su control a la derecha.
fn option(name: &str, detail: &str, control: El, t: &Theme) -> El {
    row().px(14.0).py(10.0).gap(14.0).items_center().radius(10.0).fill(Color::WHITE.alpha(0.05))
        .child(col().gap(3.0).grow(1.0).flex_basis(0.0).min_w(0.0)
            .child(text(name).font(TextStyle::new(14.0, 600.0)).color(t.text))
            .child(text(detail).font(type_::LABEL).color(t.text_secondary).wrap_anywhere()))
        .child(control)
}

fn auto_save(s: &Vektor, t: &Theme) -> El {
    let on = s.prefs.auto_save;
    let detail = if on { s.prefs.folder.to_string_lossy().into_owned() } else { "Cada captura, sin preguntar, en una carpeta".into() };
    let mut control = row().gap(12.0).items_center();
    if on {
        control = control.child(action("shot-folder", "Cambiar…", false, true, |s, tx| s.choose_shot_folder(tx)));
    }
    let name = "Guardar automáticamente";
    control = control.child(switch("auto-save", name, on, |s, tx| s.prefer(tx, |p| p.auto_save = !p.auto_save)));
    option(name, &detail, control, t)
}

fn switch(key: &'static str, label: &str, on: bool, act: fn(&mut Vektor, &mut Tx)) -> El {
    el().key(key).role("switch").label(label).checked(on).focusable(true).size(42.0, 24.0).radius(12.0)
        .fill(if on { Color::srgb(ACCENT) } else { Color::WHITE.alpha(0.18) }).cursor(Cursor::Pointer)
        .on_press(act)
        .child(el().size(18.0, 18.0).radius(9.0).fill(Color::WHITE).absolute(if on { 21.0 } else { 3.0 }, 3.0).inert())
}

fn version(s: &Vektor, t: &Theme) -> El {
    let name = format!("Vektor {}", update::CURRENT);
    if let Some(ready) = &s.update {
        let detail = format!("La versión {} está lista para instalar", ready.version);
        return option(&name, &detail, action("settings-update", "Actualizar", true, !s.updating(), |s, tx| s.request(Intent::Update, tx)), t);
    }
    let detail = match &s.search {
        Search::Idle => "Se actualiza sola al publicarse una versión nueva",
        Search::Running => "Buscando y descargando…",
        Search::Latest => "Tienes la última versión",
        Search::Failed(why) => why,
    };
    let running = s.search == Search::Running;
    option(&name, detail, action("settings-update", "Buscar actualizaciones", false, !running, |s, _| s.check_update()), t)
}

fn action(key: &'static str, label: &str, main: bool, enabled: bool, act: fn(&mut Vektor, &mut Tx)) -> El {
    let ink = if enabled { Color::WHITE } else { Color::WHITE.alpha(0.4) };
    let b = el().key(key).role("button").label(label).focusable(true).disabled(!enabled).h(32.0).px(14.0).radius(8.0).center()
        .fill(if main && enabled { Color::srgb(ACCENT) } else { Color::WHITE.alpha(0.09) })
        .child(text(label).font(type_::LABEL).color(ink));
    if enabled { b.cursor(Cursor::Pointer).on_press(act) } else { b }
}
