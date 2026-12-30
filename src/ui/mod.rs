//! La vista: lienzo, barra de herramientas, controles de video y avisos.

mod icons;
mod settings;

use rune::tok::{self, Theme, TextStyle, type_};
use rune::{Color, Cursor, Cx, Drag, El, LineCap, Phase, PointerButton, PointerEvent, Shape, Spring, SurfaceFit, Transition, Tx, WheelEvent};
use rune::{canvas, col, el, row, text, text_input};

use crate::annotate::{self, Annotation, COLORS, FONTS, Kind, Tool};
use crate::app::{Done, Intent, Media, TextDraft, Vektor};
use crate::capture::Mode;
use crate::core::folder;
use crate::video::{Video, clock};

const BAR: f32 = 52.0;
const ACCENT: u32 = 0x0a84ff;
const GOOD: u32 = 0x1f9d4d;
const TEXT_KEY: &str = "text-draft";

pub fn view(s: &Vektor, cx: &mut Cx<Vektor>) -> El {
    let t = tok::theme(true);
    let (w, h) = cx.window_size();
    let full = cx.is_full_screen();
    let is_video = s.video().is_some();
    // El video ocupa todo y sus controles flotan encima.
    let bar = if full || is_video { 0.0 } else { BAR };
    let stage = [w, (h - bar).max(1.0)];
    s.stage.set(stage);
    s.full.set(full);

    let content = match &s.media {
        Media::Empty => welcome(s, &t).size(stage[0], stage[1]),
        Media::Picture(_) => picture(s, stage),
        Media::Video(v) => video(v, stage),
    };
    let mut root = col().key("root").w_full().h_full().fill(Color::srgb(0x101012)).child(content);
    if bar > 0.0 {
        root = root.child(toolbar(s, &t, w));
    }
    if let Media::Video(v) = &s.media
        && v.controls
    {
        root = root.child(video_controls(s, v, &t, stage));
    }
    if let Some(status) = &s.status {
        // Encima de la barra, cerca de los botones y de donde se mira; en video, sobre los controles.
        let up = if is_video { 150.0 } else { 76.0 };
        let card = toast(&status.text, status.done.is_some(), &t).key(format!("toast-{}", status.id))
            .transition(Transition::offset(0.0, 18.0).combined(Transition::scale(0.85)).combined(Transition::opacity()))
            .transition_motion(Spring::bouncy(0.35, 0.05), Spring::smooth(0.25, 0.0));
        root = root.child(row().key("toasts").w(w).h(52.0).absolute(0.0, (stage[1] - up).max(8.0)).center().inert().child(card));
    } else if s.loading() {
        root = root.child(notice("Abriendo…", &t).absolute(16.0, 16.0));
    }
    if let Some(ready) = s.update.as_ref().filter(|_| s.offer && !full && !s.settings) {
        root = root.child(offer(&ready.version, &t).absolute((w - 436.0).max(8.0), 16.0));
    }
    if s.drop_hover {
        root = root.child(el().size(w, h).absolute(0.0, 0.0).border(3.0, Color::srgb(ACCENT)).inert());
    }
    if s.settings {
        root = root.child(settings::panel(s, &t, w, h));
    }
    if s.pending.is_some() {
        root = root.child(unsaved(&t, w, h));
    }
    root.on_drop_files(|s: &mut Vektor, files, tx| {
        s.drop_hover = false;
        match files.iter().find(|f| folder::is_media(f)) {
            Some(path) => s.request(Intent::Open(path.clone()), tx),
            None => s.say("Ese archivo no es una imagen ni un video compatible", tx),
        }
    })
    .on_drop_hover(|s: &mut Vektor, over, _| s.drop_hover = over)
}

