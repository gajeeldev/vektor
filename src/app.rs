//! Estado de la aplicación y acciones.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use rune::image::ImageCache;
use rune::{AppHandle, CloseResponse, FileDialogOptions, Key, KeyEvent, SubtreeCaptureOptions, TextEdit, Tx, Waker};

use crate::annotate::{self, Annotation, Kind, Style, Tool};
use crate::capture::{self, Choice, Mode, Shot};
use crate::core::folder;
use crate::core::history::History;
use crate::core::image::{self, Img};
use crate::prefs::{self, Prefs};
use crate::update::{self, Ready, Reopen};
use crate::video::Video;
use crate::viewer::Viewport;

/// Una versión de la imagen: los píxeles y lo dibujado encima.
#[derive(Clone)]
pub struct Doc {
    pub img: Img,
    pub items: Vec<Annotation>,
}

pub struct Picture {
    pub history: History<Doc>,
    /// Versión que está a salvo en disco. `None` en una captura sin guardar.
    saved: Option<u64>,
}

impl Picture {
    pub fn new(img: Img, saved: bool) -> Self {
        Picture { history: History::new(Doc { img, items: vec![] }), saved: saved.then_some(0) }
    }

    pub fn doc(&self) -> &Doc { self.history.now() }

    pub fn dirty(&self) -> bool { self.saved != Some(self.history.rev()) }
}

pub enum Media {
    Empty,
    Picture(Box<Picture>),
    Video(Box<Video>),
}

/// Lo que espera a que se decida qué hacer con los cambios sin guardar.
pub enum Intent {
    Open(PathBuf),
    /// Una captura, con la herramienta que se le pone.
    Shot(Shot, Tool),
    /// Cerrar la ventana y seguir en la bandeja.
    Close,
    /// Instalar la versión nueva y volver a abrir.
    Update,
    Quit,
}

/// Lo que acaba de salir bien, para celebrarlo en su botón.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Done {
    Copy,
    Save,
}

#[derive(Debug)]
pub struct Status {
    pub text: String,
    pub done: Option<Done>,
    /// Distinto en cada aviso, para que copiar dos veces se anime dos veces.
    pub id: u64,
    until: f64,
}

pub struct TextDraft {
    pub at: [f32; 2],
    pub edit: TextEdit,
}

enum Job {
    Files(u64, Vec<PathBuf>),
    Loaded(u64, PathBuf, Result<Img, String>),
    Saved { path: PathBuf, load: u64, rev: u64, result: Result<(), String> },
    Shot(Result<Option<Shot>, String>),
    Preview(Shot, Choice),
    AutoSaved(Result<(), String>),
    /// Una búsqueda de versiones, y si la pidió el usuario.
    Checked(Result<Option<Ready>, String>, bool),
    /// El instalador terminó y este Vektor sigue aquí: algo salió mal.
    NotUpdated(Result<(), String>),
}

/// La última búsqueda de versiones que pidió el usuario.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Search {
    Idle,
    Running,
    Latest,
    Failed(String),
}

pub struct Vektor {
    pub media: Media,
    pub path: Option<PathBuf>,
    pub files: Vec<PathBuf>,
    pub viewport: Viewport,
    /// Tamaño del lienzo y pantalla completa, tal como los vio la última vista.
    pub stage: Cell<[f32; 2]>,
    pub full: Cell<bool>,
    pub tool: Tool,
    pub style: Style,
    pub draft: Option<Annotation>,
    pub crop: Option<[f32; 4]>,
    pub text: Option<TextDraft>,
    pub grab: [f32; 2],
    pub status: Option<Status>,
    notices: u64,
    pub pending: Option<Intent>,
    pub drop_hover: bool,
    pub volume: f32,
    pub muted: bool,
    pub started: bool,
    /// Permite abrir la ventana y avisar desde otros hilos aunque esté cerrada.
    pub app: Option<AppHandle<Vektor>>,
    /// La ventana está abierta. En la bandeja, no.
    pub window: bool,
    /// Versión nueva lista para instalar, y si se enseña el aviso.
    pub update: Option<Ready>,
    pub offer: bool,
    pub search: Search,
    /// El panel de Configuración está abierto.
    pub settings: bool,
    pub prefs: Prefs,
    /// Vektor arranca con Windows. Se consulta al abrir Configuración.
    pub startup: bool,
    updating: bool,
    /// Nombre de la captura abierta, mientras no se guarde.
    shot: String,
    /// Miniaturas de captura a la espera de que se elija algo.
    previews: u32,
    /// Cambia en cada apertura: descarta los resultados que llegan tarde.
    load: u64,
    loading: bool,
    saving: bool,
    capturing: bool,
    images: Option<ImageCache>,
    waker: Option<Waker>,
    jobs: Sender<Job>,
    done: Receiver<Job>,
}

