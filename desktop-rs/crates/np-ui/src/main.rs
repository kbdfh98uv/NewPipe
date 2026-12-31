use eframe::egui::{self, Context, Key, Ui};
use np_core::{Settings, StreamInfo};
use np_db::{Db, List};
use std::{
    collections::VecDeque,
    path::Path,
    sync::{Arc, mpsc},
};
mod browse;
mod controls;
mod player;
#[cfg(feature = "mpv")]
mod surface;
mod thumb;
mod training;
mod watch;
const CONFIG: &str = "settings.json";

// Immediate egui requests schedule a second settling frame. Worker results
// are already complete, so let concurrent completions share one repaint.
fn notify_ready(ctx: &Context) {
    ctx.request_repaint_after(std::time::Duration::from_millis(3));
}
use np_extractor::Page;
enum Content {
    Video(Box<StreamInfo>, Option<String>),
    Browse(Page),
}
type Reply = Result<(Content, String), String>;

struct LoadJob {
    instance: String,
    request: Arc<(String, String)>,
    automatic: bool,
    nano: bool,
    alternate: bool,
    reply: mpsc::SyncSender<Reply>,
}

impl LoadJob {
    // App permits one request at a time. A rendezvous transfers ownership
    // only to a waiting worker. If it is retiring, start with the same job
    // on a new thread without blocking the UI or losing the request.
    fn dispatch(
        self,
        ctx: &Context,
        worker: &mut Option<mpsc::SyncSender<Self>>,
    ) -> std::io::Result<()> {
        let first = match worker {
            Some(tx) => match tx.try_send(self) {
                Ok(()) => return Ok(()),
                Err(mpsc::TrySendError::Full(job) | mpsc::TrySendError::Disconnected(job)) => job,
            },
            None => self,
        };
        let (tx, jobs) = mpsc::sync_channel::<Self>(0);
        let wake = ctx.clone();
        std::thread::Builder::new()
            .name("volt-loader".into())
            .stack_size(1024 * 1024)
            .spawn(move || {
                let mut job = first;
                loop {
                    let idle = std::time::Duration::from_secs(if job.nano { 5 } else { 30 });
                    job.run(&wake);
                    match jobs.recv_timeout(idle) {
                        Ok(next) => job = next,
                        Err(_) => break,
                    }
                }
            })?;
        *worker = Some(tx);
        Ok(())
    }

    fn run(self, ctx: &Context) {
        let Self {
            instance,
            request,
            automatic,
            nano,
            alternate,
            reply,
        } = self;
        let loaded = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            load_content(instance, &request.0, &request.1, automatic, nano)
        }))
        .unwrap_or_else(|_| Err("Error interno al cargar el contenido".to_owned()));
        let result = loaded.map_err(|error| {
            if alternate && !automatic {
                format!("Invidious · {error}")
            } else {
                error
            }
        });
        if reply.send(result).is_ok() {
            notify_ready(ctx);
        }
    }
}

fn load_content(instance: String, cmd: &str, arg: &str, automatic: bool, nano: bool) -> Reply {
    if cmd == "info" {
        let (item, server) = np_extractor::playback_item(&instance, arg, automatic)?;
        let rest = if automatic && !server.is_empty() {
            remaining(&instance, &server)
        } else {
            None
        };
        return Ok((Content::Video(Box::new(item), rest), server));
    }
    let (mut page, server) = match cmd {
        "cached-feed" => {
            let rows = np_db::with_feed(|s| Ok(serde_json::from_str(s)?))
                .map_err(|_| "Sin feed guardado".to_owned())?;
            (Page::Rows(rows), instance)
        }
        "feed" => {
            let pool = np_extractor::Pool::for_profile(instance.clone(), nano)
                .map_err(|e| e.to_string())?;
            let rows = pool.feed_streams(arg)?;
            drop(pool);
            let data = serde_json::to_string(&rows).map_err(|e| e.to_string())?;
            np_db::save_feed(&data).map_err(|e| e.to_string())?;
            (Page::Rows(rows), instance)
        }
        _ => np_extractor::browse(&instance, cmd, arg)?,
    };
    if let Page::Channel(profile) = &mut page {
        if profile.name.is_empty() {
            profile.name.clone_from(&profile.id);
        }
        for video in &mut profile.videos {
            if video.channel_id.is_empty() {
                video.channel_id.clone_from(&profile.id);
            }
            if video.author.is_empty() {
                video.author.clone_from(&profile.name);
            }
        }
    }
    Ok((Content::Browse(page), server))
}

const LAST_SERVER: &str = "playback-server.txt";
const MAX_QUEUE_ITEMS: usize = 256;

fn enqueue(queue: &mut VecDeque<String>, id: &str) -> bool {
    if queue.len() >= MAX_QUEUE_ITEMS {
        return false;
    }
    queue.push_back(id.to_owned());
    true
}

fn append_queue(queue: &mut VecDeque<String>, cursor: &mut usize, id: String) {
    if queue.len() >= MAX_QUEUE_ITEMS {
        queue.pop_front();
    }
    *cursor = queue.len();
    queue.push_back(id);
}
struct LibraryPage {
    list: List,
    index: usize,
    revision: (u64, i64),
    rows: Vec<(String, String)>,
}
struct App {
    diagnostics: Diagnostics,
    sized: bool,
    video_title: String,
    cover_tint: Option<egui::Color32>,
    channel_name: String,
    channel_id: String,
    profile: Option<np_core::ChannelInfo>,
    player_joined: bool,
    profile_joined: bool,
    topic: Option<usize>,
    generation: u64,
    reset_grid: bool,
    related: watch::Related,
    preferred: String,
    #[cfg(feature = "mpv")]
    candidate: Option<String>,
    #[cfg(feature = "mpv")]
    next_servers: Option<(String, String)>,

    #[cfg(feature = "mpv")]
    fallback: Option<std::sync::Arc<str>>,
    #[cfg(feature = "mpv")]
    // Last output mode actually applied, including an in-place vid toggle.
    opened_audio: bool,
    failed: bool,
    /// The last feed request left subscriptions out.
    feed_cut: bool,
    queue: VecDeque<String>,
    next_result: std::cell::OnceCell<Option<usize>>,
    cursor: usize,
    pending_jump: Option<usize>,
    #[cfg(feature = "mpv")]
    current: String,
    last: Option<Arc<(String, String)>>,
    page: u32,
    library_pages: [usize; 4],
    visible_pages: [Option<LibraryPage>; 2],
    library_checked: Option<std::time::Instant>,
    backup: String,
    confirm: Option<bool>,
    active: String,
    comments: watch::Discussion,
    expanded: bool,

