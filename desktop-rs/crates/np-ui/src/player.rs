// SPDX-License-Identifier: GPL-3.0-or-later
//! Player screen. The video is a native child window that covers anything egui
//! draws there, so every control lives below it.
#![cfg_attr(not(feature = "mpv"), allow(dead_code))]
use super::{App, controls::Page};
use eframe::egui::*;

const ACCENT: Color32 = Color32::from_rgb(255, 45, 76);
const IDLE: Color32 = Color32::from_rgb(165, 165, 174);
const TILE: Color32 = Color32::from_rgb(37, 37, 41);

#[derive(Clone, Copy)]
enum Icon {
    Previous,
    Back,
    Play,
    Pause,
    Forward,
    Next,
    Volume,
    Muted,
    Headphones,
    Comments,
    Expand,
    Shrink,
    Gear,
    Mini,
    Cinema,
    Auto,
    More,
}

#[derive(Clone, Copy)]
enum Action {
    Previous,
    Next,
    Pause,
    Seek(f64),
    SeekTo(f64),
    Mute,
    Speed,
    Volume(f64),
    VolumeBy(i32),
    Audio,
    Comments,
    Full,
    Mini,
    Cinema,
}
const ACTION_CAPACITY: usize = 32;
fn queue_action(actions: &mut [Option<Action>; ACTION_CAPACITY], len: &mut usize, action: Action) {
    if let Some(slot) = actions.get_mut(*len) {
        *slot = Some(action);
        *len += 1;
    }
}

#[test]
fn simultaneous_inputs_stay_within_the_action_buffer() {
    let mut actions = [None; ACTION_CAPACITY];
    let mut used = 0;
    queue_action(&mut actions, &mut used, Action::Pause);
    for _ in 0..ACTION_CAPACITY {
        queue_action(&mut actions, &mut used, Action::VolumeBy(5));
    }
    assert_eq!(used, actions.len());
    assert!(matches!(actions[0], Some(Action::Pause)));
    assert!(matches!(actions[used - 1], Some(Action::VolumeBy(5))));
}

#[derive(Clone, Copy, Default)]
pub(super) struct State {
    /// `None` until mpv reports it for the current file.
    pub(super) position: Option<f64>,
    pub(super) duration: f64,
    pub(super) volume: f64,
    pub(super) paused: bool,
    pub(super) muted: bool,
}

impl State {
    #[cfg(feature = "mpv")]
    pub(super) fn read(player: &np_player::Player) -> Self {
        let mut state = Self {
            position: player.position(),
            duration: player.number(c"duration").unwrap_or_default().max(0.),
            paused: player.flag(c"pause") == Some(true),
            ..Self::default()
        };
        state.read_sound(player);
        state
    }
    #[cfg(feature = "mpv")]
    pub(super) fn read_sound(&mut self, player: &np_player::Player) {
        self.volume = player.number(c"volume").unwrap_or(100.).clamp(0., 130.);
        self.muted = player.flag(c"mute") == Some(true);
    }
}

struct Clock(f64);
impl std::fmt::Display for Clock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let n = self.0.max(0.) as u64;
        if n >= 3600 {
            write!(f, "{}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
        } else {
            write!(f, "{}:{:02}", n / 60, n % 60)
        }
    }
}
#[test]
fn clock_formats() {
    let clock = |seconds| Clock(seconds).to_string();
    assert_eq!(clock(-1.), "0:00");
    assert_eq!(clock(62.9), "1:02");
    assert_eq!(clock(3661.), "1:01:01");
}

fn triangle(p: &Painter, c: Pos2, w: f32, h: f32, color: Color32) {
    // A negative width points to the left.
    p.add(Shape::convex_polygon(
        vec![
            c + vec2(-w / 2., -h / 2.),
            c + vec2(w / 2., 0.),
            c + vec2(-w / 2., h / 2.),
        ],
        color,
        Stroke::NONE,
    ));
}