impl Vektor {
    pub fn new() -> Self {
        let (jobs, done) = channel();
        Vektor {
            media: Media::Empty,
            path: None,
            files: vec![],
            viewport: Viewport::default(),
            stage: Cell::new([1100.0, 664.0]),
            full: Cell::new(false),
            tool: Tool::Pan,
            style: Style::default(),
            draft: None,
            crop: None,
            text: None,
            grab: [0.0; 2],
            status: None,
            notices: 0,
            pending: None,
            drop_hover: false,
            volume: 1.0,
            muted: false,
            started: false,
            app: None,
            window: true,
            update: None,
            offer: false,
            search: Search::Idle,
            settings: false,
            prefs: Prefs::default(),
            startup: false,
            updating: false,
            shot: String::new(),
            previews: 0,
            load: 0,
            loading: false,
            saving: false,
            capturing: false,
            images: None,
            waker: None,
            jobs,
            done,
        }
    }

    pub fn picture(&self) -> Option<&Picture> {
        if let Media::Picture(p) = &self.media { Some(p) } else { None }
    }

    pub fn video(&self) -> Option<&Video> {
        if let Media::Video(v) = &self.media { Some(v) } else { None }
    }

    pub fn video_mut(&mut self) -> Option<&mut Video> {
        if let Media::Video(v) = &mut self.media { Some(v) } else { None }
    }

    pub fn image_size(&self) -> [f32; 2] {
        self.picture().map_or([1.0; 2], |p| [p.doc().img.w as f32, p.doc().img.h as f32])
    }

    pub fn dirty(&self) -> bool { self.picture().is_some_and(Picture::dirty) }

    pub fn loading(&self) -> bool { self.loading }

    pub fn updating(&self) -> bool { self.updating }

    pub fn title(&self) -> String {
        let name = match (&self.path, &self.media) {
            (Some(p), _) => folder::name(p),
            (None, Media::Picture(_)) => self.shot.clone(),
            _ => return "Vektor".into(),
        };
        format!("{}{name} — Vektor", if self.dirty() { "• " } else { "" })
    }

    pub fn say(&mut self, text: impl Into<String>, tx: &mut Tx) {
        self.notify(text.into(), None, tx);
    }

    fn say_done(&mut self, done: Done, text: impl Into<String>, tx: &mut Tx) { self.notify(text.into(), Some(done), tx); }

    fn notify(&mut self, text: String, done: Option<Done>, tx: &mut Tx) {
        // Un éxito se lee de un vistazo; lo demás necesita más tiempo.
        let seconds = if done.is_some() { 2.0 } else { 4.0 };
        self.notices += 1;
        self.status = Some(Status { text, done, id: self.notices, until: tx.clock() + seconds });
        tx.wake_after(Duration::from_secs_f64(seconds + 0.05));
    }

    pub fn just(&self, done: Done) -> Option<u64> { self.status.as_ref().filter(|s| s.done == Some(done)).map(|s| s.id) }

    /// Ejecuta `work` en otro hilo; el resultado llega por `poll`.
    fn spawn(&self, work: impl FnOnce() -> Job + Send + 'static) {
        let (jobs, waker, app) = (self.jobs.clone(), self.waker.clone(), self.app.clone());
        std::thread::spawn(move || {
            let _ = jobs.send(work());
            // Sin ventana no hay fotogramas, así que `poll` puede no llegar.
            if let Some(app) = app {
                app.update(|s, tx| {
                    drain(s, tx);
                });
            } else if let Some(wake) = waker {
                wake();
            }
        });
    }