/// El aviso de versión nueva. «Más tarde» la deja para cuando se cierre la ventana.
fn offer(version: &str, t: &Theme) -> El {
    let choice = |key: &'static str, label: &str, main: bool, act: fn(&mut Vektor, &mut Tx)| {
        el().key(key).role("button").label(label).focusable(true).h(30.0).px(12.0).radius(8.0).center()
            .fill(if main { Color::srgb(ACCENT) } else { Color::WHITE.alpha(0.09) }).cursor(Cursor::Pointer)
            .on_press(act)
            .child(text(label).font(type_::LABEL).color(Color::WHITE))
    };
    row().key("offer").role("status").label("Actualización disponible").w(420.0).h(52.0).px(14.0).gap(8.0).items_center()
        .radius(14.0).fill(t.card).border(1.0, t.card_border)
        .transition(Transition::offset(0.0, -18.0).combined(Transition::opacity()))
        .child(text(format!("Vektor {version} está lista")).font(TextStyle::new(14.0, 600.0)).color(t.text).grow(1.0))
        .child(choice("update-later", "Más tarde", false, |s, _| s.offer = false))
        .child(choice("update-now", "Actualizar", true, |s, tx| s.request(Intent::Update, tx)))
}

fn toast(message: &str, good: bool, t: &Theme) -> El {
    let mut card = row().role("status").label(message).h(48.0).px(18.0).gap(11.0).items_center().radius(14.0)
        .fill(if good { Color::srgb(GOOD) } else { t.card }).border(1.0, Color::WHITE.alpha(0.18));
    if good {
        card = card.child(icons::icon(icons::CHECK, Color::WHITE).scale(1.25));
    }
    card.child(text(message).font(TextStyle::new(16.0, 600.0)).color(Color::WHITE))
}

fn notice(message: &str, t: &Theme) -> El {
    el().key("notice").px(12.0).py(7.0).radius(8.0).fill(t.card.alpha(0.94)).border(1.0, t.card_border).inert()
        .child(text(message).font(type_::LABEL).color(t.text))
}

fn welcome(s: &Vektor, t: &Theme) -> El {
    let line = |keys: &str, what: &str| {
        row().w(330.0).gap(14.0)
            .child(text(keys).font(type_::LABEL).color(t.text).w(140.0))
            .child(text(what).font(type_::LABEL).color(t.text_secondary))
    };
    let title = if s.loading() { "Abriendo…" } else { "Arrastra una imagen o un video" };
    col().center().gap(8.0)
        .child(text(title).font(TextStyle::new(20.0, 600.0)).color(t.text))
        .child(el().h(8.0))
        .child(line("Ctrl+O", "Abrir"))
        .child(line("Ctrl+Impr Pant", "Capturar pantalla, ventana o zona"))
        .child(line("Alt+Impr Pant", "Capturar ventana activa"))
        .child(line("Impr Pant", "Capturar todas las pantallas"))
}

// --- Imagen ---

fn picture(s: &Vektor, stage: [f32; 2]) -> El {
    let Some(p) = s.picture() else { return el() };
    let doc = p.doc();
    let img = s.image_size();
    let (k, o) = (s.viewport.scale(stage, img), s.viewport.origin(stage, img));
    let (w, h) = (img[0] * k, img[1] * k);

    let photo = el().key("photo").size(w, h).absolute(o[0], o[1]).pixels(&doc.img.pixels).inert();
    let items = doc.items.iter().chain(&s.draft);
    let marks = annotate::layer(items, img, k).key("marks").absolute(o[0], o[1]).inert();
    let mut root = el().key("stage").size(stage[0], stage[1]).clip_rounded(0.0).child(photo).child(marks);

    if let Some([x, y, cw, ch]) = s.crop {
        let r = [o[0] + x * k, o[1] + y * k, cw * k, ch * k];
        root = root.child(crop_overlay(r, stage).inert());
        let label = format!("{:.0} × {:.0}   Intro recorta · Esc cancela", cw, ch);
        let at = [r[0].clamp(4.0, (stage[0] - 260.0).max(4.0)), (r[1] - 30.0).max(4.0)];
        root = root.child(notice(&label, &tok::theme(true)).key("crop-label").absolute(at[0], at[1]));
    }
    root = root
        .cursor(match s.tool {
            Tool::Pan => Cursor::Grab,
            Tool::Text => Cursor::Text,
            _ => Cursor::Crosshair,
        })
        .pointer_buttons([PointerButton::Middle])
        .on_wheel(|s: &mut Vektor, e: WheelEvent, tx| {
            let (stage, img) = (s.stage.get(), s.image_size());
            let factor = match e.ticks {
                Some(ticks) => 1.2f32.powf(ticks),
                None => (e.dy / 240.0).exp(),
            };
            s.viewport.zoom_at([e.x, e.y], factor, stage, img);
            tx.instant();
            true
        })
        .on_double_press(|s: &mut Vektor, tx: &mut Tx| {
            if s.tool == Tool::Pan {
                tx.toggle_full_screen();
            }
        })
        .on_drag(drag);
    if let Some(draft) = &s.text {
        root = root.child(
            text_input(&draft.edit, s.style.text(k))
                .key(TEXT_KEY)
                .single_line()
                .nowrap()
                .label("Texto de la anotación")
                .color(s.style.ink())
                .caret_color(s.style.ink())
                .w((stage[0] - o[0] - draft.at[0] * k).max(80.0))
                .absolute(o[0] + draft.at[0] * k, o[1] + draft.at[1] * k)
                .on_edit(|s: &mut Vektor| &mut s.text.as_mut().expect("el campo existe solo con un borrador").edit)
                .on_submit(|s: &mut Vektor, _| s.commit_text()),
        );
    }
    root
}