fn paint(p: &Painter, c: Pos2, icon: Icon, color: Color32) {
    let stroke = Stroke::new(1.8, color);
    let bar = |x: f32, w: f32, h: f32| {
        p.rect_filled(
            Rect::from_center_size(c + vec2(x, 0.), vec2(w, h)),
            1,
            color,
        );
    };
    let line = |points: &[(f32, f32)]| super::browse::icon_line(p, c, stroke, points);
    match icon {
        Icon::Gear => {
            const D: f32 = std::f32::consts::FRAC_1_SQRT_2;
            for (x, y) in [
                (1., 0.),
                (D, D),
                (0., 1.),
                (-D, D),
                (-1., 0.),
                (-D, -D),
                (0., -1.),
                (D, -D),
            ] {
                let v = vec2(x, y);
                p.line_segment([c + v * 6., c + v * 10.], Stroke::new(3.2, color));
            }
            p.circle_stroke(c, 6., Stroke::new(3., color));
            p.circle_filled(c, 1.8, color);
        }
        Icon::More => {
            for y in [-6., 0., 6.] {
                p.circle_filled(c + vec2(0., y), 1.8, color);
            }
        }
        Icon::Cinema | Icon::Mini => {
            p.rect_stroke(
                Rect::from_center_size(c, vec2(21., 14.)),
                2,
                stroke,
                StrokeKind::Inside,
            );
            if matches!(icon, Icon::Mini) {
                p.rect_filled(
                    Rect::from_center_size(c + vec2(3., 1.), vec2(9., 6.)),
                    1,
                    color,
                );
            }
        }
        Icon::Auto => {
            p.rect_stroke(
                Rect::from_center_size(c, vec2(26., 15.)),
                8,
                stroke,
                StrokeKind::Inside,
            );
            triangle(p, c + vec2(1., 0.), 7., 8., color);
        }
        Icon::Play => triangle(p, c + vec2(1.5, 0.), 13., 16., color),
        Icon::Pause => {
            bar(-4., 4., 15.);
            bar(4., 4., 15.);
        }
        Icon::Previous => {
            bar(-6., 3., 13.);
            triangle(p, c + vec2(2., 0.), -11., 13., color);
        }
        Icon::Next => {
            bar(6., 3., 13.);
            triangle(p, c + vec2(-2., 0.), 11., 13., color);
        }
        Icon::Back => {
            triangle(p, c + vec2(-4., 0.), -8., 12., color);
            triangle(p, c + vec2(4., 0.), -8., 12., color);
        }
        Icon::Forward => {
            triangle(p, c + vec2(-4., 0.), 8., 12., color);
            triangle(p, c + vec2(4., 0.), 8., 12., color);
        }
        Icon::Volume | Icon::Muted => {
            bar(-7., 4., 7.);
            p.add(Shape::convex_polygon(
                [(-6., -3.5), (0., -8.), (0., 8.), (-6., 3.5)]
                    .map(|(x, y)| c + vec2(x, y))
                    .to_vec(),
                color,
                Stroke::NONE,
            ));
            if matches!(icon, Icon::Muted) {
                line(&[(3., -4.), (10., 4.)]);
                line(&[(10., -4.), (3., 4.)]);
            } else {
                line(&[(3., -4.), (5., 0.), (3., 4.)]);
                line(&[(6., -7.), (10., 0.), (6., 7.)]);
            }
        }
        Icon::Headphones => {
            line(&[
                (-8., 3.),
                (-8., -2.),
                (-5., -7.),
                (0., -9.),
                (5., -7.),
                (8., -2.),
                (8., 3.),
            ]);
            for x in [-6.5, 6.5] {
                p.rect_filled(
                    Rect::from_center_size(c + vec2(x, 4.), vec2(4., 8.)),
                    2,
                    color,
                );
            }
        }
        Icon::Comments => {
            p.rect_stroke(
                Rect::from_center_size(c + vec2(0., -1.), vec2(19., 13.)),
                3,
                stroke,
                StrokeKind::Inside,
            );
            line(&[(-4., 5.), (-5., 9.), (1., 5.)]);
        }
        Icon::Expand => {
            for (x, y) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
                line(&[(x * 3., y * 8.), (x * 8., y * 8.), (x * 8., y * 3.)]);
            }
        }
        Icon::Shrink => {
            for (x, y) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
                line(&[(x * 3., y * 8.), (x * 3., y * 3.), (x * 8., y * 3.)]);
            }
        }
    }
}

