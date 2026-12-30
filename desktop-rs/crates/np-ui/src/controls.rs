// SPDX-License-Identifier: GPL-3.0-or-later
//! Session preferences and per-video choices. Panels never overlap the native child.
#![cfg_attr(not(feature = "mpv"), allow(dead_code))]
use super::App;
use eframe::egui::*;
#[cfg(feature = "mpv")]
use np_core::AudioRole;
use np_core::StreamInfo;
#[cfg(feature = "mpv")]
use std::time::Duration;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(super) enum Page {
    Settings,
    ContextMenu,
    Stats,
    Help,
    Speed,
    Quality,
    Audio,
    Captions,
    Translate,
    Style,
    Timer,
}
#[cfg(feature = "mpv")]
use Page::*;

#[derive(Default)]
struct Choices {
    tracks: Vec<np_core::Track>,
    captions: Vec<np_core::Caption>,
    translations: Vec<(String, String)>,
    cards: Vec<(u64, String)>,
    heights: std::cell::OnceCell<Box<[u32]>>,
    languages: std::cell::OnceCell<Box<[usize]>>,
    height: Option<u32>,
    audio: Option<usize>,
    caption: Option<usize>,
    translation: Option<usize>,
    native_audio: Option<String>,
    native_menu: NativeMenu,
    native_sub: Option<String>,
    native_video: Option<String>,
    last_card: Option<usize>,
    card_position_ms: Option<u64>,
    loading_sub: bool,
}
pub(super) struct Controls {
    pub page: Option<Page>,
    pub autoplay: bool,
    pub cinema: bool,
    pub mini: Option<(Vec2, bool)>,
    pub ambient: bool,
    pub repeat: bool,
    pub speed: f64,
    pub sound: Option<(f64, bool)>,
    stable: bool,
    annotations: bool,
    sleep: Option<Instant>,
    font: usize,
    size: u32,
    color: usize,
    background: usize,
    choices: Choices,
    message: String,
}
impl Default for Controls {
    fn default() -> Self {
        Self {
            page: None,
            autoplay: false,
            cinema: false,
            mini: None,
            ambient: false,
            repeat: false,
            speed: 1.,
            sound: None,
            stable: false,
            annotations: true,
            sleep: None,
            font: 0,
            size: 46,
            color: 0,
            background: 0,
            choices: Choices::default(),
            message: String::new(),
        }
    }
}
const FONTS: [&str; 3] = ["sans-serif", "serif", "monospace"];
const COLORS: [(&str, &str); 4] = [
    ("Blanco", "#FFFFFFFF"),
    ("Amarillo", "#FFFFDF56"),
    ("Cian", "#FF66EEFF"),
    ("Verde", "#FFA5FF89"),
];
const BACKGROUNDS: [(&str, &str); 3] = [
    ("Sin fondo", "#00000000"),
    ("Tenue", "#80000000"),
    ("Negro", "#FF000000"),
];
const FILTER: &str = "lavfi=[dynaudnorm=f=150:g=5]";

fn subtitle_url(url: &str, lang: Option<&str>) -> String {
    let (base, q) = url.split_once('?').unwrap_or((url, ""));
    let mut result = String::with_capacity(url.len() + 8 + lang.map_or(0, |s| s.len() + 7));
    result.push_str(base);
    let mut sep = '?';
    for field in q
        .split('&')
        .filter(|s| !s.is_empty() && !s.starts_with("fmt=") && !s.starts_with("tlang="))
    {
        result.push(sep);
        result.push_str(field);
        sep = '&';
    }
    result.push(sep);
    result.push_str("fmt=vtt");
    if let Some(code) = lang {
        result.push_str("&tlang=");
        result.push_str(code);
    }
    result
}