    fn push(&mut self, change: impl FnOnce(&Doc) -> Doc) {
        if let Media::Picture(p) = &mut self.media {
            let next = change(p.doc());
            p.history.push(next);
        }
    }

    fn cancel_edits(&mut self) -> bool {
        // Las tres a la vez, sin cortocircuito.
        self.draft.take().is_some() | self.crop.take().is_some() | self.text.take().is_some()
    }

    // --- Abrir y navegar ---

    /// Hace `intent`, o pregunta antes si se perderían cambios.
    pub fn request(&mut self, intent: Intent, tx: &mut Tx) {
        self.commit_text();
        if self.dirty() {
            self.pending = Some(intent);
        } else {
            self.run(intent, tx);
        }
    }

    pub fn run(&mut self, intent: Intent, tx: &mut Tx) {
        self.pending = None;
        match intent {
            Intent::Open(path) => self.open(path, tx),
            Intent::Quit => {
                self.install(Reopen::Nothing);
                tx.quit();
            }
            Intent::Close => {
                self.unload(tx);
                tx.close_window();
            }
            Intent::Update => {
                self.install(Reopen::Window);
                self.say("Actualizando Vektor…", tx);
            }
            Intent::Shot(Shot { img, name, saved }, tool) => {
                self.shot = name;
                self.settings = false;
                self.load += 1;
                self.loading = false;
                self.reset_view();
                self.media = Media::Picture(Box::new(Picture::new(img, saved.is_some())));
                self.files = saved.iter().cloned().collect();
                if let Some(path) = saved.clone() {
                    let load = self.load;
                    self.spawn(move || Job::Files(load, folder::siblings(&path)));
                }
                self.path = saved;
                self.tool = tool;
                tx.set_title(self.title());
            }
        }
    }

    /// Suelta lo que haya abierto: al cerrar la ventana, Vektor sigue en la bandeja.
    fn unload(&mut self, tx: &mut Tx) {
        self.load += 1;
        self.loading = false;
        self.reset_view();
        (self.media, self.path, self.files) = (Media::Empty, None, vec![]);
        self.status = None;
        self.settings = false;
        tx.set_title(self.title());
        self.window = false;
        self.install_if_idle();
    }

    // --- Actualizar ---

    /// Abre Configuración, también desde la bandeja.
    pub fn open_settings(&mut self) {
        self.show();
        self.commit_text();
        self.settings = true;
        self.startup = prefs::startup();
        if self.search != Search::Running {
            self.search = Search::Idle;
        }
    }

    pub fn set_startup(&mut self, on: bool, tx: &mut Tx) {
        if let Err(e) = prefs::set_startup(on) {
            self.say(format!("No se pudo cambiar el inicio con Windows: {e}"), tx);
        }
        self.startup = prefs::startup();
    }

    /// Cambia una preferencia y la guarda.
    pub fn prefer(&mut self, tx: &mut Tx, change: impl FnOnce(&mut Prefs)) {
        change(&mut self.prefs);
        if let Err(e) = self.prefs.save() {
            self.say(format!("No se pudo guardar la configuración: {e}"), tx);
        }
    }

    /// Pregunta en qué carpeta guardar las capturas.
    pub fn choose_shot_folder(&mut self, tx: &mut Tx) {
        let directory = Some(self.prefs.folder.clone()).filter(|f| f.is_dir());
        let options = FileDialogOptions { title: "Carpeta de las capturas".into(), directory, ..FileDialogOptions::new() };
        tx.open_folder(options, |s: &mut Vektor, answer, tx| match answer {
            Ok(Some(folder)) => s.prefer(tx, |p| p.folder = folder),
            Ok(None) => {}
            Err(e) => s.say(format!("No se pudo abrir el diálogo: {e}"), tx),
        });
    }

    /// Busca una versión nueva porque se pidió. El resultado se ve en Configuración.
    pub fn check_update(&mut self) {
        if self.search == Search::Running {
            return;
        }
        if !update::installed() {
            self.search = Search::Failed("Esta copia no se actualiza sola: no la puso el instalador".into());
            return;
        }
        self.search = Search::Running;
        self.spawn(|| Job::Checked(update::check(), true));
    }