    #[cfg(feature = "mpv")]
    retry: np_player::Retry,
    /// Last position written to the database, in seconds.
    #[cfg(feature = "mpv")]
    saved: f64,
    #[cfg(feature = "mpv")]
    deadline: Option<std::time::Instant>,
    #[cfg(feature = "mpv")]
    probe: Option<(bool, mpsc::Receiver<Vec<String>>)>,
    start: Option<std::time::Instant>,
    #[cfg(feature = "mpv")]
    player: Option<np_player::Player>,
    #[cfg(all(feature = "mpv", target_os = "linux"))]
    release_module_at: Option<std::time::Instant>,
    #[cfg(feature = "mpv")]
    player_snapshot: Option<player::State>,
    #[cfg(feature = "mpv")]
    player_poll_at: Option<std::time::Instant>,
    #[cfg(feature = "mpv")]
    buffering_since: Option<std::time::Instant>,
    #[cfg(feature = "mpv")]
    selected_height: u32,
    #[cfg(feature = "mpv")]
    surface: Option<surface::Surface>,
    /// Argumento (ruta local, ID o URL) abierto una vez al arrancar por el
    /// diagnóstico NP_BENCH_PLAY, para medir ventana completa (UI + player)
    /// sin depender de la red, o con ella cuando no es una ruta de archivo.
    #[cfg(feature = "mpv")]
    bench_play: Option<String>,
    /// Diagnóstico: ¿NP_BENCH_PLAY estaba activo al arrancar? Si lo está,
    /// los cambios de estado del reproductor se anotan en stderr.
    bench_diag: bool,
    /// Inicio de la corrida de diagnóstico (para cronometrar el fin).
    bench_t0: std::time::Instant,
    db: Db,
    s: Settings,
    cache: thumb::Cache,
    tab: usize,
    channel: String,
    submitted: Option<Arc<(String, String)>>,
    q: String,
    group: String,
    status: String,
    items: Vec<StreamInfo>,
    pending: Option<mpsc::Receiver<Reply>>,
    loader: Option<mpsc::SyncSender<LoadJob>>,
    full: bool,
    controls: controls::Controls,
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--bench-ui")) {
        return training::run();
    }
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_none() {
        return Err("Se necesita X11 o XWayland (DISPLAY)".into());
    }
    np_core::portable()?;
    let start = std::env::var_os("NP_TIMING").map(|_| std::time::Instant::now());
    let s = Settings::load(Path::new(CONFIG))?;
    s.configure_allocator();
    let db = Db::open(Path::new("newpipe.db"))?;
    eframe::run_native(
        "VoltTube",
        eframe::NativeOptions {
            renderer: eframe::Renderer::Glow,
            viewport: egui::ViewportBuilder::default()
                .with_icon(browse::app_icon())
                .with_inner_size(if s.nano() {
                    [800., 450.]
                } else {
                    [1152., 780.]
                })
                .with_min_inner_size([390., 260.]),
            ..Default::default()
        },
        Box::new(move |cc| {
            browse::theme(&cc.egui_ctx);
            let app = App::new(&cc.egui_ctx, s, db, start)?;
            #[cfg(all(feature = "mpv", target_os = "linux"))]
            let app = {
                let mut app = app;
                if app.s.hardware.is_empty() {
                    app.probe_hardware(&cc.egui_ctx, true);
                }
                app
            };
            Ok(Box::new(app))
        }),
    )?;
    Ok(())
}
impl App {
    fn new(
        ctx: &Context,
        s: Settings,
        db: Db,
        start: Option<std::time::Instant>,
    ) -> std::io::Result<Self> {
        Ok(Self {
            diagnostics: Default::default(),
            sized: false,
            video_title: String::new(),
            cover_tint: None,
            channel_name: String::new(),
            channel_id: String::new(),
            profile: None,
            player_joined: false,
            profile_joined: false,
            topic: None,
            generation: 0,
            reset_grid: false,
            related: Default::default(),
            preferred: std::fs::read_to_string(LAST_SERVER).unwrap_or_default(),
            #[cfg(feature = "mpv")]
            candidate: None,
            #[cfg(feature = "mpv")]
            next_servers: None,
            #[cfg(feature = "mpv")]
            fallback: None,
            #[cfg(feature = "mpv")]
            opened_audio: false,
            failed: false,
            feed_cut: false,
            queue: VecDeque::new(),
            next_result: Default::default(),
            cursor: 0,
            pending_jump: None,
            #[cfg(feature = "mpv")]
            current: String::new(),
            last: None,
            page: 1,
            library_pages: [0; 4],
            visible_pages: [None, None],
            library_checked: None,
            backup: "newpipe.zip".into(),
            confirm: None,
            active: String::new(),
            comments: Default::default(),
            expanded: false,

            start,
            #[cfg(feature = "mpv")]
            player: None,
            #[cfg(all(feature = "mpv", target_os = "linux"))]
            release_module_at: None,
            #[cfg(feature = "mpv")]
            player_snapshot: None,
            #[cfg(feature = "mpv")]
            player_poll_at: None,
            #[cfg(feature = "mpv")]
            buffering_since: None,
            #[cfg(feature = "mpv")]
            selected_height: 0,
            #[cfg(feature = "mpv")]
            retry: Default::default(),
            #[cfg(feature = "mpv")]
            saved: 0.,
            #[cfg(feature = "mpv")]
            deadline: None,
            #[cfg(feature = "mpv")]
            probe: None,
            #[cfg(feature = "mpv")]
            surface: None,
            #[cfg(feature = "mpv")]
            bench_play: std::env::var("NP_BENCH_PLAY").ok(),
            bench_diag: std::env::var("NP_BENCH_PLAY").is_ok(),
            bench_t0: std::time::Instant::now(),
            cache: thumb::Cache::new(ctx.clone(), &s)?,
            db,
            s,
            tab: 0,
            channel: String::new(),
            submitted: None,
            q: String::new(),
            group: String::new(),
            status: String::new(),
            items: vec![],
            pending: None,
            loader: None,
            full: false,
            controls: Default::default(),
        })
    }