fn button(
    ui: &mut Ui,
    tip: &str,
    primary: bool,
    draw: impl FnOnce(&Painter, Pos2, Color32),
) -> bool {
    let (rect, response) = ui.allocate_exact_size(vec2(36., 36.), Sense::click());
    let enabled = ui.is_enabled();
    let hot = enabled && (response.hovered() || response.has_focus());
    let painter = ui.painter();
    if primary {
        let fill = if hot { Color32::WHITE } else { ACCENT };
        painter.circle_filled(rect.center(), 18., if enabled { fill } else { TILE });
    } else if hot {
        painter.circle_filled(rect.center(), 18., TILE);
    }
    let color = match (enabled, primary, hot) {
        (false, ..) => Color32::from_gray(80),
        (true, true, true) => ACCENT,
        (true, true, false) | (true, false, true) => Color32::WHITE,
        (true, false, false) => Color32::from_gray(214),
    };
    draw(painter, rect.center(), color);
    response
        .on_hover_cursor(CursorIcon::PointingHand)
        .on_hover_text(tip)
        .clicked()
}

fn icon_button(ui: &mut Ui, icon: Icon, tip: &str) -> bool {
    button(ui, tip, false, |p, c, color| paint(p, c, icon, color))
}

/// Returns the new position when the person clicks or finishes dragging.
fn seek_bar(ui: &mut Ui, state: &State) -> Option<f64> {
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 16.), Sense::click_and_drag());
    let known = state.duration > 0.;
    let pointed = response
        .interact_pointer_pos()
        .filter(|_| known)
        .map(|p| f64::from(((p.x - rect.left()) / rect.width()).clamp(0., 1.)));
    let fraction = pointed.unwrap_or(if known {
        (state.position.unwrap_or_default() / state.duration).clamp(0., 1.)
    } else {
        0.
    });
    let hot = response.hovered() || response.dragged();
    let height = if hot { 6. } else { 4. };
    let track = Rect::from_center_size(rect.center(), vec2(rect.width(), height));
    let x = track.left() + track.width() * fraction as f32;
    let painter = ui.painter();
    painter.rect_filled(track, 3, Color32::from_gray(62));
    painter.rect_filled(
        Rect::from_min_max(track.min, pos2(x, track.bottom())),
        3,
        ACCENT,
    );
    if hot && known {
        painter.circle_filled(pos2(x, track.center().y), 7., ACCENT);
    }
    let released = response.clicked() || response.drag_stopped();
    pointed.filter(|_| released).map(|f| f * state.duration)
}

impl App {
    fn player_state(&self) -> Option<State> {
        #[cfg(feature = "mpv")]
        {
            self.player.as_ref()?;
            self.player_snapshot
        }
        #[cfg(not(feature = "mpv"))]
        None
    }