fn drag(s: &mut Vektor, d: &mut Drag, tx: &mut Tx) {
    let (stage, img) = (s.stage.get(), s.image_size());
    tx.instant();
    if s.tool == Tool::Pan || tx.button() == PointerButton::Middle {
        if d.phase == Phase::Down {
            s.grab = s.viewport.pan();
        }
        s.viewport.pan_to([s.grab[0] + d.dx, s.grab[1] + d.dy], stage, img);
        return;
    }
    let inside = |p: [f32; 2]| [p[0].clamp(0.0, img[0]), p[1].clamp(0.0, img[1])];
    let a = s.viewport.to_image([d.start_x, d.start_y], stage, img);
    let b = s.viewport.to_image([d.x, d.y], stage, img);
    match s.tool {
        Tool::Pan => {}
        Tool::Text => {
            if d.phase == Phase::Down {
                s.commit_text();
                // El clic marca la línea base, más o menos, no la esquina del texto.
                let at = [b[0], b[1] - s.style.size * 0.6];
                s.text = Some(TextDraft { at, edit: Default::default() });
                tx.focus_when_shown(TEXT_KEY, false);
            }
        }
        Tool::Crop => {
            let rect = annotate::rect_of(inside(a), inside(b));
            s.crop = (rect[2] >= 1.0 && rect[3] >= 1.0 && !d.cancelled()).then_some(rect);
        }
        tool => {
            let b = if tx.mods().shift { annotate::constrain(tool, a, b) } else { b };
            let far = d.dx.hypot(d.dy) > 3.0;
            s.draft = far.then(|| Annotation { kind: Kind::Shape { tool, a, b }, style: s.style });
            if d.phase == Phase::Up
                && let Some(item) = s.draft.take()
                && !d.cancelled()
            {
                s.add(item);
                tx.set_title(s.title());
            }
        }
    }
}

fn crop_overlay(r: [f32; 4], stage: [f32; 2]) -> El {
    let shade = Color::srgb(0).alpha(0.55);
    let [x, y, w, h] = r;
    let (right, bottom) = (x + w, y + h);
    let mut shape = Shape::new()
        .rect([0.0, 0.0, stage[0], y.max(0.0)], shade)
        .rect([0.0, bottom, stage[0], (stage[1] - bottom).max(0.0)], shade)
        .rect([0.0, y, x.max(0.0), h], shade)
        .rect([right, y, (stage[0] - right).max(0.0), h], shade);
    let edge = vec![[x, y], [right, y], [right, bottom], [x, bottom], [x, y]];
    shape = shape.stroke(edge, 1.5, Color::WHITE);
    for i in 1..3 {
        let f = i as f32 / 3.0;
        let faint = Color::WHITE.alpha(0.3);
        shape = shape
            .line([x + w * f, y], [x + w * f, bottom], 1.0, LineCap::Butt, faint)
            .line([x, y + h * f], [right, y + h * f], 1.0, LineCap::Butt, faint);
    }
    canvas(shape).key("crop-overlay").size(stage[0], stage[1]).absolute(0.0, 0.0)
}

// --- Barra ---