    pub fn checked(&mut self, result: Result<Option<Ready>, String>, asked: bool) {
        if asked {
            self.search = match &result {
                Ok(Some(_)) => Search::Idle,
                Ok(None) => Search::Latest,
                Err(e) => Search::Failed(format!("No se pudo buscar: {e}")),
            };
        }
        // Sin conexión, por ejemplo, ya se volverá a intentar.
        if let Ok(Some(ready)) = result {
            // Un «Más tarde» vale para esa versión.
            self.offer |= self.update.as_ref() != Some(&ready);
            self.update = Some(ready);
            self.install_if_idle();
        }
    }

    /// Sin ventana ni capturas a medias nadie nota el cambio.
    fn install_if_idle(&mut self) {
        if !self.window && !self.capturing && self.previews == 0 {
            self.install(Reopen::Background);
        }
    }

    fn install(&mut self, reopen: Reopen) {
        if self.updating {
            return;
        }
        let Some(ready) = self.update.clone() else { return };
        (self.updating, self.offer) = (true, false);
        if reopen == Reopen::Nothing {
            // Este proceso termina ya: no puede esperar en un hilo.
            let _ = update::launch(&ready, reopen);
        } else {
            self.spawn(move || Job::NotUpdated(update::launch(&ready, reopen).and_then(update::wait)));
        }
    }

    /// El instalador pide que Vektor se cierre: que no lance otro.
    pub fn forget_update(&mut self) { self.update = None; }

    /// Enseña la ventana, la cree o no de nuevo.
    pub fn show(&mut self) {
        self.window = true;
        if let Some(app) = &self.app {
            app.open();
        }
    }

    fn reset_view(&mut self) {
        self.cancel_edits();
        self.viewport.fit();
        self.tool = Tool::Pan;
    }

    pub fn open(&mut self, path: PathBuf, tx: &mut Tx) {
        let path = std::path::absolute(&path).unwrap_or(path);
        if !path.is_file() {
            return self.say(format!("No existe: {}", path.display()), tx);
        }
        if !folder::is_media(&path) {
            return self.say(format!("Formato no compatible: {}", folder::name(&path)), tx);
        }
        self.load += 1;
        let load = self.load;
        if !self.files.contains(&path) {
            let from = path.clone();
            self.spawn(move || Job::Files(load, folder::siblings(&from)));
        }
        if folder::is_video(&path) {
            self.loading = false;
            self.reset_view();
            self.media = Media::Empty;
            let video = Video::open(&path, self.waker.clone(), self.volume, self.muted, tx.clock());
            self.media = Media::Video(Box::new(video));
            self.path = Some(path);
            tx.set_title(self.title());
            tx.wake_after(Duration::from_millis(50));
        } else {
            self.loading = true;
            self.spawn(move || {
                let result = image::load(&path);
                Job::Loaded(load, path, result)
            });
        }
    }

    pub fn step(&mut self, by: isize, tx: &mut Tx) {
        let at = self.path.as_ref().and_then(|p| self.files.iter().position(|f| f == p));
        let Some(at) = at.filter(|_| self.files.len() > 1) else { return };
        let next = (at as isize + by).rem_euclid(self.files.len() as isize) as usize;
        self.request(Intent::Open(self.files[next].clone()), tx);
    }

    pub fn open_dialog(&mut self, tx: &mut Tx) {
        let all: Vec<&str> = folder::IMAGES.iter().chain(folder::VIDEOS).copied().collect();
        let options = FileDialogOptions { title: "Abrir".into(), directory: self.dir(), ..FileDialogOptions::new() }
            .filter("Imágenes y video", &all);
        tx.open_file(options, |s: &mut Vektor, answer, tx| match answer {
            Ok(Some(path)) => s.request(Intent::Open(path), tx),
            Ok(None) => {}
            Err(e) => s.say(format!("No se pudo abrir el diálogo: {e}"), tx),
        });
    }

    fn dir(&self) -> Option<PathBuf> { self.path.as_deref().and_then(Path::parent).map(Path::to_path_buf) }

    // --- Edición ---

    pub fn set_tool(&mut self, tool: Tool) {
        self.commit_text();
        self.cancel_edits();
        self.tool = tool;
    }