    /// Draws the screen and returns where the video window goes, in pixels.
    pub fn player_view(&mut self, ui: &mut Ui) -> Option<[i32; 4]> {
        let ctx = ui.ctx().clone();
        let state = self.player_state();
        let loaded = state.is_some();
        let state = state.unwrap_or_default();
        let area = ui.available_rect_before_wrap();
        let byline = loaded && !self.full && self.controls.mini.is_none() && area.height() > 400.;
        let video = Rect::from_min_max(
            area.min,
            pos2(
                area.right(),
                (area.bottom() - if byline { 174. } else { 108. }).max(area.top()),
            ),
        );
        let response = ui.allocate_rect(video, Sense::click());
        if loaded && response.secondary_clicked() {
            self.controls.toggle(Page::ContextMenu);
        }
        if loaded && response.double_clicked() {
            self.apply(&ctx, Action::Full);
        }
        if !loaded && response.clicked() && self.pending.is_none() {
            self.jump(&ctx, self.cursor);
        }
        // Each click toggles pause, so the second click restores playback on fullscreen.
        if loaded && response.clicked() {
            self.apply(&ctx, Action::Pause);
        }
        let video = if loaded && self.controls.ambient && !self.s.nano() && video.height() > 40. {
            let tint = self.cover_tint.unwrap_or(Color32::from_rgb(132, 103, 222));
            // Only the rim is visible around the native child window. Draw
            // each band once instead of blending ten full-size rectangles.
            let mut alpha = 0.0;
            for i in 0..10 {
                alpha += (1.0 - alpha) * 0.065;
                ui.painter().rect_stroke(
                    video.shrink(i as f32),
                    12,
                    Stroke::new(1., tint.gamma_multiply(alpha)),
                    StrokeKind::Inside,
                );
            }
            video.shrink(10.)
        } else {
            video
        };
        ui.painter().rect_filled(video, 10, Color32::BLACK);
        let shows_video = loaded && !self.s.audio_only;
        if !shows_video && video.height() > 60. {
            let color = Color32::from_gray(110);
            paint(ui.painter(), video.center(), Icon::Headphones, color);
            ui.painter().text(
                video.center() + vec2(0., 28.),
                Align2::CENTER_CENTER,
                if loaded {
                    "Solo audio"
                } else if self.queue.get(self.cursor).is_some() {
                    "Hacé clic para volver a reproducir"
                } else {
                    "Elegí un video para reproducir"
                },
                FontId::proportional(14.),
                color,
            );
        }

        let mut actions = [None; ACTION_CAPACITY];
        let mut action_count = 0;
        if let Some(position) = ui.add_enabled_ui(loaded, |ui| seek_bar(ui, &state)).inner {
            queue_action(&mut actions, &mut action_count, Action::SeekTo(position));
        }
        ui.horizontal(|ui| {
            if loaded {
                ui.label(
                    RichText::new(format!(
                        "{} / {}",
                        Clock(state.position.unwrap_or_default()),
                        Clock(state.duration)
                    ))
                    .color(IDLE),
                );
                #[cfg(feature = "mpv")]
                if ui.available_width() > 400.
                    && let Some(player) = &self.player
                {
                    ui.small(if self.buffering_since.is_some() {
                        "Cargando…"
                    } else if self.controls.manual_audio() {
                        "Audio manual"
                    } else {
                        match player.audio_role() {
                            np_core::AudioRole::Original => "Audio original",
                            np_core::AudioRole::Alternate => "Sin audio · original ambiguo",
                            np_core::AudioRole::Unknown => "Audio sin identificar",
                        }
                    });
                }
                if !byline {
                    ui.add(Label::new(RichText::new(&self.video_title).strong()).truncate());
                }
            }
        });
        let width = ui.available_width();
        let wide = width >= 430.;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            if width >= 565. {
                ui.add_enabled_ui(self.cursor > 0 && !self.queue.is_empty(), |ui| {
                    if icon_button(ui, Icon::Previous, "Anterior") {
                        queue_action(&mut actions, &mut action_count, Action::Previous);
                    }
                });
            }
            ui.add_enabled_ui(loaded, |ui| {
                if width >= 800. && icon_button(ui, Icon::Back, "Retroceder 5 s (←)") {
                    queue_action(&mut actions, &mut action_count, Action::Seek(-5.));
                }
                let (icon, tip) = if state.paused {
                    (Icon::Play, "Reproducir (espacio)")
                } else {
                    (Icon::Pause, "Pausar (espacio)")
                };
                if button(ui, tip, true, |p, c, color| paint(p, c, icon, color)) {
                    queue_action(&mut actions, &mut action_count, Action::Pause);
                }
                if width >= 800. && icon_button(ui, Icon::Forward, "Avanzar 5 s (→)") {
                    queue_action(&mut actions, &mut action_count, Action::Seek(5.));
                }
            });
            ui.add_enabled_ui(self.next_item().is_some(), |ui| {
                if icon_button(ui, Icon::Next, "Siguiente") {
                    queue_action(&mut actions, &mut action_count, Action::Next);
                }
            });
            ui.add_enabled_ui(loaded, |ui| {
                let icon = if state.muted {
                    Icon::Muted
                } else {
                    Icon::Volume
                };
                if icon_button(ui, icon, "Silencio (M) · volumen (↑ ↓)") {
                    queue_action(&mut actions, &mut action_count, Action::Mute);
                }
                if wide {
                    let mut volume = state.volume;
                    ui.spacing_mut().slider_width = if width >= 660. { 90. } else { 60. };
                    if ui
                        .add(Slider::new(&mut volume, 0.0..=130.0).show_value(false))
                        .changed()
                    {
                        queue_action(&mut actions, &mut action_count, Action::Volume(volume));
                    }
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let (icon, tip) = if self.full {
                    (Icon::Shrink, "Salir de pantalla completa (F)")
                } else {
                    (Icon::Expand, "Pantalla completa (F)")
                };
                if icon_button(ui, icon, tip) {
                    queue_action(&mut actions, &mut action_count, Action::Full);
                }
                if icon_button(ui, Icon::Mini, "Minirreproductor (I)") {
                    queue_action(&mut actions, &mut action_count, Action::Mini);
                }
                if width >= 465. && icon_button(ui, Icon::Cinema, "Modo cine (T)") {
                    queue_action(&mut actions, &mut action_count, Action::Cinema);
                }
                if loaded {
                    if icon_button(ui, Icon::Gear, "Configuración") {
                        self.controls.toggle(Page::Settings);
                    }
                    if icon_button(ui, Icon::More, "Más opciones · clic derecho") {
                        self.controls.toggle(Page::ContextMenu);
                    }
                    if button(ui, "Reproducción automática", false, |p, c, color| {
                        paint(
                            p,
                            c,
                            Icon::Auto,
                            if self.controls.autoplay {
                                ACCENT
                            } else {
                                color
                            },
                        )
                    }) {
                        self.controls.autoplay = !self.controls.autoplay;
                    }
                    if width >= 515.
                        && button(ui, "Solo audio (A)", false, |p, c, color| {
                            paint(
                                p,
                                c,
                                Icon::Headphones,
                                if self.s.audio_only { ACCENT } else { color },
                            )
                        })
                    {
                        queue_action(&mut actions, &mut action_count, Action::Audio);
                    }
                    if width >= 605. && icon_button(ui, Icon::Comments, "Comentarios") {
                        queue_action(&mut actions, &mut action_count, Action::Comments);
                    }
                }
            });
        });