fn button(key: &str, path: &str, help: &str, on: bool, enabled: bool, t: &Theme, act: impl Fn(&mut Vektor, &mut Tx) + 'static) -> El {
    let ink = if on { Color::WHITE } else if enabled { t.text } else { t.text_secondary.alpha(0.35) };
    let mut b = el().key(key.to_string()).role("button").label(help).help(help).help_above()
        .size(30.0, 30.0).radius(7.0).center().disabled(!enabled)
        .child(icons::icon(path, ink));
    if on {
        b = b.fill(Color::srgb(ACCENT));
    } else if enabled {
        b = b.hover(Color::WHITE.alpha(0.09));
    }
    if enabled { b.cursor(Cursor::Pointer).on_press(act) } else { b }
}

/// Un botón que se vuelve una marca verde un momento cuando su acción sale bien.
fn done_button(b: El, just: Option<u64>) -> El {
    let Some(id) = just else { return b };
    let check = el().key(format!("done-{id}")).size(30.0, 30.0).radius(7.0).center().fill(Color::srgb(GOOD)).inert()
        .absolute(0.0, 0.0)
        .transition(Transition::scale(0.2).combined(Transition::opacity()))
        .transition_motion(Spring::bouncy(0.45, 0.25), Spring::smooth(0.25, 0.0))
        .child(icons::icon(icons::CHECK, Color::WHITE));
    b.child(check)
}

fn divider(t: &Theme) -> El { el().size(1.0, 22.0).fill(t.separator) }

fn toolbar(s: &Vektor, t: &Theme, width: f32) -> El {
    let pic = s.picture();
    let editable = pic.is_some();
    let many = s.files.len() > 1;
    let mut bar = row().key("bar").w(width).h(BAR).px(10.0).gap(3.0).items_center().justify_center().fill(t.card)
        .child(button("open", icons::OPEN, "Abrir (Ctrl+O)", false, true, t, |s, tx| s.open_dialog(tx)))
        .child(button("prev", icons::PREV, "Anterior (←)", false, many, t, |s, tx| s.step(-1, tx)))
        .child(button("next", icons::NEXT, "Siguiente (→)", false, many, t, |s, tx| s.step(1, tx)))
        .child(divider(t));
    let tools = [
        ("tool-pan", Tool::Pan, icons::PAN, "Mover (V)"),
        ("tool-crop", Tool::Crop, icons::CROP, "Recortar (C)"),
        ("tool-text", Tool::Text, icons::TEXT, "Texto (T)"),
        ("tool-rect", Tool::Rect, icons::RECT, "Rectángulo (R)"),
        ("tool-ellipse", Tool::Ellipse, icons::ELLIPSE, "Elipse (E)"),
        ("tool-arrow", Tool::Arrow, icons::ARROW, "Flecha (A)"),
        ("tool-line", Tool::Line, icons::LINE, "Línea (L)"),
    ];
    for (key, tool, path, help) in tools {
        bar = bar.child(button(key, path, help, editable && s.tool == tool, editable, t, move |s, _| s.set_tool(tool)));
    }
    if editable && !matches!(s.tool, Tool::Pan | Tool::Crop) {
        bar = bar.child(divider(t));
        for (i, color) in COLORS.into_iter().enumerate() {
            let on = s.style.color == color;
            bar = bar.child(
                el().key(format!("color-{i}")).role("button").label(format!("Color {}", i + 1)).size(20.0, 20.0).radius(10.0)
                    .fill(Color::srgb(color)).cursor(Cursor::Pointer)
                    .border(if on { 2.5 } else { 1.0 }, if on { Color::srgb(ACCENT) } else { Color::WHITE.alpha(0.25) })
                    .on_press(move |s: &mut Vektor| s.style.color = color),
            );
        }
        let is_text = s.tool == Tool::Text;
        let shown = if is_text { s.style.size } else { s.style.width };
        bar = bar
            .child(label_button("smaller", "−", "Más pequeño", t, move |s| resize(s, is_text, false)))
            .child(text(format!("{shown:.0} px")).font(type_::LABEL).color(t.text_secondary))
            .child(label_button("bigger", "+", "Más grande", t, move |s| resize(s, is_text, true)));
        if is_text {
            bar = bar.child(label_button("font", FONTS[s.style.font].0, "Cambiar de fuente", t, |s| {
                s.style.font = (s.style.font + 1) % FONTS.len();
            }));
        }
    }
    if s.crop.is_some() {
        bar = bar.child(button("apply-crop", icons::CROP, "Aplicar recorte (Intro)", true, true, t, |s, tx| s.apply_crop(tx)));
    }
    let (undo, redo) = pic.map_or((false, false), |p| (p.history.can_undo(), p.history.can_redo()));
    bar.child(divider(t))
        .child(button("undo", icons::UNDO, "Deshacer (Ctrl+Z)", false, undo, t, |s, _| s.undo(false)))
        .child(button("redo", icons::REDO, "Rehacer (Ctrl+Y)", false, redo, t, |s, _| s.undo(true)))
        .child(done_button(button("copy", icons::COPY, "Copiar (Ctrl+C)", false, editable, t, |s, tx| s.copy(tx)), s.just(Done::Copy)))
        .child(done_button(button("save", icons::SAVE, "Guardar (Ctrl+S)", false, editable, t, |s, tx| s.save(tx)), s.just(Done::Save)))
        .child(divider(t))
        .child(button("shot", icons::REGION, "Capturar pantalla, ventana o zona (Ctrl+Impr Pant)", false, true, t, |s, tx| s.capture(Mode::Select, tx)))
        .child(button("settings", icons::SETTINGS, "Configuración (Ctrl+,)", false, true, t, |s, _| s.open_settings()))
}