    #[cfg(feature = "mpv")]
    fn probe_hardware(&mut self, ctx: &Context, quiet: bool) {
        let (tx, rx) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        if std::thread::Builder::new()
            .name("volt-hardware".into())
            .stack_size(768 * 1024)
            .spawn(move || {
                let _ = tx.send(np_player::detect());
                notify_ready(&ctx);
            })
            .is_ok()
        {
            self.probe = Some((quiet, rx));
        }
    }
    #[cfg(feature = "mpv")]
    fn checkpoint_progress(&mut self) {
        if self.current.is_empty() {
            return;
        }
        let position = self
            .player
            .as_ref()
            .and_then(|player| player.position())
            .or_else(|| self.player_snapshot.and_then(|state| state.position))
            .filter(|position| position.is_finite() && *position >= 0.0);
        if let Some(position) = position
            && (position - self.saved).abs() >= 1.0
        {
            let _ = self
                .db
                .progress(&self.current, Some((position * 1000.0) as i64));
            self.saved = position;
        }
    }

    #[cfg(feature = "mpv")]
    fn end_session(&mut self) {
        self.cover_tint = None;
        // Free the per-video allocations before the player's final heap trim.
        // Preserve the queue and any discussion that is still visible.
        self.player_snapshot = None;
        self.player_poll_at = None;
        self.buffering_since = None;
        self.deadline = None;
        self.candidate = None;
        self.next_servers = None;
        self.fallback = None;
        self.controls.new_item(StreamInfo::default());
        self.diagnostics = Default::default();
        if !self.comments.open {
            self.comments = Default::default();
        }
        // Destroy the mpv client before releasing its native parent.
        self.player = None;
        self.surface = None;
        // An unsuccessful open may also have populated the Linux module
        // cache, even when the frame started with no active player.
        #[cfg(target_os = "linux")]
        {
            let delay = std::time::Duration::from_secs(if self.s.nano() { 5 } else { 30 });
            self.release_module_at = Some(std::time::Instant::now() + delay);
        }
    }
    #[cfg(feature = "mpv")]
    fn events(&mut self, ctx: &Context) {
        if let Some((quiet, rx)) = &self.probe
            && let Ok(v) = rx.try_recv()
        {
            let quiet = *quiet;
            self.probe = None;
            if !quiet {
                self.status = if v.is_empty() {
                    format!(
                        "No se detectaron perfiles. Se conservan los confirmados: {:?}",
                        self.s.hardware
                    )
                } else {
                    format!("Perfiles {v:?}")
                };
            }
            if !v.is_empty() {
                for codec in v {
                    if !self.s.hardware.contains(&codec) {
                        self.s.hardware.push(codec);
                    }
                }
                if !quiet && let Err(e) = self.s.save(CONFIG.as_ref()) {
                    self.status = e.to_string();
                }
            }
        }
        let Some(p) = &mut self.player else { return };
        if !p.has_wakeup() {
            let c = ctx.clone();
            if let Err(e) = p.wake(move || notify_ready(&c)) {
                self.status = e;
                return;
            }
        }
        if let Some(deadline) = self.deadline {
            if deadline > std::time::Instant::now() {
                ctx.request_repaint_after(
                    deadline.saturating_duration_since(std::time::Instant::now()),
                );
                return;
            }
            self.deadline = None;
            if let Err(e) = p.resume(self.retry.position) {
                self.status = e
            }
        }
        let event = p.event(0.);
        let now = std::time::Instant::now();
        // mpv presents video independently. Only refresh the progress bar at
        // this cadence. User input, subtitles and player events wake us sooner.
        let tick = if self.tab != 3 || ctx.input(|i| i.viewport().minimized == Some(true)) {
            std::time::Duration::from_secs(5)
        } else if self.controls.speed <= 1. {
            std::time::Duration::from_secs(1)
        } else {
            std::time::Duration::from_millis(500)
        };
        let sound_changed = p.take_sound_changed();
        if p.take_controls_changed() || self.player_poll_at.is_none() {
            let mut state = player::State::read(p);
            if !state.paused && p.flag(c"paused-for-cache") == Some(true) {
                self.buffering_since.get_or_insert(now);
            } else {
                self.buffering_since = None;
            }
            self.controls.sound = Some((state.volume, state.muted));
            // A seek leaves no position for a moment; keep showing the last one.
            state.position = state
                .position
                .or(self.player_snapshot.and_then(|old| old.position));
            self.player_snapshot = Some(state);
            self.player_poll_at = Some(now);
        } else if let Some(state) = &mut self.player_snapshot {
            if sound_changed {
                state.read_sound(p);
                self.controls.sound = Some((state.volume, state.muted));
            }
            if !state.paused
                && self
                    .player_poll_at
                    .is_some_and(|last| now.duration_since(last) >= tick)
            {
                state.position = p.tick_position().or(state.position);
                self.player_poll_at = Some(now);
            }
        }
        if p.take_loaded() {
            #[cfg(target_os = "linux")]
            if let Some(surface) = &self.surface {
                surface.show_video();
            }
            if let Err(e) = self.controls.on_load(p) {
                self.status = e;
            }
        }
        if let Some(state) = self.player_snapshot {
            self.controls.tick(p, state.position.unwrap_or_default());
            if let Some(pos) = state.position {
                if pos > 0.
                    && let Some(server) = self.candidate.take()
                    && server != self.preferred
                {
                    let _ = std::fs::write(LAST_SERVER, &server);
                    self.preferred = server;
                }
                if np_player::progress_due(self.saved, pos) && !self.current.is_empty() {
                    let _ = self.db.progress(&self.current, Some((pos * 1000.) as i64));
                    self.saved = pos;
                }
                self.retry.position = pos;
            }
            if !state.paused {
                ctx.request_repaint_after(tick);
            }
        }
        if !self.opened_audio
            && p.take_decoder_changed()
            && let Some(hw) = p.property_cstr(c"hwdec-current")
            && matches!(
                hw.as_str(),
                "d3d11va" | "vaapi" | "d3d11va-copy" | "vaapi-copy"
            )
            && let Some(codec) = p.property_cstr(c"video-format")
            && !self.s.hardware.contains(&codec)
        {
            self.s.hardware.push(codec);
            let _ = self.s.save(CONFIG.as_ref());
        }
        // A single downshift per video. Never change the saved quality preference.
        if matches!(event, Ok(None))
            && self.pending.is_none()
            && !self.s.audio_only
            && self
                .buffering_since
                .is_some_and(|since| now.duration_since(since).as_secs() >= 8)
            && self.fallback.is_some()
            && self.selected_height > 0
        {
            // Once per selection, even when there is no lower compatible track.
            let below = std::mem::take(&mut self.selected_height);
            if self.bench_diag {
                eprintln!("NP_DIAG downshift from={below}");
            }
            match self.try_alternative(Some(below)) {
                Ok(true) => self.status = "Se redujo la calidad por falta de datos".into(),
                Ok(false) => (),
                Err(error) => {
                    self.status = error;
                    self.failed = true;
                }
            }
            return;
        }
        match event {
            Ok(Some(np_player::Outcome::Failed(code))) => {
                if self.bench_diag {
                    eprintln!(
                        "NP_DIAG failed code={code} buffering={:?}",
                        self.buffering_since
                    );
                }
                // If a fresh URL never started, prefer an untried server to retrying that URL.
                if self.candidate.is_some()
                    && self.pending.is_none()
                    && !self.s.direct_experimental
                    && self.s.instance.is_empty()
                    && matches!(code, -13 | -18 | -20)
                    && let Some((id, bases)) = self.next_servers.take()
                {
                    self.request_from(ctx, "info", id, bases);
                    return;
                }
                if let Some(d) = self.retry.delay(code) {
                    self.status = format!("Reconectando {}/3", self.retry.attempt);
                    self.deadline = Some(std::time::Instant::now() + d);
                    ctx.request_repaint_after(d)
                } else {
                    let error = match self.try_alternative(None) {
                        Ok(true) => {
                            self.status = "Probando pista alternativa".into();
                            return;
                        }
                        Ok(false) => format!("Error de reproducción {code}"),
                        Err(e) => e,
                    };
                    self.checkpoint_progress();
                    self.end_session();
                    self.failed = true;
                    self.status = error;
                }
            }
            Ok(Some(np_player::Outcome::Ended)) => {
                if self.bench_diag {
                    eprintln!("NP_DIAG ended t={:?}", self.bench_t0.elapsed());
                }
                self.status = "Fin de la reproducción".into();
                let _ = self.db.progress(&self.current, Some(0));
                self.end_session();
                if self.controls.autoplay && self.next_item().is_some() {
                    self.next(ctx);
                } else if self.controls.mini.is_some() {
                    self.mini(ctx);
                }
            }
            Ok(Some(np_player::Outcome::Closed)) => {
                if self.bench_diag {
                    eprintln!("NP_DIAG closed");
                }
                // The mpv core is gone: keep the saved position and do not advance.
                self.checkpoint_progress();
                self.end_session();
                self.status = "Reproductor cerrado".into();
            }
            Err(e) => {
                if self.bench_diag {
                    eprintln!("NP_DIAG err={e}");
                }
                self.status = e
            }
            _ => (),
        }
    }

