use eframe::egui::{self, Context, Key, Ui};
use np_core::{Settings, StreamInfo};
use np_db::{Db, List};
use std::{path::Path, sync::mpsc};
#[cfg(feature = "mpv")]
mod surface;
mod thumb;
const CONFIG: &str = "settings.json";
const TABS: [&str; 5] = [
    "Buscar",
    "Suscripciones",
    "Biblioteca",
    "Reproductor",
    "Ajustes",
];
type Reply = Result<serde_json::Value, String>;
struct App {
    start: Option<std::time::Instant>,
    #[cfg(feature = "mpv")]
    player: Option<np_player::Player>,
    #[cfg(feature = "mpv")]
    reusable: bool,
    #[cfg(feature = "mpv")]
    surface: Option<surface::Surface>,
    db: Db,
    s: Settings,
    cache: thumb::Cache,
    tab: usize,
    q: String,
    group: String,
    status: String,
    items: Vec<StreamInfo>,
    pending: Option<(String, mpsc::Receiver<Reply>)>,
    full: bool,
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = std::env::var_os("NP_TIMING").map(|_| std::time::Instant::now());
    let s = Settings::load(Path::new(CONFIG))?;
    let db = Db::open(Path::new("newpipe.db"))?;
    eframe::run_native(
        "NewPipe · Escritorio",
        eframe::NativeOptions {
            renderer: eframe::Renderer::Glow,
            ..Default::default()
        },
        Box::new(move |cc| {
            Ok(Box::new(App {
                start,
                #[cfg(feature = "mpv")]
                player: None,
                #[cfg(feature = "mpv")]
                reusable: false,
                #[cfg(feature = "mpv")]
                surface: None,
                cache: thumb::Cache::new(cc.egui_ctx.clone(), &s),
                db,
                s,
                tab: 0,
                q: String::new(),
                group: String::new(),
                status: String::new(),
                items: vec![],
                pending: None,
                full: false,
            }))
        }),
    )?;
    Ok(())
}
impl App {
    fn request(&mut self, ctx: &Context, cmd: &str, arg: String) {
        if self.pending.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some((cmd.into(), rx));
        self.status = "Cargando…".into();
        let ctx = ctx.clone();
        let instance = self.s.instance.clone();
        let cmd = cmd.to_owned();
        std::thread::spawn(move || {
            let r = (|| {
                np_extractor::Pool::with_instance(instance)
                    .map_err(|e| e.to_string())?
                    .submit(cmd, arg)?
                    .recv()
                    .map_err(|e| e.to_string())?
            })();
            let _ = tx.send(r);
            ctx.request_repaint();
        });
    }
    fn receive(&mut self, frame: &eframe::Frame) -> Result<(), String> {
        let Some((cmd, r)) = &self.pending else {
            return Ok(());
        };
        let result = match r.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return Ok(()),
            Err(_) => Err("Worker cerrado".into()),
        };
        let cmd = cmd.clone();
        self.pending = None;
        let mut v = result?;
        self.status.clear();
        if cmd == "info" {
            let item: StreamInfo = serde_json::from_value(v).map_err(|e| e.to_string())?;
            self.play(frame, item)?
        } else {
            if cmd == "channel" {
                v = v["videos"].take()
            }
            self.items = serde_json::from_value(v).map_err(|e| e.to_string())?;
            self.tab = 0;
        }
        Ok(())
    }
    #[cfg(not(feature = "mpv"))]
    fn play(&mut self, _: &eframe::Frame, _: StreamInfo) -> Result<(), String> {
        Err("Requiere --features mpv".into())
    }
    #[cfg(feature = "mpv")]
    fn play(&mut self, frame: &eframe::Frame, item: StreamInfo) -> Result<(), String> {
        let wid = if self.s.audio_only {
            None
        } else {
            if self.surface.is_none() {
                self.surface = Some(surface::Surface::new(frame)?)
            }
            self.surface.as_ref().map(|s| s.id)
        };
        let (url, audio) = np_player::select(&item.tracks, &self.s)?;
        if let Some(p) = &self.player
            && audio.is_none()
            && self.reusable
            && !self.s.audio_only
        {
            p.command(&["loadfile", url, "replace"])?;
        } else {
            self.player = None;
            self.player = Some(np_player::Player::open(&self.s, &item.tracks, wid)?);
            self.reusable = audio.is_none() && !self.s.audio_only;
        }
        self.tab = 3;
        self.status = item.title.clone();
        self.db
            .record(
                &item.title,
                &format!("https://www.youtube.com/watch?v={}", item.id),
                None,
            )
            .map_err(|e| e.to_string())
    }
    fn library(&mut self, ui: &mut Ui, subs: bool) {
        let lists = if subs {
            [("Canales", List::Subscriptions), ("Grupos", List::Groups)]
        } else {
            [("Playlists", List::Playlists), ("Historial", List::History)]
        };
        if subs {
            ui.horizontal(|ui| {
                ui.label("ID de canal");
                ui.text_edit_singleline(&mut self.q);
                ui.label("Grupo");
                ui.text_edit_singleline(&mut self.group);
                if ui.button("Añadir").clicked()
                    && let Err(e) = self.db.subscribe(
                        &self.q,
                        &format!("https://www.youtube.com/channel/{}", self.q),
                        &self.group,
                    )
                {
                    self.status = e.to_string()
                }
            });
        }
        for (title, list) in lists {
            ui.heading(title);
            match self.db.list(list) {
                Ok(rows) => {
                    for (name, url) in rows {
                        if ui.button(name).clicked() && !url.is_empty() {
                            let id = url.rsplit(['=', '/']).next().unwrap_or("").to_string();
                            self.request(ui.ctx(), if subs { "channel" } else { "info" }, id)
                        }
                    }
                }
                Err(e) => self.status = e.to_string(),
            }
        }
    }
    fn settings(&mut self, ui: &mut Ui) {
        ui.heading("Potato");
        ui.horizontal(|ui| {
            for h in [360, 480, 720, 1080] {
                ui.selectable_value(&mut self.s.height, h, format!("{h}p"));
            }
        });
        ui.horizontal(|ui| {
            for c in ["h264", "vp9"] {
                ui.selectable_value(&mut self.s.codec, c.into(), c);
            }
        });
        ui.checkbox(&mut self.s.audio_only, "Solo audio");
        ui.label("URL de Invidious · vacío para YouTube");
        ui.text_edit_singleline(&mut self.s.instance);
        ui.add(egui::Slider::new(&mut self.s.ahead_mib, 16..=24).text("Demux MiB"));
        ui.add(egui::Slider::new(&mut self.s.textures_mib, 1..=24).text("Texturas MiB"));
        ui.add(egui::Slider::new(&mut self.s.disk_mib, 0..=100).text("Disco MiB"));
        if ui
            .button("Guardar · reiniciar para aplicar caché")
            .clicked()
        {
            self.status = self
                .s
                .save(Path::new(CONFIG))
                .map_or_else(|e| e.to_string(), |_| "Guardado".into())
        }
    }
    fn search(&mut self, ui: &mut Ui, focus: bool) {
        ui.horizontal(|ui| {
            let edit = ui.text_edit_singleline(&mut self.q);
            if focus {
                edit.request_focus()
            }
            if ui.button("Buscar").clicked()
                || edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
            {
                self.request(ui.ctx(), "search", self.q.clone())
            }
        });
        egui::ScrollArea::vertical().show_rows(ui, 76., self.items.len(), |ui, range| {
            for i in range {
                let item = &self.items[i];
                let id = item.id.clone();
                let title = item.title.clone();
                let url = item.thumbnail.clone();
                ui.horizontal(|ui| {
                    self.cache.show(ui, &url);
                    if ui.button("+ Favoritos").clicked()
                        && let Err(e) = self.db.record(
                            &title,
                            &format!("https://www.youtube.com/watch?v={id}"),
                            Some("Favoritos"),
                        )
                    {
                        self.status = e.to_string()
                    }
                    if ui.button(title).clicked() {
                        self.request(ui.ctx(), "info", id)
                    }
                });
            }
        });
    }
}
impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ui.spacing_mut().button_padding = egui::vec2(9., 5.);
        ui.add_space(6.);
        self.cache.drain(&ctx);
        if let Err(e) = self.receive(frame) {
            self.status = e
        }
        let focus = ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::K));
        if focus {
            self.tab = 0
        }
        ui.horizontal_wrapped(|ui| {
            for (i, t) in TABS.iter().enumerate() {
                ui.selectable_value(&mut self.tab, i, *t);
            }
        });
        ui.separator();
        if !self.status.is_empty() {
            ui.label(&self.status);
        }
        ui.collapsing("Diagnóstico", |ui| {
            ui.label(format!(
                "RSS {} · Texturas {} KiB",
                rss(),
                self.cache.bytes / 1024
            ));
            #[cfg(feature = "mpv")]
            if let Some(p) = &self.player {
                for k in [
                    "hwdec-current",
                    "video-codec",
                    "width",
                    "height",
                    "demuxer-cache-duration",
                ] {
                    ui.label(format!("{k}   {}", p.property(k).unwrap_or_default()));
                }
            }
        });
        #[cfg(feature = "mpv")]
        let mut rect = None;
        match self.tab {
            0 => self.search(ui, focus),
            1 | 2 => {
                egui::ScrollArea::vertical().show(ui, |ui| self.library(ui, self.tab == 1));
            }
            3 => {
                ui.horizontal(|ui| {
                    if ui.button("Pantalla completa · F").clicked()
                        || ui.input(|i| i.key_pressed(Key::F))
                    {
                        self.full = !self.full;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.full))
                    }
                    #[cfg(feature = "mpv")]
                    if let Some(p) = &self.player {
                        for (label, key, args) in [
                            ("Pausa", Key::Space, &["cycle", "pause"][..]),
                            ("−5s", Key::ArrowLeft, &["seek", "-5"]),
                            ("+5s", Key::ArrowRight, &["seek", "5"]),
                            ("Vol−", Key::ArrowDown, &["add", "volume", "-5"]),
                            ("Vol+", Key::ArrowUp, &["add", "volume", "5"]),
                        ] {
                            if (ui.button(label).clicked() || ui.input(|i| i.key_pressed(key)))
                                && let Err(e) = p.command(args)
                            {
                                self.status = e
                            }
                        }
                        if ui.button("Audio · A").clicked() || ui.input(|i| i.key_pressed(Key::A))
                        {
                            self.s.audio_only = !self.s.audio_only;
                            let _ = p.command(&[
                                "set",
                                "vid",
                                if self.s.audio_only { "no" } else { "auto" },
                            ]);
                        }
                    }
                });
                #[cfg(feature = "mpv")]
                if self.player.is_some() && !self.s.audio_only {
                    let r = ui.available_rect_before_wrap();
                    rect = Some(
                        [r.left(), r.top(), r.width(), r.height()]
                            .map(|n| (n * ctx.pixels_per_point()) as i32),
                    );
                }
            }
            _ => self.settings(ui),
        }
        #[cfg(feature = "mpv")]
        if let Some(s) = &self.surface {
            s.place(rect)
        }
        if let Some(start) = self.start.take() {
            eprintln!("Primer cuadro UI listo {:?}", start.elapsed());
        }
    }
}
#[cfg(not(windows))]
fn rss() -> String {
    std::fs::read_to_string("/proc/self/status")
        .unwrap_or_default()
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .unwrap_or("—")
        .into()
}
#[cfg(windows)]
fn rss() -> String {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn K32GetProcessMemoryInfo(h: isize, p: *mut usize, n: u32) -> i32;
    }
    let mut counters = [0usize; 10];
    let n = std::mem::size_of_val(&counters) as u32;
    if unsafe { K32GetProcessMemoryInfo(-1, counters.as_mut_ptr(), n) } == 0 {
        "—".into()
    } else {
        format!("{} KiB", counters[2] / 1024)
    }
}