fn resize(s: &mut Vektor, is_text: bool, up: bool) {
    let (value, steps): (&mut f32, &[f32]) = if is_text {
        (&mut s.style.size, &[14.0, 18.0, 24.0, 32.0, 48.0, 64.0, 96.0, 128.0])
    } else {
        (&mut s.style.width, &[1.0, 2.0, 4.0, 6.0, 10.0, 16.0, 24.0])
    };
    let next = if up { steps.iter().find(|v| **v > *value) } else { steps.iter().rev().find(|v| **v < *value) };
    if let Some(next) = next {
        *value = *next;
    }
}

fn label_button(key: &'static str, label: &str, help: &str, t: &Theme, act: impl Fn(&mut Vektor) + 'static) -> El {
    el().key(key).role("button").label(help).help(help).help_above().h(28.0).px(8.0).radius(7.0).center()
        .hover(Color::WHITE.alpha(0.09)).cursor(Cursor::Pointer)
        .on_press(move |s: &mut Vektor| act(s))
        .child(text(label).font(type_::LABEL).color(t.text))
}

fn unsaved(t: &Theme, w: f32, h: f32) -> El {
    let choice = |key: &'static str, label: &str, main: bool, act: fn(&mut Vektor, &mut Tx)| {
        el().key(key).role("button").label(label).focusable(true).h(32.0).px(14.0).radius(8.0).center()
            .fill(if main { Color::srgb(ACCENT) } else { Color::WHITE.alpha(0.09) }).cursor(Cursor::Pointer)
            .on_press(act)
            .child(text(label).font(type_::LABEL).color(if main { Color::WHITE } else { t.text }))
    };
    let card = col().key("unsaved").role("dialog").label("Cambios sin guardar")
        .padding(22.0).gap(16.0).radius(14.0).fill(t.card).border(1.0, t.card_border)
        .modal(true, |s: &mut Vektor| s.pending = None)
        .child(text("Hay cambios sin guardar").font(TextStyle::new(16.0, 600.0)).color(t.text))
        .child(row().gap(8.0)
            .child(choice("unsaved-save", "Guardar", true, |s, tx| s.save(tx)))
            .child(choice("unsaved-discard", "Descartar", false, |s, tx| {
                if let Some(intent) = s.pending.take() {
                    s.run(intent, tx);
                }
            }))
            .child(choice("unsaved-cancel", "Cancelar", false, |s, _| s.pending = None)));
    col().size(w, h).absolute(0.0, 0.0).center().fill(Color::srgb(0).alpha(0.5)).child(card)
}

// --- Video ---