    pub fn add(&mut self, item: Annotation) {
        self.push(|doc| {
            let mut next = doc.clone();
            next.items.push(item);
            next
        });
    }

    pub fn commit_text(&mut self) {
        let Some(draft) = self.text.take() else { return };
        let text = draft.edit.text.to_string();
        if !text.trim().is_empty() {
            self.add(Annotation { kind: Kind::Text { at: draft.at, text }, style: self.style });
        }
    }

    pub fn apply_crop(&mut self, tx: &mut Tx) {
        let Some(rect) = self.crop.take() else { return };
        let Some((img, at)) = self.picture().and_then(|p| p.doc().img.crop(rect)) else {
            return self.say("El recorte está vacío", tx);
        };
        let (dx, dy) = (-(at[0] as f32), -(at[1] as f32));
        self.push(|doc| Doc { img, items: doc.items.iter().map(|i| i.shifted(dx, dy)).collect() });
        self.viewport.fit();
        self.tool = Tool::Pan;
    }

    pub fn undo(&mut self, redo: bool) {
        if self.cancel_edits() {
            return;
        }
        if let Media::Picture(p) = &mut self.media {
            let before = [p.doc().img.w, p.doc().img.h];
            let _ = if redo { p.history.redo() } else { p.history.undo() };
            if before != [p.doc().img.w, p.doc().img.h] {
                self.viewport.fit();
            }
        }
    }

    // --- Copiar y guardar ---

    /// Entrega a `then` los píxeles finales, con las anotaciones ya dibujadas.
    fn render(&mut self, tx: &mut Tx, then: impl FnOnce(&mut Vektor, Img, u64, &mut Tx) + 'static) {
        self.commit_text();
        let Some(p) = self.picture() else {
            self.saving = false;
            return;
        };
        let (doc, rev, load) = (p.doc().clone(), p.history.rev(), self.load);
        if doc.items.is_empty() {
            return then(self, doc.img, rev, tx);
        }
        let size = [doc.img.w as f32, doc.img.h as f32];
        let layer = annotate::layer(doc.items.iter(), size, 1.0);
        let options = SubtreeCaptureOptions::new().scale(1.0);
        tx.capture_el_with(layer, (size[0], size[1]), options, move |s: &mut Vektor, result, tx| {
            if s.load != load {
                s.saving = false;
                return;
            }
            let base = &doc.img;
            match result.map(|pixels| pixels.to_rgba()) {
                Ok(Some((w, h, over))) if (w, h) == (base.w, base.h) => {
                    let mut img = Img::new(w, h, image::composite(&base.rgba, &over));
                    img.reduced = base.reduced;
                    then(s, img, rev, tx);
                }
                Ok(_) => s.failed("No se pudieron dibujar las anotaciones", tx),
                Err(e) => s.failed(format!("No se pudieron dibujar las anotaciones: {e}"), tx),
            }
        });
    }

    fn failed(&mut self, why: impl Into<String>, tx: &mut Tx) {
        self.saving = false;
        self.pending = None;
        self.say(why, tx);
    }

    pub fn copy(&mut self, tx: &mut Tx) {
        self.render(tx, |s, img, rev, tx| {
            let Some(images) = &s.images else { return };
            let image = images.rgba(img.w, img.h, img.rgba.clone());
            // Rune la prepara en otro hilo, y copiarla antes de que acabe falla con NotReady.
            if let Err(e) = image.wait() {
                return s.say(format!("No se pudo copiar: {e:?}"), tx);
            }
            let load = s.load;
            tx.copy_image_then(&image, move |s: &mut Vektor, result, tx| match result {
                Ok(()) => {
                    // Una captura ya copiada no se da por perdida al cerrar.
                    if s.path.is_none() && s.load == load {
                        if let Media::Picture(p) = &mut s.media {
                            p.saved = Some(rev);
                        }
                    }
                    tx.set_title(s.title());
                    s.say_done(Done::Copy, "Copiado al portapapeles", tx);
                }
                Err(e) => s.say(format!("No se pudo copiar: {e:?}"), tx),
            });
        });
    }