#[cfg(feature = "mpv")]
enum TrackChange {
    Selection(Option<u32>, Option<usize>),
    Recovery { below: Option<u32> },
}
impl Controls {
    pub fn toggle(&mut self, page: Page) {
        self.page = (self.page != Some(page)).then_some(page);
        self.message.clear();
    }
    pub fn subtitle_loading(&self) -> bool {
        self.choices.loading_sub
    }
    pub fn manual_audio(&self) -> bool {
        self.choices.audio.is_some() || self.choices.native_audio.is_some()
    }
    pub fn new_item(&mut self, item: StreamInfo) {
        self.choices = Choices {
            tracks: item.tracks,
            captions: item.captions,
            translations: item.translations,
            cards: item.cards,
            ..Default::default()
        };
        self.page = None;
        self.message.clear();
    }
    #[cfg(feature = "mpv")]
    fn style(&self, p: &np_player::Player) -> Result<(), String> {
        for (key, value) in [
            ("sub-font", FONTS[self.font]),
            ("sub-font-size", &self.size.to_string()),
            ("sub-color", COLORS[self.color].1),
            ("sub-back-color", BACKGROUNDS[self.background].1),
        ] {
            p.command(&["set", key, value])
                .map_err(|e| format!("{key} · {e}"))?;
        }
        Ok(())
    }
    #[cfg(feature = "mpv")]
    fn subtitle(&mut self, p: &np_player::Player) -> Result<(), String> {
        let c = &mut self.choices;
        if let Some(track) = c.caption.and_then(|i| c.captions.get(i)) {
            let lang = c
                .translation
                .and_then(|i| c.translations.get(i))
                .map(|(code, _)| code.as_str());
            // Keep only one downloaded track in the player.
            for (id, name, _) in native_tracks(p, "sub") {
                if name == "NewPipe" {
                    p.command(&["sub-remove", &id])?;
                }
            }
            p.add_subtitle(&subtitle_url(&track.url, lang))?;
            c.loading_sub = true;
        } else {
            p.command(&["set", "sid", c.native_sub.as_deref().unwrap_or("no")])?;
        }
        Ok(())
    }
    #[cfg(feature = "mpv")]
    pub fn on_load(&mut self, p: &np_player::Player) -> Result<(), String> {
        self.choices.loading_sub = false;
        self.choices.card_position_ms = None;
        p.command(&["set", "speed", &self.speed.to_string()])?;
        p.command(&["set", "loop-file", if self.repeat { "inf" } else { "no" }])?;
        if self.stable {
            p.command(&["af", "set", FILTER])?;
        }
        for (key, id) in [
            ("aid", &self.choices.native_audio),
            ("vid", &self.choices.native_video),
        ] {
            if let Some(id) = id {
                p.command(&["set", key, id])?;
            }
        }
        self.subtitle(p)?;
        if self.choices.caption.is_some() || self.choices.native_sub.is_some() {
            self.style(p)?;
        }
        Ok(())
    }
    #[cfg(feature = "mpv")]
    pub fn tick(&mut self, p: &np_player::Player, position: f64) {
        if let Some(ok) = p.take_subtitle_result() {
            self.choices.loading_sub = false;
            if !ok {
                self.choices.caption = None;
                self.choices.translation = None;
                self.message = "No se pudieron cargar los subtítulos. Elegí otra pista.".into();
            }
        }
        if self.annotations && !self.choices.cards.is_empty() {
            let ms = (position * 1000.) as u64;
            let c = &mut self.choices;
            if c.card_position_ms.replace(ms) == Some(ms) {
                return;
            }
            let card = c
                .cards
                .iter()
                .position(|(at, _)| *at <= ms && ms - *at < 4500);
            if card != c.last_card {
                if let Some(i) = card {
                    let _ = p.command(&["show-text", &c.cards[i].1, "4000"]);
                }
                c.last_card = card;
            }
        }
    }
}
#[derive(Default)]
struct NativeMenu {
    kind: &'static str,
    rows: Vec<(String, String, bool)>,
}

#[cfg(feature = "mpv")]
impl NativeMenu {
    fn rows(&mut self, p: &np_player::Player, kind: &'static str) -> &[(String, String, bool)] {
        if p.take_tracks_changed() || self.kind != kind {
            self.kind = kind;
            self.rows = native_tracks(p, kind);
        }
        &self.rows
    }
}