    /// Commit the jump only after the requested item has opened.
    fn jump(&mut self, ctx: &Context, index: usize) {
        if self.pending.is_none()
            && let Some(id) = self.queue.get(index).cloned()
        {
            self.request(ctx, "info", id);
            if self.pending.is_some() {
                self.pending_jump = Some(index);
            }
        }
    }
    fn request(&mut self, ctx: &Context, cmd: &str, arg: String) {
        let base = np_extractor::route(&self.s, cmd, &self.preferred);
        self.request_from(ctx, cmd, arg, base)
    }
    fn request_from(&mut self, ctx: &Context, cmd: &str, arg: String, instance: String) {
        if self.pending.is_some() {
            return;
        }
        #[cfg(feature = "mpv")]
        if cmd == "info" {
            self.deadline = None;
            self.candidate = None;
            self.next_servers = None;
        }
        let (tx, rx) = mpsc::sync_channel(1);
        // The worker, pagination and retry UI share the same query, even
        // for a feed containing all subscribed channel IDs.
        let request = Arc::new((cmd.to_owned(), arg));
        if cmd.starts_with("search") {
            self.submitted = Some(request.clone());
        }
        self.last = Some(request.clone());
        self.pending = Some(rx);
        self.failed = false;
        self.status = "Cargando…".into();
        let alternate = self.s.instance.trim().is_empty() && !instance.is_empty();
        let nano = self.s.nano();
        let automatic =
            self.s.instance.trim().is_empty() && !self.s.direct_experimental && cmd == "info";
        let job = LoadJob {
            instance,
            request,
            automatic,
            nano,
            alternate,
            reply: tx,
        };
        if let Err(error) = job.dispatch(ctx, &mut self.loader) {
            self.pending = None;
            self.failed = true;
            self.status = error.to_string();
        }
    }
    fn receive(&mut self, frame: &eframe::Frame) -> Result<(), String> {
        let Some(r) = &self.pending else {
            return Ok(());
        };
        let result = match r.try_recv() {
            Ok(v) => v,
            Err(mpsc::TryRecvError::Empty) => return Ok(()),
            Err(_) => Err("Worker cerrado".into()),
        };
        self.pending = None;
        let jump = self.pending_jump.take();
        let (content, server) = result?;
        self.status.clear();
        self.active = server;
        self.next_result.take();
        match content {
            Content::Video(mut item, rest) => {
                #[cfg(not(feature = "mpv"))]
                let _ = rest;
                self.comments = Default::default();
                self.play(frame, &mut item)?;
                let id = std::mem::take(&mut item.id);
                #[cfg(feature = "mpv")]
                {
                    self.next_servers = rest.map(|servers| (id.clone(), servers));
                }
                let channel = std::mem::take(&mut item.channel_id);
                self.player_joined = self.subscribed(&channel);
                self.channel_id = channel;
                self.channel_name = std::mem::take(&mut item.author);
                self.video_title = std::mem::take(&mut item.title);
                self.controls.new_item(*item);
                if let Some(index) = jump.filter(|&index| self.queue.get(index) == Some(&id)) {
                    self.cursor = index;
                } else if self.queue.get(self.cursor) != Some(&id) {
                    append_queue(&mut self.queue, &mut self.cursor, id);
                }
                #[cfg(feature = "mpv")]
                {
                    self.candidate = np_extractor::PUBLIC
                        .contains(&self.active.as_str())
                        .then(|| self.active.clone());
                }
            }
            Content::Browse(page) => {
                let request = self.last.take();
                let cmd = request.as_ref().map_or("", |query| query.0.as_str());
                if !cmd.starts_with("search") {
                    self.clear_query();
                }
                match page {
                    Page::Channel(mut profile) => {
                        self.items = std::mem::take(&mut profile.videos);
                        self.profile_joined = self.subscribed(&profile.id);
                        self.profile = Some(profile);
                    }
                    Page::Rows(rows) => {
                        self.profile = None;
                        self.items = rows;
                    }
                }
                self.generation = self.generation.wrapping_add(1);
                self.reset_grid = true;
                self.tab = 0;
                if cmd == "feed" && self.feed_cut {
                    self.status = format!(
                        "El feed incluye solo las primeras {} suscripciones",
                        np_extractor::feed_limit_for_profile(self.s.nano())
                    );
                }
            }
        }
        Ok(())
    }
    /// Diagnostic: plays a local file through the regular playback path, or
    /// resolves a YouTube ID/URL with the extractor first, so benchmarks can
    /// measure UI + player together (RAM, CPU and GPU) in either mode.
    #[cfg(feature = "mpv")]
    fn bench_open(&mut self, arg: &str, frame: &mut eframe::Frame) {
        // Match the quality whose budget the measurement claims to verify.
        self.s.height = 480;
        self.tab = 3;
        let mut item = if Path::new(arg).is_file() {
            StreamInfo {
                id: "bench".into(),
                title: "bench".into(),
                tracks: vec![np_core::Track {
                    url: Arc::from(arg.to_owned().into_boxed_str()),
                    mime: "video/mp4".into(),
                    height: 480,
                    bitrate: 0,
                    fps: 30,
                    role: Default::default(),
                    label: String::new(),
                }],
                ..Default::default()
            }
        } else {
            match np_extractor::playback_item(&self.s.instance, arg, true) {
                Ok((item, _server)) => item,
                Err(error) => {
                    self.status = format!("NP_BENCH_PLAY: {error}");
                    return;
                }
            }
        };
        if self.bench_diag {
            for t in &item.tracks {
                eprintln!(
                    "NP_DIAG track h={} mime={} url={}",
                    t.height,
                    t.mime,
                    t.url.chars().take(160).collect::<String>()
                );
            }
        }
        if let Err(e) = self.play(frame, &mut item) {
            self.status = e;
        }
    }
    #[cfg(not(feature = "mpv"))]
    fn play(&mut self, _: &eframe::Frame, _: &mut StreamInfo) -> Result<(), String> {
        Err("Requiere --features mpv".into())
    }
    #[cfg(feature = "mpv")]
    fn play(&mut self, frame: &eframe::Frame, item: &mut StreamInfo) -> Result<(), String> {
        let pair = np_player::select_tracks(&item.tracks, &self.s)?;
        let wid = if self.s.audio_only {
            None
        } else {
            if self.surface.is_none() {
                self.surface = Some(surface::Surface::new(frame)?)
            }
            self.surface.as_ref().map(|s| s.id)
        };
        let current = format!("https://www.youtube.com/watch?v={}", item.id);
        self.checkpoint_progress();
        let (seconds, progress_warning) = match self.db.progress(&current, None) {
            Ok(milliseconds) => (milliseconds.max(0) as f64 / 1000., None),
            Err(error) => (0., Some(format!("No se pudo leer el progreso: {error}"))),
        };
        // Read the result row once before evicting grid textures. A single
        // color is sufficient for the ambient rim throughout playback.
        let row = self.items.iter().find(|row| row.id == item.id);
        let cover = row.map_or(item.thumbnail.as_str(), |row| row.thumbnail.as_str());
        let tint = if self.s.nano() {
            None
        } else {
            self.cache.accent(cover)
        };
        if let Some(row) = row {
            if item.author.is_empty() {
                item.author.clone_from(&row.author);
            }
            if item.channel_id.is_empty() {
                item.channel_id.clone_from(&row.channel_id);
            }
        }
        self.cache.player_visible(true);
        let reused = !self.controls.subtitle_loading()
            && self.player.as_mut().is_some_and(|p| {
                p.reload_selected(&self.s, pair, wid, seconds, false)
                    .is_ok()
            });
        if !reused {
            self.player = None;
            match np_player::Player::open_selected(&self.s, pair, wid, seconds) {
                Ok(player) => self.player = Some(player),
                Err(error) => {
                    self.end_session();
                    return Err(error);
                }
            }
            if self.s.audio_only {
                self.surface = None;
            }
            if let Some((volume, muted)) = self.controls.sound {
                self.mpv(&["set", "volume", &volume.to_string()]);
                self.mpv(&["set", "mute", if muted { "yes" } else { "no" }]);
            }
        }
        self.buffering_since = None;
        self.selected_height = pair.primary().height;
        self.fallback = Some(pair.primary().url.clone());
        self.diagnostics.updated = None;
        self.player_snapshot = self.player.as_ref().map(player::State::read);
        self.player_poll_at = Some(std::time::Instant::now());
        self.retry = Default::default();
        self.deadline = None;
        self.tab = 3;
        self.expanded = false;
        self.cover_tint = tint;
        self.status = progress_warning.unwrap_or_default();
        self.opened_audio = self.s.audio_only;

        self.current = current;
        self.retry.position = seconds;
        self.saved = seconds;
        if let Err(error) = self.db.record(&item.title, &self.current, None) {
            self.status = format!("{} · Historial no guardado: {error}", item.title);
        }
        Ok(())
    }
    fn subscribed(&self, id: &str) -> bool {
        !id.is_empty()
            && self
                .db
                .subscribed(&format!("https://www.youtube.com/channel/{id}"))
                .unwrap_or(false)
    }