    /// Guarda encima del archivo abierto, o pregunta dónde si no se puede.
    pub fn save(&mut self, tx: &mut Tx) {
        let Some(p) = self.picture() else { return };
        let target = self.path.clone().filter(|path| image::can_write(path) && !p.doc().img.reduced);
        match target {
            Some(_) if !self.dirty() && self.text.is_none() => self.say("No hay cambios que guardar", tx),
            Some(path) => self.save_to(path, tx),
            None => self.save_as(tx),
        }
    }

    pub fn save_as(&mut self, tx: &mut Tx) {
        if self.picture().is_none() {
            return;
        }
        self.commit_text();
        let stem = self.path.as_deref().and_then(Path::file_stem).map(|s| s.to_string_lossy().into_owned());
        let extension = self.path.as_deref().filter(|p| image::can_write(p)).map_or("png".into(), folder::ext);
        let name = format!("{}.{extension}", stem.unwrap_or_else(|| self.shot.clone()));
        let mut filters = vec![("PNG", vec!["png"]), ("JPEG", vec!["jpg", "jpeg"]), ("WebP", vec!["webp"]), ("BMP", vec!["bmp"])];
        // El tipo del archivo abierto, primero.
        filters.sort_by_key(|(_, e)| !e.contains(&extension.as_str()));
        let mut options = FileDialogOptions::new();
        options.title = "Guardar como".into();
        options.directory = self.dir();
        options.file_name = Some(name);
        for (label, extensions) in &filters {
            options = options.filter(*label, extensions);
        }
        tx.save_file(options, |s: &mut Vektor, answer, tx| match answer {
            Ok(Some(mut path)) => {
                if folder::ext(&path).is_empty() {
                    path.set_extension("png");
                }
                if image::can_write(&path) {
                    s.save_to(path, tx);
                } else {
                    s.failed("Usa la extensión png, jpg, webp o bmp", tx);
                }
            }
            Ok(None) => s.pending = None,
            Err(e) => s.failed(format!("No se pudo abrir el diálogo: {e}"), tx),
        });
    }

    fn save_to(&mut self, path: PathBuf, tx: &mut Tx) {
        if self.saving {
            return;
        }
        self.saving = true;
        self.render(tx, move |s, img, rev, _| {
            let load = s.load;
            s.spawn(move || {
                let result = image::save(&path, img.w, img.h, &img.rgba);
                Job::Saved { path, load, rev, result }
            });
        });
    }

    // --- Captura ---

    pub fn capture(&mut self, mode: Mode, _: &mut Tx) {
        if !self.capturing {
            self.capturing = true;
            let sound = self.prefs.sound;
            self.spawn(move || Job::Shot(capture::take(mode, sound)));
        }
    }

    // --- Teclado ---

    pub fn volume_by(&mut self, by: f32) { self.set_volume(self.volume + by); }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        self.muted = false;
        self.sync_sound();
    }

    pub fn toggle_mute(&mut self) {
        self.muted = !self.muted;
        self.sync_sound();
    }

    fn sync_sound(&mut self) {
        let (volume, muted) = (self.volume, self.muted);
        if let Some(v) = self.video() {
            v.player.set_volume(volume);
            v.player.set_muted(muted);
        }
    }

    pub fn zoom(&mut self, factor: f32) {
        let stage = self.stage.get();
        let img = self.image_size();
        self.viewport.zoom_at([stage[0] / 2.0, stage[1] / 2.0], factor, stage, img);
    }

    fn escape(&mut self, tx: &mut Tx) {
        if self.pending.take().is_some() || self.cancel_edits() {
            return;
        }
        if self.full.get() {
            tx.set_full_screen(false);
        } else {
            self.tool = Tool::Pan;
        }
    }

    fn command(&mut self, c: char, shift: bool, tx: &mut Tx) -> bool {
        match c {
            'o' => self.open_dialog(tx),
            's' if shift => self.save_as(tx),
            's' => self.save(tx),
            'c' => self.copy(tx),
            ',' => self.open_settings(),
            'z' => self.undo(shift),
            'y' => self.undo(true),
            '0' => self.viewport.fit(),
            '1' => self.viewport.actual_size(),
            '+' | '=' => self.zoom(1.25),
            '-' => self.zoom(0.8),
            _ => return false,
        }
        true
    }

    fn letter(&mut self, t: &str, tx: &mut Tx) -> bool {
        if t == "f" {
            tx.toggle_full_screen();
            return true;
        }
        if let Some(v) = self.video() {
            match t {
                " " => v.toggle(),
                "m" => self.toggle_mute(),
                _ => return false,
            }
            self.wake_controls(tx);
            return true;
        }
        if self.picture().is_none() {
            return false;
        }
        let tool = match t {
            "v" => Tool::Pan,
            "c" => Tool::Crop,
            "t" => Tool::Text,
            "r" => Tool::Rect,
            "e" => Tool::Ellipse,
            "a" => Tool::Arrow,
            "l" => Tool::Line,
            "+" | "-" => {
                self.zoom(if t == "+" { 1.25 } else { 0.8 });
                return true;
            }
            _ => return false,
        };
        self.set_tool(tool);
        true
    }

    /// Enseña los controles del video y programa cuándo ocultarlos.
    pub fn wake_controls(&mut self, tx: &mut Tx) {
        let now = tx.clock();
        if let Some(v) = self.video_mut() {
            v.last_move = now;
            v.controls = true;
        }
    }
}