#[cfg(feature = "mpv")]
fn native_tracks(p: &np_player::Player, kind: &str) -> Vec<(String, String, bool)> {
    let n = p
        .property_cstr(c"track-list/count")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0);
    use std::fmt::Write;
    let mut path = String::with_capacity(32);
    (0..n.min(128))
        .filter_map(|i| {
            path.clear();
            write!(path, "track-list/{i}/").ok()?;
            let prefix = path.len();
            let mut field = |key: &str| {
                path.truncate(prefix);
                path.push_str(key);
                p.property(&path)
            };
            if field("type")? != kind {
                return None;
            }
            let id = field("id")?;
            let name = if kind == "video" {
                field("demux-h").map(|mut h| {
                    h.push('p');
                    h
                })
            } else {
                field("title").or_else(|| field("lang"))
            }
            .unwrap_or_else(|| format!("Pista {id}"));
            Some((id, name, field("selected").as_deref() == Some("yes")))
        })
        .collect()
}

impl App {
    pub fn mini(&mut self, ctx: &Context) {
        self.controls.page = None;
        if let Some((size, maximized)) = self.controls.mini.take() {
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::Normal));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
            ctx.send_viewport_cmd(ViewportCommand::Maximized(maximized));
        } else {
            self.controls.mini = Some((
                ctx.content_rect().size(),
                ctx.input(|i| i.viewport().maximized.unwrap_or(false)),
            ));
            if self.full {
                self.full = false;
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
            }
            ctx.send_viewport_cmd(ViewportCommand::Maximized(false));
            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(WindowLevel::AlwaysOnTop));
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(vec2(480., 365.)));
        }
    }
    pub fn next_item(&self) -> Option<&str> {
        self.queue
            .get(self.cursor + 1)
            .map(String::as_str)
            .or_else(|| {
                // Recompute only when the queue, cursor or result list changes.
                let index = (*self.next_result.get_or_init(|| {
                    let current = self.queue.get(self.cursor)?;
                    let from = self.items.iter().position(|v| &v.id == current)? + 1;
                    self.items[from..]
                        .iter()
                        .position(|v| !self.queue.contains(&v.id))
                        .map(|offset| from + offset)
                }))?;
                self.items.get(index).map(|v| v.id.as_str())
            })
    }
    pub fn next(&mut self, ctx: &Context) {
        if self.cursor + 1 < self.queue.len() {
            self.jump(ctx, self.cursor + 1)
        } else if self.pending.is_none()
            && let Some(id) = self.next_item().map(str::to_owned)
        {
            self.request(ctx, "info", id)
        }
    }
    pub fn check_timer(&mut self, ctx: &Context) {
        if let Some(deadline) = self.controls.sleep {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                self.controls.sleep = None;
                self.mpv(&["set", "pause", "yes"]);
                self.status = "Pausa por temporizador".into();
            } else {
                ctx.request_repaint_after(left);
            }
        }
    }
    #[cfg(feature = "mpv")]
    pub(super) fn sync_output(&mut self, frame: &eframe::Frame) -> Result<(), String> {
        let Some(player) = self.player.as_ref() else {
            return Ok(());
        };
        let choices = &self.controls.choices;
        // A video client can disable/restore vid without interrupting audio.
        // In Nano, release the GPU output and stop fetching the separate
        // video stream when a dedicated audio track is available.
        let separate_audio = self.s.nano()
            && self.s.audio_only
            && choices.tracks.iter().any(|t| t.mime.starts_with("audio/"));
        if !player.audio_output_only() && !separate_audio {
            let vid = if self.s.audio_only {
                "no"
            } else {
                choices.native_video.as_deref().unwrap_or("auto")
            };
            player.command(&["set", "vid", vid])?;
            self.opened_audio = self.s.audio_only;
            return Ok(());
        }
        let (height, audio) = (choices.height, choices.audio);
        if !self.s.audio_only && self.surface.is_none() {
            self.surface = Some(super::surface::Surface::new(frame)?);
        }
        // Keep the current media, comments, progress and queue entry. No
        // extractor request or second history entry for a mode change.
        let result = self.switch(height, audio);
        if result.is_err() && self.opened_audio {
            self.surface = None;
        }
        result
    }
    #[cfg(feature = "mpv")]
    fn switch(&mut self, height: Option<u32>, audio: Option<usize>) -> Result<(), String> {
        self.change_track(TrackChange::Selection(height, audio))
            .map(|_| ())
    }
    #[cfg(feature = "mpv")]
    pub(super) fn try_alternative(&mut self, below: Option<u32>) -> Result<bool, String> {
        self.change_track(TrackChange::Recovery { below })
    }
    #[cfg(feature = "mpv")]
    fn change_track(&mut self, change: TrackChange) -> Result<bool, String> {
        let tracks = &self.controls.choices.tracks;
        // Only manual height overrides require a private settings copy.
        let custom;
        let settings = if let TrackChange::Selection(Some(height), _) = change {
            custom = np_core::Settings {
                height,
                ..self.s.clone()
            };
            &custom
        } else {
            &self.s
        };
        let (pair, height, audio) = match change {
            TrackChange::Selection(height, audio) => {
                let pair = np_player::select_manual(tracks, settings, height, audio)
                    .map_err(|_| "Combinación no disponible. Probá con calidad automática.")?;
                (pair, height, audio)
            }
            TrackChange::Recovery { below } => {
                let Some(url) = self.fallback.as_deref() else {
                    return Ok(false);
                };
                let Some(pair) = np_player::select_alternative(tracks, settings, url, below) else {
                    return Ok(false);
                };
                (pair, None, None)
            }
        };
        let selected_height = pair.primary().height;
        let audio_only = settings.audio_only;
        let fallback = (matches!(change, TrackChange::Selection(None, None)) && !audio_only)
            .then(|| pair.primary().url.clone());
        let state = self.player_snapshot.ok_or("No hay reproducción activa")?;
        let pos = self
            .player
            .as_ref()
            .and_then(|p| p.position())
            .or(state.position)
            .unwrap_or(self.retry.position);
        let wid = self
            .surface
            .as_ref()
            .filter(|_| !settings.audio_only)
            .map(|s| s.id);
        let reused = !self.controls.subtitle_loading()
            && self.player.as_mut().is_some_and(|p| {
                p.reload_selected(settings, pair, wid, pos, state.paused)
                    .is_ok()
            });
        if !reused {
            self.player = None;
            self.player = match np_player::Player::open_selected(settings, pair, wid, pos) {
                Ok(new) => Some(new),
                Err(e) => {
                    self.failed = true;
                    self.status = format!("No se pudo abrir la pista · {e}");
                    self.checkpoint_progress();
                    self.end_session();
                    return Err(e);
                }
            };
            if state.paused {
                self.mpv(&["set", "pause", "yes"]);
            }
            self.mpv(&["set", "volume", &state.volume.to_string()]);
            if state.muted {
                self.mpv(&["set", "mute", "yes"]);
            }
        }
        self.opened_audio = audio_only;
        if audio_only {
            self.surface = None;
        }
        self.diagnostics.updated = None;
        self.controls.choices.height = height;
        self.controls.choices.audio = audio;
        self.controls.choices.native_audio = None;
        self.controls.choices.native_video = None;
        self.player_poll_at = None;
        self.player_snapshot = Some(super::player::State {
            position: Some(pos),
            ..state
        });

        self.retry = Default::default();
        self.retry.position = pos;
        self.deadline = None;
        self.buffering_since = None;
        self.selected_height = selected_height;
        self.fallback = fallback;
        self.controls.page = None;
        Ok(true)
    }
}