    // Only the active profile and player show a subscription badge.
    fn refresh_subscriptions(&mut self) {
        self.player_joined = self.subscribed(&self.channel_id);
        self.profile_joined = self.profile.as_ref().is_some_and(|p| {
            if p.id == self.channel_id {
                self.player_joined
            } else {
                self.subscribed(&p.id)
            }
        });
    }

    fn join_channel(&mut self, id: &str, name: &str) {
        if id.is_empty()
            || !id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
        {
            return;
        }
        let url = format!("https://www.youtube.com/channel/{id}");
        self.status = match self.db.subscribe(name, &url, "") {
            Ok(()) => {
                self.player_joined |= self.channel_id == id;
                self.profile_joined |= self.profile.as_ref().is_some_and(|p| p.id == id);
                format!("Suscrito a {name}")
            }
            Err(e) => e.to_string(),
        };
    }
    fn library(&mut self, ui: &mut Ui, subs: bool) {
        if !subs {
            ui.heading("Cola");
            if self.queue.is_empty() {
                ui.label("La cola está vacía.");
            }
            let height = ui.spacing().interact_size.y.max(
                ui.text_style_height(&egui::TextStyle::Button) + 2. * ui.spacing().button_padding.y,
            );
            let count = self.queue.len();
            egui::ScrollArea::vertical()
                .id_salt("playback-queue")
                .max_height(240.)
                .show_rows(ui, height, count, |ui, visible| {
                    for i in visible {
                        if ui
                            .add(
                                egui::Button::new(&self.queue[i])
                                    .truncate()
                                    .min_size(egui::vec2(0., height)),
                            )
                            .clicked()
                        {
                            self.jump(ui.ctx(), i);
                        }
                    }
                });
        }
        let lists = if subs {
            [("Canales", List::Subscriptions), ("Grupos", List::Groups)]
        } else {
            [("Playlists", List::Playlists), ("Historial", List::History)]
        };
        if subs {
            let feed_limit = np_extractor::feed_limit_for_profile(self.s.nano());
            if ui
                .add_enabled(self.pending.is_none(), egui::Button::new("Actualizar feed"))
                .clicked()
            {
                match self.db.feed_ids(feed_limit) {
                    Ok((ids, cut)) => {
                        self.feed_cut = cut;
                        self.request(ui.ctx(), "feed", ids);
                    }
                    Err(error) => {
                        self.status = format!("No se pudieron leer las suscripciones · {error}")
                    }
                }
            }
            if ui.button("Último feed").clicked() {
                self.request(ui.ctx(), "cached-feed", String::new());
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("ID de canal");
                ui.text_edit_singleline(&mut self.channel);
                ui.label("Grupo");
                ui.text_edit_singleline(&mut self.group);
                if ui.button("Añadir").clicked() && !self.channel.trim().is_empty() {
                    match self.db.subscribe(
                        &self.channel,
                        &format!("https://www.youtube.com/channel/{}", self.channel),
                        &self.group,
                    ) {
                        Ok(()) => self.refresh_subscriptions(),
                        Err(e) => self.status = e.to_string(),
                    }
                }
            });
        }
        const SIZE: usize = 32;
        // Coalesce SQLite data_version reads while scrolling. Local edits
        // bypass this window. There is no timer or background refresh.
        let revision = if let Some(page) = &self.visible_pages[0]
            && page.revision.0 == self.db.list_revision()
            && page.list == lists[0].1
            && self
                .library_checked
                .is_some_and(|last| last.elapsed() < std::time::Duration::from_millis(500))
        {
            page.revision
        } else {
            match self.db.revision() {
                Ok(rev) => {
                    self.library_checked = Some(std::time::Instant::now());
                    rev
                }
                Err(e) => {
                    self.status = e.to_string();
                    return;
                }
            }
        };
        let mut request = None;
        for (index, (title, list)) in lists.into_iter().enumerate() {
            let page = &mut self.library_pages[index + if subs { 0 } else { 2 }];
            ui.heading(title);
            let slot = &mut self.visible_pages[index];
            if slot
                .as_ref()
                .is_none_or(|p| p.list != list || p.index != *page || p.revision != revision)
            {
                match self.db.page(list, *page * SIZE, SIZE + 1) {
                    Ok(rows) => {
                        *slot = Some(LibraryPage {
                            list,
                            index: *page,
                            revision,
                            rows,
                        })
                    }
                    Err(e) => {
                        self.status = e.to_string();
                        *slot = None;
                        continue;
                    }
                }
            }
            if let Some(cached) = slot {
                let rows = &cached.rows;
                if *page > 0 || rows.len() > SIZE {
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(*page > 0, egui::Button::new("Anterior"))
                            .clicked()
                        {
                            *page -= 1;
                        }
                        ui.label(format!("Página {}", *page + 1));
                        if ui
                            .add_enabled(rows.len() > SIZE, egui::Button::new("Siguiente"))
                            .clicked()
                        {
                            *page += 1;
                        }
                    });
                }
                for (name, url) in rows.iter().take(SIZE) {
                    if ui.button(name).clicked() && !url.is_empty() {
                        let id = url.rsplit(['=', '/']).next().unwrap_or("").to_string();
                        request = Some(id);
                    }
                }
            }
        }
        if let Some(id) = request {
            self.request(ui.ctx(), if subs { "channel" } else { "info" }, id);
        }
    }
    fn settings(&mut self, ui: &mut Ui) {
        ui.heading("Perfil de recursos");
        ui.horizontal_wrapped(|ui| {
            for (key, name) in [
                ("nano", "Nano · ultra bajo consumo"),
                ("potato", "Potato"),
                ("normal", "Normal"),
            ] {
                if ui.selectable_label(self.s.profile == key, name).clicked() {
                    self.s.preset(key);
                }
            }
        });
        ui.small("Guardá y reiniciá para aplicar todos los cambios.");
        ui.heading("Biblioteca");
        ui.horizontal_wrapped(|ui| {
            ui.text_edit_singleline(&mut self.backup);
            if ui.button("Importar ZIP").clicked() {
                self.confirm = Some(true)
            }
            if ui.button("Exportar ZIP").clicked() {
                self.confirm = Some(false)
            }
        });
        if let Some(import) = self.confirm {
            ui.label(if import {
                "¿Reemplazar toda la biblioteca local?"
            } else {
                "¿Crear una copia nueva?"
            });
            if ui.button("Confirmar").clicked() {
                let db = Path::new("newpipe.db");
                let file = Path::new(&self.backup);
                let result = if import {
                    np_db::import(file, db)
                } else {
                    np_db::export(db, file)
                };
                if import && result.is_ok() {
                    self.refresh_subscriptions();
                    self.visible_pages = [None, None];
                    self.library_pages = [0; 4];
                }
                self.status =
                    result.map_or_else(|e| e.to_string(), |_| "Operación completada".into());
                self.confirm = None
            }
            if ui.button("Cancelar").clicked() {
                self.confirm = None
            }
        }
        #[cfg(feature = "mpv")]
        if ui.button("Detectar aceleración").clicked() && self.probe.is_none() {
            self.probe_hardware(ui.ctx(), false);
        }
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
        if ui.checkbox(&mut self.s.audio_only, "Solo audio").changed() {
            ui.ctx().request_repaint();
        }
        ui.separator();
        ui.heading("Reproducción");
        if self.s.instance.trim().is_empty() {
            ui.checkbox(
                &mut self.s.direct_experimental,
                "YouTube directo (experimental)",
            );
            if self.s.direct_experimental {
                ui.label("Algunos videos pueden no estar disponibles.");
            } else {
                ui.label(
                    "Automática · Primero Invidious. Si no ofrece pistas, se consulta YouTube.",
                );
                ui.small("Al reproducir, los servidores públicos consultados reciben tu IP y el ID del video.");
            }
        } else {
            ui.label("Proveedor personalizado activo.");
        }
        ui.collapsing("Servidores y privacidad", |ui| {
            ui.label(
                "Dejá vacío para el modo automático. Podés usar hasta tres instancias Invidious.",
            );
            ui.text_edit_singleline(&mut self.s.instance);
            for server in np_extractor::PUBLIC {
                ui.small(server);
            }
        });
        let min = self.s.min_ahead();
        ui.add(egui::Slider::new(&mut self.s.back_mib, 0..=8).text("Retroceso MiB"));
        ui.add(egui::Slider::new(&mut self.s.ahead_mib, min..=24).text("Demux MiB"));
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
}
impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &Context, raw: &mut egui::RawInput) {
        // egui uses the maximum texture side as the initial glyph atlas
        // width. Avoid allocating a desktop GPU's full 16K width for text.
        let atlas = match self.s.profile.as_str() {
            "normal" => 4096,
            "nano" => 1024,
            _ => 2048,
        };
        raw.max_texture_side = Some(raw.max_texture_side.unwrap_or(atlas).min(atlas));
        if !self.sized
            && let Some(view) = raw.viewports.get(&egui::ViewportId::ROOT)
            && let (Some(screen), Some(inner)) = (view.monitor_size, view.inner_rect)
        {
            self.sized = true;
            let fit = (screen - egui::vec2(32., 60.))
                .max(egui::vec2(390., 260.))
                .min(inner.size());
            if fit != inner.size() && view.maximized != Some(true) && view.fullscreen != Some(true)
            {
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(fit));
            }
        }
    }
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        // One-shot benchmark entry point: open a local file through the normal
        // playback path, or resolve a YouTube ID/URL through the extractor.
        #[cfg(feature = "mpv")]
        if let Some(arg) = self.bench_play.take() {
            self.bench_open(&arg, frame);
        }
        self.check_timer(&ctx);
        #[cfg(feature = "mpv")]
        self.events(&ctx);
        if let Err(e) = self.receive(frame) {
            self.failed = true;
            self.status = e
        }
        #[cfg(feature = "mpv")]
        if self.player.is_some()
            && self.opened_audio != self.s.audio_only
            && self.pending.is_none()
            && self.deadline.is_none()
            && let Err(e) = self.sync_output(frame)
        {
            self.s.audio_only = self.opened_audio;
            self.status = e;
        }
        let focus = ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::K));
        if focus {
            self.tab = 0
        }
        if self.tab != 3 && self.controls.mini.is_some() {
            self.mini(&ctx);
        }
        let immersive = (self.full || self.controls.mini.is_some()) && self.tab == 3;
        let desktop = ui.available_width() >= 900.;
        if !immersive && !desktop {
            egui::Panel::bottom("navigation")
                .exact_size(62.)
                .resizable(false)
                .frame(egui::Frame::NONE.fill(egui::Color32::from_rgb(19, 19, 22)))
                .show(ui, |ui| self.nav(ui));
        }
        let margin = if ui.available_width() < 720. { 12 } else { 24 };
        egui::Frame::NONE
            .fill(egui::Color32::from_gray(15))
            .inner_margin(egui::Margin::symmetric(margin, 0))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                if !immersive {
                    self.header(ui, focus);
                    if desktop && (self.tab != 3 || self.expanded) {
                        self.sidebar(ui);
                    }
                    ui.add_space(14.);
                }
                // Navigation can change the active tab in the current frame.
                #[cfg(feature = "mpv")]
                self.cache
                    .player_visible(self.tab == 3 && self.player.is_some());
                let grid = self.tab == 0 && !self.items.is_empty();
                let related = self.tab == 3
                    && !self.items.is_empty()
                    && !immersive
                    && !self.controls.cinema
                    && self.controls.page.is_none()
                    && !self.comments.open
                    && ui.available_width() >= 960.;
                self.cache.begin_frame(&ctx, grid || related);
                // The player shows the video title under the video instead.
                if !matches!(self.tab, 0 | 3) {
                    ui.heading(
                        [
                            "Inicio",
                            "Suscripciones",
                            "Biblioteca",
                            "Reproductor",
                            "Ajustes",
                        ][self.tab],
                    );
                }
                if !self.status.is_empty() {
                    ui.label(&self.status);
                    if self.failed
                        && self.pending.is_none()
                        && let Some((cmd, arg)) = self.last.as_deref()
                    {
                        let retry = ui.button("Reintentar").clicked();
                        let mut alternate = false;
                        if cmd == "info"
                            && self.s.instance.is_empty()
                            && !arg.is_empty()
                            && arg
                                .bytes()
                                .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
                        {
                            alternate = self.s.direct_experimental
                                && ui.button("Probar con Invidious").clicked();
                            if ui.button("Copiar enlace de YouTube").clicked() {
                                ctx.copy_text(format!("https://www.youtube.com/watch?v={arg}"))
                            }
                        }
                        if alternate {
                            self.request_from(
                                &ctx,
                                "info",
                                arg.clone(),
                                np_extractor::public_order(&self.preferred),
                            );
                        } else if retry && let Some(last) = self.last.take() {
                            let (cmd, arg) = Arc::unwrap_or_clone(last);
                            self.request(&ctx, &cmd, arg);
                        }
                    }
                }
                if self.tab == 4 && !immersive {
                    ui.collapsing("Diagnóstico", |ui| {
                        self.diagnostics.refresh(
                            #[cfg(feature = "mpv")]
                            self.player.as_ref(),
                        );
                        ui.label(format!(
                            "Instancia {} · AV1 {} · Disco {} KiB · Pico {}",
                            if self.active.is_empty() {
                                "YouTube"
                            } else {
                                &self.active
                            },
                            self.s.hardware.iter().any(|s| s == "av1"),
                            self.cache
                                .disk_bytes()
                                .map_or_else(|| "…".into(), |n| (n / 1024).to_string()),
                            self.diagnostics.peak
                        ));
                        #[cfg(feature = "mpv")]
                        ui.label(format!("Reintentos {}/3", self.retry.attempt));
                        ui.label(format!(
                            "RSS {} · Texturas {} KiB",
                            self.diagnostics.rss,
                            self.cache.bytes / 1024
                        ));
                        #[cfg(feature = "mpv")]
                        if self.player.is_some() {
                            for (label, value) in &self.diagnostics.video {
                                ui.horizontal(|ui| {
                                    ui.weak(*label);
                                    ui.label(value.as_str());
                                });
                            }
                        }
                    });
                }
                #[cfg(feature = "mpv")]
                let mut rect = None;
                match self.tab {
                    0 => self.browse(ui),
                    1 | 2 => {
                        egui::ScrollArea::vertical().show(ui, |ui| self.library(ui, self.tab == 1));
                    }
                    3 => {
                        let _video = self.watch(ui);
                        #[cfg(feature = "mpv")]
                        {
                            rect = _video;
                        }
                    }
                    _ => {
                        egui::ScrollArea::vertical().show(ui, |ui| self.settings(ui));
                    }
                }
                #[cfg(feature = "mpv")]
                if let Some(s) = &self.surface {
                    s.place(rect)
                }
            });
        if !matches!(self.tab, 1 | 2) {
            self.visible_pages = [None, None];
        }
        if self.cache.finish_frame() {
            notify_ready(&ctx);
        }
        self.cache.reclaim_hidden(&ctx, self.s.nano());
        #[cfg(all(feature = "mpv", target_os = "linux"))]
        {
            // Keep rapid playlist transitions warm. Once idle, release the
            // cached module with one delayed repaint, never a polling loop.
            if self.player.is_some() {
                self.release_module_at = None;
            } else if let Some(deadline) = self.release_module_at {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                if remaining.is_zero() {
                    self.release_module_at = None;
                    np_player::Player::release_idle_module();
                } else {
                    ctx.request_repaint_after(remaining);
                }
            }
        }
        if let Some(start) = self.start.take() {
            eprintln!("Primer cuadro UI listo {:?}", start.elapsed());
        }
    }
}
#[derive(Default)]
struct Diagnostics {
    updated: Option<std::time::Instant>,
    rss: String,
    peak: String,
    #[cfg(feature = "mpv")]
    video: Vec<(&'static str, String)>,
}

impl Diagnostics {
    // Only sample when a diagnostic panel is actually being drawn.
    fn refresh(&mut self, #[cfg(feature = "mpv")] player: Option<&np_player::Player>) {
        if self
            .updated
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(1))
        {
            return;
        }
        self.updated = Some(std::time::Instant::now());
        (self.rss, self.peak) = memory();
        #[cfg(feature = "mpv")]
        {
            self.video.clear();
            if let Some(p) = player {
                let prop = |name| p.property_cstr(name).unwrap_or_else(|| "—".into());
                self.video.extend([
                    (
                        "Resolución",
                        format!("{} × {}", prop(c"width"), prop(c"height")),
                    ),
                    ("FPS", prop(c"container-fps")),
                    ("Video", prop(c"video-codec")),
                    ("Audio", prop(c"audio-codec-name")),
                    ("Decodificación", prop(c"hwdec-current")),
                    ("Cuadros perdidos", prop(c"frame-drop-count")),
                    ("Búfer (s)", prop(c"demuxer-cache-duration")),
                    ("Red (B/s)", prop(c"cache-speed")),
                ]);
            }
        }
    }
}