        if !ctx.egui_wants_keyboard_input() {
            ui.input(|i| {
                if self.controls.mini.is_some() && i.key_pressed(Key::Escape) {
                    queue_action(&mut actions, &mut action_count, Action::Mini);
                }
                if i.key_pressed(Key::F) || self.full && i.key_pressed(Key::Escape) {
                    queue_action(&mut actions, &mut action_count, Action::Full);
                }
                if loaded {
                    for (key, action) in [
                        (Key::I, Action::Mini),
                        (Key::T, Action::Cinema),
                        (Key::Space, Action::Pause),
                        (Key::M, Action::Mute),
                        (Key::S, Action::Speed),
                        (Key::A, Action::Audio),
                        (Key::ArrowLeft, Action::Seek(-5.)),
                        (Key::ArrowRight, Action::Seek(5.)),
                        (Key::ArrowDown, Action::VolumeBy(-5)),
                        (Key::ArrowUp, Action::VolumeBy(5)),
                    ] {
                        if i.key_pressed(key) {
                            queue_action(&mut actions, &mut action_count, action);
                        }
                    }
                }
            });
        }
        if byline {
            ui.add(
                Label::new(
                    RichText::new(&self.video_title)
                        .font(super::browse::bold(18.))
                        .color(Color32::WHITE),
                )
                .truncate(),
            );
            ui.horizontal(|ui| {
                if !self.channel_name.is_empty() {
                    let can_open = !self.channel_id.is_empty();
                    let (r, avatar) = ui.allocate_exact_size(
                        Vec2::splat(30.),
                        if can_open {
                            Sense::click()
                        } else {
                            Sense::hover()
                        },
                    );
                    ui.painter()
                        .circle_filled(r.center(), 15., Color32::from_rgb(102, 76, 166));
                    ui.painter().text(
                        r.center(),
                        Align2::CENTER_CENTER,
                        self.channel_name.chars().take(1).collect::<String>(),
                        super::browse::bold(14.),
                        Color32::WHITE,
                    );
                    let width = ui.available_width();
                    let name = ui.add_sized(
                        [(width - 310.).clamp(60., 190.), 30.],
                        Label::new(RichText::new(&self.channel_name).strong())
                            .truncate()
                            .sense(if can_open {
                                Sense::click()
                            } else {
                                Sense::hover()
                            }),
                    );
                    if can_open {
                        let open = avatar.on_hover_cursor(CursorIcon::PointingHand).clicked()
                            | name.on_hover_cursor(CursorIcon::PointingHand).clicked();
                        if open {
                            self.request(&ctx, "channel", self.channel_id.clone());
                        }
                        let joined = self.player_joined;
                        if width > 310.
                            && ui
                                .add_enabled(
                                    !joined,
                                    Button::new(if joined { "Suscrito" } else { "Suscribirme" }),
                                )
                                .clicked()
                        {
                            self.join_channel(&self.channel_id.clone(), &self.channel_name.clone());
                        }
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Comentarios").clicked() {
                        queue_action(&mut actions, &mut action_count, Action::Comments);
                    }
                    if ui.available_width() > 120.
                        && ui.button("Guardar").clicked()
                        && let Some(id) = self.queue.get(self.cursor)
                    {
                        self.status = self
                            .db
                            .record(
                                &self.video_title,
                                &format!("https://www.youtube.com/watch?v={id}"),
                                Some("Favoritos"),
                            )
                            .map_or_else(|e| e.to_string(), |_| "Guardado en Favoritos".into());
                    }
                });
            });
        }
        if action_count != 0 {
            for &action in actions[..action_count].iter().flatten() {
                self.apply(&ctx, action);
            }
            ctx.request_repaint();
        }

        (shows_video && video.width() > 1. && video.height() > 1.).then(|| {
            let scale = ui.pixels_per_point();
            [video.left(), video.top(), video.width(), video.height()].map(|n| (n * scale) as i32)
        })
    }

    fn apply(&mut self, ctx: &Context, action: Action) {
        match action {
            Action::Previous => {
                if let Some(index) = self.cursor.checked_sub(1) {
                    self.jump(ctx, index);
                }
            }
            Action::Next => self.next(ctx),
            Action::Mini => self.mini(ctx),
            Action::Cinema => {
                self.controls.page = None;
                if self.controls.mini.is_some() {
                    self.mini(ctx);
                }
                self.controls.cinema = !self.controls.cinema;
            }
            Action::Comments => {
                self.controls.page = None;
                self.controls.cinema = false;
                if self.comments.open {
                    self.comments.open = false;
                } else {
                    self.show_comments(ctx);
                }
            }
            Action::Full => {
                if self.controls.mini.is_some() {
                    self.mini(ctx);
                }
                self.full = !self.full;
                ctx.send_viewport_cmd(ViewportCommand::Fullscreen(self.full));
            }
            Action::Pause => self.mpv(&["cycle", "pause"]),
            Action::Mute => self.mpv(&["cycle", "mute"]),
            Action::Speed => {
                self.controls.speed = if self.controls.speed == 1. { 1.5 } else { 1. };
                self.mpv(&["set", "speed", &self.controls.speed.to_string()]);
            }
            Action::Seek(by) => self.mpv(&["seek", &by.to_string()]),
            Action::SeekTo(to) => self.mpv(&["seek", &to.to_string(), "absolute"]),
            Action::Volume(to) => self.mpv(&["set", "volume", &to.to_string()]),
            Action::VolumeBy(by) => self.mpv(&["add", "volume", &by.to_string()]),
            Action::Audio => {
                self.s.audio_only = !self.s.audio_only;
                // The batch repaint applies the output change on the next frame.
            }
        }
    }

    pub(super) fn mpv(&mut self, args: &[&str]) {
        #[cfg(feature = "mpv")]
        {
            if let Some(p) = &self.player
                && let Err(e) = p.command(args)
            {
                self.status = e;
            }
            // Volume/mute changes have their own event. Dragging the slider
            // should not query the full playback state or reset the clock.
            if !matches!(args.get(1), Some(&"volume" | &"mute")) {
                self.player_poll_at = None;
            }
        }
        #[cfg(not(feature = "mpv"))]
        let _ = args;
    }
}