fn video(v: &Video, stage: [f32; 2]) -> El {
    let mut root = el().key("video").size(stage[0], stage[1]).fill(Color::srgb(0))
        .on_pointer_move_local(|s: &mut Vektor, _: PointerEvent, tx| s.wake_controls(tx))
        .on_press(|s: &mut Vektor, tx: &mut Tx| {
            if let Some(v) = s.video() {
                v.toggle();
            }
            s.wake_controls(tx);
        })
        .on_double_press(|_: &mut Vektor, tx: &mut Tx| tx.toggle_full_screen());
    if let Some(error) = v.error() {
        let t = tok::theme(true);
        root = root.center().child(
            col().gap(6.0).items_center()
                .child(text("No se pudo reproducir este video").font(type_::TITLE).color(t.text))
                .child(text(error).font(type_::LABEL).color(t.text_secondary)),
        );
    } else {
        root = root.video(&v.player, SurfaceFit::Fit);
    }
    root
}

fn slider(key: &'static str, label: &str, width: f32, value: f32, act: impl Fn(&mut Vektor, f32, Phase) + 'static) -> El {
    let fill = value.clamp(0.0, 1.0) * width;
    let bar = |w: f32, color: Color| el().size(w, 4.0).radius(2.0).fill(color).absolute(0.0, 9.0).inert();
    el().key(key).role("slider").label(label).range_value(f64::from(value), 0.0, 1.0).size(width, 22.0).cursor(Cursor::Pointer)
        .on_drag(move |s: &mut Vektor, d: &mut Drag, tx| {
            tx.instant();
            act(s, (d.x / width).clamp(0.0, 1.0), d.phase);
            s.wake_controls(tx);
        })
        .child(bar(width, Color::WHITE.alpha(0.22)))
        .child(bar(fill, Color::srgb(ACCENT)))
        .child(el().size(12.0, 12.0).radius(6.0).fill(Color::WHITE).absolute(fill - 6.0, 5.0).inert())
}

fn video_controls(s: &Vektor, v: &Video, t: &Theme, stage: [f32; 2]) -> El {
    let width = (stage[0] - 32.0).min(860.0);
    let (time, duration) = (v.time(), v.duration());
    let at = if duration > 0.0 { (time / duration) as f32 } else { 0.0 };
    let playing = v.player.is_playing();
    let silent = s.muted || s.volume == 0.0;
    let many = s.files.len() > 1;
    let seek = slider("seek", "Posición", (width - 502.0).max(80.0), at, |s, f, phase| {
        if let Some(v) = s.video_mut() {
            let target = f64::from(f) * v.duration();
            v.scrub = (phase != Phase::Up).then_some(target);
            if phase == Phase::Up { v.player.seek(target) } else { v.player.seek_fast(target) }
        }
    });
    row().key("controls").w(width).h(48.0).px(12.0).gap(8.0).items_center().justify_center().radius(14.0)
        .absolute((stage[0] - width) / 2.0, stage[1] - 64.0)
        .fill(t.card.alpha(0.92)).border(1.0, t.card_border)
        .on_pointer_move_local(|s: &mut Vektor, _: PointerEvent, tx| s.wake_controls(tx))
        .child(button("v-prev", icons::PREV, "Anterior (Mayús+←)", false, many, t, |s, tx| s.step(-1, tx)))
        .child(button("play", if playing { icons::PAUSE } else { icons::PLAY }, "Reproducir o pausar (Espacio)", false, true, t, |s, _| {
            if let Some(v) = s.video() {
                v.toggle();
            }
        }))
        .child(button("v-next", icons::NEXT, "Siguiente (Mayús+→)", false, many, t, |s, tx| s.step(1, tx)))
        .child(text(clock(time)).font(type_::LABEL).color(t.text).w(48.0))
        .child(seek)
        .child(text(clock(duration)).font(type_::LABEL).color(t.text_secondary).w(48.0))
        .child(button("mute", if silent { icons::MUTE } else { icons::SOUND }, "Silenciar (M)", false, true, t, |s, _| s.toggle_mute()))
        .child(slider("volume", "Volumen", 80.0, if silent { 0.0 } else { s.volume }, |s, f, _| s.set_volume(f)))
        .child(button("v-open", icons::OPEN, "Abrir (Ctrl+O)", false, true, t, |s, tx| s.open_dialog(tx)))
        .child(button("v-settings", icons::SETTINGS, "Configuración (Ctrl+,)", false, true, t, |s, _| s.open_settings()))
        .child(button("full", icons::FULL, "Pantalla completa (F)", false, true, t, |_, tx| tx.toggle_full_screen()))
}