#[cfg(not(windows))]
fn memory() -> (String, String) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let mut current = "—";
    let mut peak = "—";
    for line in status.lines() {
        if let Some(value) = line.strip_prefix("VmRSS:") {
            current = value.trim();
        }
        if let Some(value) = line.strip_prefix("VmHWM:") {
            peak = value.trim();
        }
    }
    (current.into(), peak.into())
}
#[cfg(windows)]
fn memory() -> (String, String) {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn K32GetProcessMemoryInfo(h: isize, p: *mut usize, n: u32) -> i32;
    }
    let mut counters = [0usize; 10];
    let n = std::mem::size_of_val(&counters) as u32;
    if unsafe { K32GetProcessMemoryInfo(-1, counters.as_mut_ptr(), n) } == 0 {
        ("—".into(), "—".into())
    } else {
        (
            format!("{} KiB", counters[2] / 1024),
            format!("{} KiB", counters[1] / 1024),
        )
    }
}

fn remaining(order: &str, current: &str) -> Option<String> {
    let mut hosts = order.split(',');
    if !hosts.any(|s| s == current) {
        return None;
    }
    // An empty route makes one final direct request. It cannot produce
    // a public server candidate, so it cannot restart this chain.
    Some(hosts.collect::<Vec<_>>().join(","))
}
#[test]
fn never_repeat_failed_servers() {
    assert_eq!(remaining("a,b,c", "b").as_deref(), Some("c"));
    assert_eq!(remaining("a,b,c", "c").as_deref(), Some(""));
    assert_eq!(remaining("a,b,c", "unknown"), None);
}

#[test]
fn playback_queue_is_bounded() {
    let mut queue = VecDeque::new();
    let mut cursor = 0;

    for index in 0..MAX_QUEUE_ITEMS + 3 {
        append_queue(&mut queue, &mut cursor, index.to_string());
    }

    assert_eq!(queue.len(), MAX_QUEUE_ITEMS);
    assert_eq!(queue.front().map(String::as_str), Some("3"));
    assert_eq!(queue.back().map(String::as_str), Some("258"));
    assert_eq!(cursor, MAX_QUEUE_ITEMS - 1);
}

#[test]
fn manual_enqueue_preserves_the_full_queue() {
    let mut queue = VecDeque::new();
    for n in 0..MAX_QUEUE_ITEMS {
        assert!(enqueue(&mut queue, &n.to_string()));
    }
    assert!(!enqueue(&mut queue, "overflow"));
    assert_eq!(queue.len(), MAX_QUEUE_ITEMS);
    assert_eq!(queue[0], "0");
}