#[cfg(feature = "mpv")]
fn row(ui: &mut Ui, text: &str, right: &str, active: bool) -> bool {
    let (rect, hit) = ui.allocate_exact_size(vec2(ui.available_width(), 36.), Sense::click());
    if !ui.is_rect_visible(rect) {
        return hit.clicked();
    }
    let painter = ui.painter();
    if hit.hovered() || hit.has_focus() || active {
        painter.rect_filled(rect, 8, Color32::from_gray(if active { 57 } else { 46 }));
    }
    let mut clip = rect;
    clip.max.x = if right.is_empty() {
        rect.right() - 16.
    } else {
        painter
            .text(
                rect.right_center() - vec2(10., 0.),
                Align2::RIGHT_CENTER,
                right,
                FontId::proportional(13.),
                Color32::from_gray(190),
            )
            .left()
            - 6.
    };
    painter.with_clip_rect(clip.intersect(ui.clip_rect())).text(
        rect.left_center() + vec2(10., 0.),
        Align2::LEFT_CENTER,
        text,
        FontId::proportional(14.),
        Color32::WHITE,
    );
    hit.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

#[cfg(feature = "mpv")]
impl App {
    pub fn control_panel(&mut self, ui: &mut Ui) {
        let Some(page) = self.controls.page else {
            return;
        };
        let parent = match page {
            Settings | ContextMenu => None,
            Stats | Help => Some(ContextMenu),
            Style | Translate => Some(Captions),
            _ => Some(Settings),
        };
        let name = match page {
            Settings => "Configuración",
            ContextMenu => "Video",
            Stats => "Estadísticas para nerds",
            Help => "Solucionar problemas",
            Speed => "Velocidad",
            Quality => "Calidad",
            Audio => "Pista de audio",
            Captions => "Subtítulos",
            Translate => "Traducción automática",
            Style => "Apariencia",
            Timer => "Temporizador",
        };
        ui.horizontal(|ui| {
            if parent.is_some() && ui.button("‹").clicked() {
                self.controls.page = parent;
            }
            ui.label(
                RichText::new(name)
                    .font(super::browse::bold(17.))
                    .color(Color32::WHITE),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("×").clicked() {
                    self.controls.page = None;
                }
            });
        });
        ui.separator();
        if !self.controls.message.is_empty() {
            ui.label(&self.controls.message);
        }
        ScrollArea::vertical()
            .id_salt(page)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 4.;
                ui.spacing_mut().interact_size.y = 29.;
                if let Err(e) = self.options(ui, page) {
                    self.controls.message = e;
                }
            });
    }
    fn options(&mut self, ui: &mut Ui, page: Page) -> Result<(), String> {
        let Some(p) = &self.player else {
            ui.label("Sin video activo");
            return Ok(());
        };
        let c = &mut self.controls;
        let v = &mut c.choices;
        match page {
            Settings => {
                let quality = v.height.map_or_else(|| "Auto".into(), |h| format!("{h}p"));
                for (target, label, detail) in [
                    (Quality, "Calidad", quality),
                    (
                        Audio,
                        "Pista de audio",
                        if v.audio.is_some() || v.native_audio.is_some() {
                            "Manual"
                        } else {
                            "Auto"
                        }
                        .into(),
                    ),
                    (
                        Captions,
                        "Subtítulos",
                        if v.caption.is_some() || v.native_sub.is_some() {
                            "Sí"
                        } else {
                            "No"
                        }
                        .into(),
                    ),
                    (Speed, "Velocidad", format!("{}×", c.speed)),
                    (
                        Timer,
                        "Temporizador",
                        c.sleep.map_or_else(
                            || "No".into(),
                            |d| {
                                format!(
                                    "{} min",
                                    d.saturating_duration_since(Instant::now())
                                        .as_secs()
                                        .div_ceil(60)
                                )
                            },
                        ),
                    ),
                ] {
                    if row(ui, label, &format!("{detail}    ›"), false) {
                        c.page = Some(target);
                    }
                }
                ui.separator();
                ui.checkbox(&mut c.autoplay, "Reproducción automática");
                if ui.checkbox(&mut c.stable, "Volumen estable").changed() {
                    let cmd = if c.stable {
                        ["af", "set", FILTER]
                    } else {
                        ["af", "clr", ""]
                    };
                    if let Err(e) = p.command(&cmd) {
                        c.stable = !c.stable;
                        return Err(e);
                    }
                }
                ui.checkbox(&mut c.ambient, "Iluminación cinemática");
                ui.checkbox(&mut c.annotations, "Anotaciones");
                if row(ui, "Más opciones", "···", false) {
                    c.page = Some(ContextMenu);
                }
            }
            ContextMenu => {
                if ui.checkbox(&mut c.repeat, "Repetir en bucle").changed() {
                    p.command(&["set", "loop-file", if c.repeat { "inf" } else { "no" }])?;
                }
                ui.separator();
                if let Some(id) = self
                    .current
                    .strip_prefix("https://www.youtube.com/watch?v=")
                    .filter(|id| {
                        id.bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
                    })
                {
                    for (i, label) in [
                        "Copiar URL del video",
                        "Copiar URL en el segundo actual",
                        "Copiar código de inserción",
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        if row(ui, label, "", false) {
                            let value = match i {
                                1 => format!(
                                    "{}&t={}s",
                                    self.current,
                                    p.position().unwrap_or(self.retry.position) as u64
                                ),
                                2 => format!(
                                    r#"<iframe width="560" height="315" src="https://www.youtube.com/embed/{id}" title="YouTube" allowfullscreen></iframe>"#
                                ),
                                _ => self.current.clone(),
                            };
                            ui.ctx().copy_text(value);
                            c.message = "Copiado al portapapeles".into();
                        }
                    }
                }
                ui.separator();
                if row(ui, "Estadísticas para nerds", "›", false) {
                    c.page = Some(Stats);
                }
                if row(ui, "Solucionar problemas de reproducción", "›", false) {
                    c.page = Some(Help);
                }
            }
            Stats => {
                self.diagnostics.refresh(Some(p));
                for (label, value) in &self.diagnostics.video {
                    ui.weak(*label);
                    ui.label(value.as_str());
                }
                ui.weak("RAM");
                ui.label(self.diagnostics.rss.as_str());
                ui.weak("Servidor");
                ui.label(if self.active.is_empty() {
                    "YouTube"
                } else {
                    self.active.as_str()
                });
            }
            Help => {
                ui.label(if self.deadline.is_some() {
                    "Reconectando…"
                } else if self.buffering_since.is_some() {
                    "Esperando datos de red"
                } else {
                    "Reproducción sin espera de red"
                });
                ui.label("Si hay cortes, bajá la calidad o volvé a cargar las pistas desde el proveedor.");
                if row(ui, "Elegir calidad", "›", false) {
                    c.page = Some(Quality);
                }
                if row(ui, "Volver a cargar el video", "", false)
                    && let Some(id) = self.queue.get(self.cursor).cloned()
                {
                    let _ = self
                        .db
                        .progress(&self.current, Some((self.retry.position * 1000.) as i64));
                    self.request(ui.ctx(), "info", id);
                }
            }
            Timer => {
                if row(ui, "Desactivado", "", c.sleep.is_none()) {
                    c.sleep = None;
                }
                for minutes in [1, 5, 10, 15, 20, 30, 45, 60, 90] {
                    if row(ui, &format!("{minutes} min"), "", false) {
                        c.sleep = Some(Instant::now() + Duration::from_secs(60 * minutes));
                        c.page = Some(Settings);
                    }
                }
                ui.weak("Al vencer se pausa la reproducción.");
            }
            Speed => {
                let mut rate = c.speed;
                ui.spacing_mut().slider_width = 160.;
                ui.add(Slider::new(&mut rate, 0.25..=2.).step_by(0.05).suffix("×"));
                for n in 1..=8 {
                    let preset = f64::from(n) / 4.;
                    if row(
                        ui,
                        &format!("{preset}×"),
                        if n == 4 { "Normal" } else { "" },
                        (preset - c.speed).abs() < 0.001,
                    ) {
                        rate = preset;
                    }
                }
                if rate != c.speed {
                    p.command(&["set", "speed", &rate.to_string()])?;
                    c.speed = rate;
                }
            }
            Quality | Audio => {
                let video = page == Quality;
                if video && self.s.audio_only {
                    ui.label("Desactivá Solo audio para elegir calidad.");
                    return Ok(());
                }
                let mut switch = None;
                let mut count = 0;
                if video {
                    if row(
                        ui,
                        "Automática",
                        &format!("Hasta {}p", self.s.height),
                        v.height.is_none() && v.native_video.is_none(),
                    ) {
                        switch = Some((None, v.audio));
                    }
                    let heights = v.heights.get_or_init(|| {
                        let mut values: Vec<_> = v
                            .tracks
                            .iter()
                            .map(|t| t.height)
                            .filter(|h| *h > 0)
                            .collect();
                        values.sort_unstable();
                        values.dedup();
                        values.into_boxed_slice()
                    });
                    for &h in heights.iter().rev() {
                        if row(
                            ui,
                            &format!("{h}p"),
                            match h {
                                4320 => "8K",
                                2160 => "4K",
                                _ => "",
                            },
                            v.height == Some(h),
                        ) {
                            switch = Some((Some(h), v.audio));
                        }
                        count += 1;
                    }
                } else {
                    if row(
                        ui,
                        "Automática",
                        "Priorizar original",
                        v.audio.is_none() && v.native_audio.is_none(),
                    ) {
                        switch = Some((v.height, None));
                    }
                    let tracks = &v.tracks;
                    let languages = v.languages.get_or_init(|| {
                        let mut indices: Vec<_> = (0..tracks.len())
                            .filter(|&i| tracks[i].mime.starts_with("audio/"))
                            .collect();
                        indices.sort_by_key(|&i| std::cmp::Reverse(tracks[i].bitrate));
                        let mut seen = std::collections::HashSet::new();
                        indices.retain(|&i| {
                            let t = &tracks[i];
                            t.label.is_empty() || seen.insert((t.label.as_str(), t.role as u8))
                        });
                        indices.into_boxed_slice()
                    });
                    for &i in languages.iter() {
                        let t = &tracks[i];
                        let label = if t.label.is_empty() {
                            "Pista de audio"
                        } else {
                            &t.label
                        };
                        if row(
                            ui,
                            label,
                            match t.role {
                                AudioRole::Original => "Original",
                                AudioRole::Alternate => "Alternativa",
                                _ => "",
                            },
                            v.audio == Some(i),
                        ) {
                            switch = Some((v.height, Some(i)));
                        }
                        count += 1;
                    }
                }
                if count == 0 {
                    let tracks = v.native_menu.rows(p, if video { "video" } else { "audio" });
                    if tracks.len() < 2 {
                        ui.weak("El proveedor no ofrece más pistas.");
                    }
                    for (id, label, selected) in tracks {
                        if row(ui, label, "", *selected) && !*selected {
                            p.command(&["set", if video { "vid" } else { "aid" }, id])?;
                            if video {
                                v.native_video = Some(id.clone())
                            } else {
                                v.native_audio = Some(id.clone())
                            }
                        }
                    }
                }
                if let Some((height, audio)) = switch {
                    // An explicit selection is already applied. Keep automatic
                    // re-selection available after a quality downshift.
                    let same = (height, audio) == (v.height, v.audio)
                        && v.native_video.is_none()
                        && v.native_audio.is_none()
                        && if video {
                            height.is_some()
                        } else {
                            audio.is_some()
                        };
                    if !same {
                        self.switch(height, audio)?;
                    }
                }
            }
            Captions | Translate => {
                if v.loading_sub {
                    ui.label("Cargando subtítulos…");
                    return Ok(());
                }
                let mut apply = false;
                if page == Translate {
                    if row(ui, "Sin traducir", "", v.translation.is_none()) {
                        v.translation = None;
                        apply = true;
                    }
                    for (i, (_, name)) in v.translations.iter().enumerate() {
                        if row(ui, name, "", v.translation == Some(i)) {
                            v.translation = Some(i);
                            apply = true;
                        }
                    }
                } else {
                    if row(
                        ui,
                        "Desactivados",
                        "",
                        v.caption.is_none() && v.native_sub.is_none(),
                    ) {
                        v.caption = None;
                        v.translation = None;
                        v.native_sub = None;
                        apply = true;
                    }
                    if row(ui, "Apariencia", "›", false) {
                        c.page = Some(Style);
                    }
                    if v.caption.is_some_and(|i| v.captions[i].translatable)
                        && !v.translations.is_empty()
                        && row(ui, "Traducción automática", "›", false)
                    {
                        c.page = Some(Translate);
                    }
                    ui.separator();
                    let native = v.native_menu.rows(p, "sub");
                    if native.is_empty() && v.captions.is_empty() {
                        ui.weak("Este video no ofrece subtítulos.");
                    }
                    for (id, label, _) in native {
                        if label != "NewPipe"
                            && row(ui, label, "", v.native_sub.as_ref() == Some(id))
                        {
                            v.native_sub = Some(id.clone());
                            v.caption = None;
                            v.translation = None;
                            apply = true;
                        }
                    }
                    for (i, track) in v.captions.iter().enumerate() {
                        if row(ui, &track.label, "", v.caption == Some(i)) {
                            v.caption = Some(i);
                            v.translation = None;
                            v.native_sub = None;
                            apply = true;
                        }
                    }
                }
                if apply {
                    c.message.clear();
                    c.page = Some(Captions);
                    c.subtitle(p)?;
                    c.style(p)?;
                }
            }
            Style => {
                let before = (c.font, c.size, c.color, c.background);
                ui.label("Tamaño");
                ui.add(Slider::new(&mut c.size, 20..=80));
                ui.label("Fuente");
                for (i, name) in ["Sin remates", "Con remates", "Monoespaciada"]
                    .iter()
                    .enumerate()
                {
                    ui.radio_value(&mut c.font, i, *name);
                }
                ui.label("Color");
                for (i, (label, _)) in COLORS.iter().enumerate() {
                    ui.radio_value(&mut c.color, i, *label);
                }
                ui.label("Fondo");
                for (i, (label, _)) in BACKGROUNDS.iter().enumerate() {
                    ui.radio_value(&mut c.background, i, *label);
                }
                if before != (c.font, c.size, c.color, c.background) {
                    c.style(p)?;
                }
            }
        }
        Ok(())
    }
}