pub fn setup(s: &mut Vektor, waker: Waker) {
    s.images = Some(ImageCache::new(waker.clone()));
    s.waker = Some(waker);
}

pub fn on_key(s: &mut Vektor, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.pending.is_some() {
        if ev.key == Key::Escape {
            s.pending = None;
        }
        return ev.key == Key::Escape;
    }
    if s.settings {
        if ev.key == Key::Escape {
            s.settings = false;
        }
        return ev.key == Key::Escape;
    }
    if let Key::Command(c) = ev.key {
        return s.command(c, ev.mods.shift, tx);
    }
    if s.text.is_some() && ev.key != Key::Escape {
        return false;
    }
    let is_video = s.video().is_some();
    match &ev.key {
        Key::Escape => s.escape(tx),
        Key::Enter if s.crop.is_some() => s.apply_crop(tx),
        Key::Function(11) => tx.toggle_full_screen(),
        Key::PageDown => s.step(1, tx),
        Key::PageUp => s.step(-1, tx),
        Key::Left | Key::Right => {
            let by = if ev.key == Key::Right { 1 } else { -1 };
            match s.video() {
                Some(v) if !ev.mods.shift => v.skip(5.0 * by as f64),
                _ => s.step(by, tx),
            }
            s.wake_controls(tx);
        }
        Key::Up | Key::Down if is_video => {
            s.volume_by(if ev.key == Key::Up { 0.05 } else { -0.05 });
            s.wake_controls(tx);
        }
        Key::Text(t) if !ev.mods.cmd && !ev.mods.alt => return s.letter(&t.to_lowercase(), tx),
        _ => return false,
    }
    true
}

pub fn on_close(s: &mut Vektor, tx: &mut Tx) -> CloseResponse {
    s.commit_text();
    if s.dirty() {
        s.request(Intent::Close, tx);
        return CloseResponse::Defer;
    }
    s.unload(tx);
    CloseResponse::Close
}

pub fn poll(s: &mut Vektor, _: f64, tx: &mut Tx) -> bool {
    let mut changed = drain(s, tx);
    if s.app.as_ref().is_some_and(|app| !app.take_shortcut_errors().is_empty()) {
        s.say("Otro programa usa los atajos de captura (¿ShareX?). Ciérralo y vuelve a abrir Vektor", tx);
        changed = true;
    }
    let now = tx.clock();
    if s.status.as_ref().is_some_and(|n| now >= n.until) {
        s.status = None;
        changed = true;
    }
    if let Some(v) = s.video_mut() {
        let show = v.should_show(now);
        let time = v.time();
        changed |= show != v.controls || (show && time != v.shown_time);
        (v.controls, v.shown_time) = (show, time);
        if v.player.is_playing() || v.player.is_seeking() {
            // Con los controles ocultos no hay nada que refrescar salvo el final del video.
            tx.wake_after(Duration::from_millis(if show { 50 } else { 500 }));
        }
    }
    changed
}