#[test]
fn translation_keeps_signed_fields_intact() {
    assert_eq!(
        subtitle_url("https://test/sub?x=a%2Fb&fmt=xml&tlang=en", Some("es")),
        "https://test/sub?x=a%2Fb&fmt=vtt&tlang=es"
    );
    assert_eq!(
        subtitle_url("https://test/sub", None),
        "https://test/sub?fmt=vtt"
    );
}
#[cfg(all(test, feature = "mpv"))]
#[test]
fn explicit_dub_is_local_and_manual_quality_is_exact() {
    let item:StreamInfo=serde_json::from_value(serde_json::json!({"id":"a","title":"","thumbnail":"","tracks":[
 {"url":"lo","mime":"video/mp4","height":360,"bitrate":1},{"url":"hi","mime":"video/mp4","height":720,"bitrate":1},
 {"url":"orig","mime":"audio/mp4","height":0,"role":"Original","bitrate":10},{"url":"alt","mime":"audio/mp4","height":0,"role":"Alternate","bitrate":1}
 ]})).unwrap();
    let s = np_core::Settings {
        height: 720,
        ..Default::default()
    };
    assert_eq!(
        np_player::select_manual(&item.tracks, &s, Some(360), Some(3))
            .unwrap()
            .urls(),
        ("lo", Some("alt"))
    );
    assert_eq!(
        np_player::select(&item.tracks, &s).unwrap(),
        ("hi", Some("orig"))
    );
    assert!(np_player::select_manual(&item.tracks, &s, Some(144), None).is_err());
}