fn drain(s: &mut Vektor, tx: &mut Tx) -> bool {
    let mut any = false;
    while let Ok(job) = s.done.try_recv() {
        any = true;
        finish(s, job, tx);
    }
    any
}

fn finish(s: &mut Vektor, job: Job, tx: &mut Tx) {
    match job {
        Job::Files(load, files) if load == s.load => s.files = files,
        Job::Loaded(load, path, result) if load == s.load => {
            s.loading = false;
            match result {
                Ok(img) => {
                    s.reset_view();
                    if img.reduced {
                        s.say("Imagen muy grande: se muestra reducida", tx);
                    }
                    s.media = Media::Picture(Box::new(Picture::new(img, true)));
                }
                Err(e) => {
                    // Se queda en este archivo para poder seguir recorriendo la carpeta.
                    s.reset_view();
                    s.media = Media::Empty;
                    s.say(format!("No se pudo abrir {}: {e}", folder::name(&path)), tx);
                }
            }
            s.path = Some(path);
            tx.set_title(s.title());
        }
        Job::Files(..) | Job::Loaded(..) => {}
        Job::Saved { path, load, rev, result } => {
            s.saving = false;
            if let Err(e) = result {
                return s.failed(format!("No se pudo guardar: {e}"), tx);
            }
            s.say_done(Done::Save, format!("Guardado: {}", folder::name(&path)), tx);
            if load != s.load {
                return;
            }
            if let Media::Picture(p) = &mut s.media {
                p.saved = Some(rev);
            }
            if !s.files.contains(&path) {
                let from = path.clone();
                s.spawn(move || Job::Files(load, folder::siblings(&from)));
            }
            s.path = Some(path);
            tx.set_title(s.title());
            if let Some(intent) = s.pending.take() {
                s.request(intent, tx);
            }
        }
        Job::Shot(result) => {
            s.capturing = false;
            capture::bring_back();
            match result {
                Ok(Some(mut shot)) => {
                    s.previews += 1;
                    // La miniatura no espera al disco, pero lo que se elija en ella sí.
                    let (done, saved) = std::sync::mpsc::channel();
                    if s.prefs.auto_save {
                        let (folder, name, img) = (s.prefs.folder.clone(), shot.name.clone(), shot.img.clone());
                        s.spawn(move || {
                            let result = keep(&folder, &name, &img);
                            let _ = done.send(result.clone().ok());
                            Job::AutoSaved(result.map(drop))
                        });
                    } else {
                        drop(done);
                    }
                    s.spawn(move || {
                        let choice = capture::preview(shot.img.clone());
                        shot.saved = saved.recv().ok().flatten();
                        Job::Preview(shot, choice)
                    });
                }
                Ok(None) => s.install_if_idle(),
                Err(e) => {
                    s.show();
                    s.say(format!("No se pudo capturar: {e}"), tx);
                }
            }
        }
        Job::Preview(_, Choice::Dismiss) => {
            s.previews -= 1;
            s.install_if_idle();
        }
        Job::AutoSaved(Ok(())) => {}
        Job::AutoSaved(Err(e)) => {
            s.show();
            s.say(format!("No se pudo guardar la captura: {e}"), tx);
        }
        Job::Checked(result, asked) => s.checked(result, asked),
        Job::NotUpdated(result) => {
            // Se olvida hasta la próxima búsqueda, para no insistir en bucle.
            (s.updating, s.update) = (false, None);
            if s.window {
                let why = result.err().unwrap_or_else(|| "vuelve a abrir Vektor".into());
                s.say(format!("No se pudo actualizar: {why}"), tx);
            }
        }
        Job::Preview(shot, choice) => {
            s.previews -= 1;
            s.show();
            s.request(Intent::Shot(shot, if choice == Choice::Edit { Tool::Arrow } else { Tool::Pan }), tx);
        }
    }
}

/// Guarda una captura con un nombre que no pise ningún archivo.
pub fn keep(folder: &Path, name: &str, img: &Img) -> Result<PathBuf, String> {
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    let path = prefs::free_path(folder, name);
    image::save(&path, img.w, img.h, &img.rgba).map(|()| path)
}
