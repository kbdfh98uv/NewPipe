use super::App;
use eframe::egui::*;
const BG: Color32 = Color32::from_gray(15);
const MUTED: Color32 = Color32::from_rgb(165, 165, 174);
const ACCENT: Color32 = Color32::from_rgb(255, 0, 51);
const TILE: Color32 = Color32::from_gray(39);
const TOPICS: [&str; 9] = [
    "Música",
    "Videojuegos",
    "Viajes",
    "Tecnología",
    "Ciencia",
    "Cine",
    "Deportes",
    "Cocina",
    "Arte",
];
const NAV: [&str; 4] = ["Inicio", "Suscripciones", "Biblioteca", "Reproductor"];
pub(super) fn bold(size: f32) -> FontId {
    static FAMILY: std::sync::LazyLock<FontFamily> =
        std::sync::LazyLock::new(|| FontFamily::Name("bold".into()));
    FontId::new(size, FontFamily::clone(&FAMILY))
}
pub fn app_icon() -> IconData {
    let mut rgba = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64i32 {
        for x in 0..64i32 {
            let dx = ((x - 32).abs() - 19).max(0);
            let dy = ((y - 32).abs() - 19).max(0);
            let bolt = if y <= 34 {
                (7..=34).contains(&y) && x >= 39 - (y - 7) * 22 / 27 && x <= 40 - (y - 7) * 9 / 27
            } else {
                y <= 57 && x >= 30 - (y - 34) * 6 / 23 && x <= 47 - (y - 34) * 23 / 23
            };
            rgba.extend_from_slice(
                if bolt || (29..=34).contains(&y) && (21..=47).contains(&x) {
                    &[255, 255, 255, 255]
                } else if dx * dx + dy * dy <= 169 {
                    &[255, 0, 51, 255]
                } else {
                    &[0; 4]
                },
            );
        }
    }
    IconData {
        width: 64,
        height: 64,
        rgba,
    }
}
pub fn theme(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "bold".into(),
        FontData::from_static(include_bytes!("../assets/OpenSans-Bold.ttf")).into(),
    );
    fonts.font_data.insert(
        "emoji".into(),
        FontData::from_static(include_bytes!("../assets/NotoEmoji.ttf")).into(),
    );
    for family in fonts.families.values_mut() {
        family.push("emoji".into());
    }
    let mut stack = fonts.families[&FontFamily::Proportional].clone();
    stack.insert(0, "bold".into());
    fonts
        .families
        .insert(FontFamily::Name("bold".into()), stack);
    ctx.set_fonts(fonts);
    ctx.global_style_mut(|s| {
        s.visuals = Visuals::dark();
        s.visuals.panel_fill = BG;
        s.visuals.window_fill = TILE;
        s.visuals.selection.bg_fill = Color32::from_rgb(106, 37, 49);
        s.visuals.widgets.inactive.weak_bg_fill = TILE;
        s.visuals.widgets.inactive.fg_stroke.color = Color32::from_gray(226);
        s.visuals.widgets.noninteractive.fg_stroke.color = Color32::from_gray(209);
        s.spacing.button_padding = vec2(12., 8.);
        s.spacing.item_spacing = vec2(9., 8.);
        s.text_styles
            .insert(TextStyle::Body, FontId::proportional(15.));
        s.text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
        s.text_styles.insert(TextStyle::Heading, bold(21.));
    });
}
fn play(p: &Painter, c: Pos2, r: f32, color: Color32) {
    p.add(Shape::convex_polygon(
        vec![
            c + vec2(-r * 0.65, -r),
            c + vec2(r, 0.),
            c + vec2(-r * 0.65, r),
        ],
        color,
        Stroke::NONE,
    ));
}
pub(super) fn icon_line(p: &Painter, c: Pos2, s: Stroke, v: &[(f32, f32)]) {
    if let &[(x1, y1), (x2, y2)] = v {
        p.line_segment([c + vec2(x1, y1), c + vec2(x2, y2)], s);
    } else {
        p.add(Shape::line(
            v.iter().map(|&(x, y)| c + vec2(x, y)).collect(),
            s,
        ));
    }
}
fn icon(p: &Painter, c: Pos2, i: usize, col: Color32) {
    let s = Stroke::new(1.8, col);
    let line = |v: &[(f32, f32)]| icon_line(p, c, s, v);
    match i {
        0 => line(&[
            (-9., -1.),
            (0., -9.),
            (9., -1.),
            (9., 9.),
            (3., 9.),
            (3., 2.),
            (-3., 2.),
            (-3., 9.),
            (-9., 9.),
            (-9., -1.),
        ]),
        1 | 3 => {
            if i == 1 {
                line(&[(-6., -10.), (6., -10.)]);
            }
            let center = c + vec2(0., if i == 1 { 2. } else { 0. });
            p.rect_stroke(
                Rect::from_center_size(center, vec2(21., 15.)),
                4,
                s,
                StrokeKind::Inside,
            );
            play(p, center, 4., col);
        }
        2 => {
            for x in [-9., -4., 1.] {
                line(&[(x, -8.), (x, 9.)])
            }
            line(&[(5., -8.), (10., 9.)]);
        }
        4 => {
            for (x, y) in [(-5., -6.), (4., 0.), (-2., 6.)] {
                line(&[(-10., y), (10., y)]);
                p.circle(c + vec2(x, y), 2.4, BG, s);
            }
        }
        _ => {
            p.circle_stroke(c - vec2(2., 2.), 6.8, s);
            line(&[(3., 3.), (9., 9.)]);
        }
    }
}
pub(super) fn label(
    p: &Painter,
    r: Rect,
    t: &str,
    font: FontId,
    col: Color32,
    lines: usize,
) -> f32 {
    let mut job = text::LayoutJob::simple(t.to_owned(), font, col, r.width());
    job.wrap.max_rows = lines;
    job.wrap.overflow_character = Some('…');
    let g = p.layout_job(job);
    let h = g.size().y;
    p.galley(r.min, g, col);
    h
}
impl App {
    pub fn clear_query(&mut self) {
        self.profile = None;
        self.topic = None;
        self.q.clear();
        self.submitted = None;
        self.page = 1;
    }
    fn home(&mut self) {
        self.tab = 0;
        self.clear_query();
        self.items = Vec::new();
        self.next_result.take();
        self.related = Default::default();
        if self.s.nano() {
            self.cache.trim_to(0);
        }
        if self.pending.is_none() {
            self.failed = false;
            self.status.clear();
        }
    }
    pub fn nav(&mut self, ui: &mut Ui) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 62.), Sense::hover());
        ui.painter().line_segment(
            [r.left_top(), r.right_top()],
            Stroke::new(1., Color32::from_gray(43)),
        );
        let w = (r.width() / 4.).min(188.);
        for (i, name) in NAV.iter().enumerate() {
            let center = r.center() + vec2((i as f32 - 1.5) * w, 0.);
            let rect = Rect::from_center_size(center, vec2(w, 58.));
            let res = ui
                .interact(rect, ui.scope_id().with(("nav", i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if res.clicked() {
                if i == 0 && self.tab == 0 {
                    self.home()
                } else {
                    self.tab = i;
                }
            }
            let active = self.tab == i;
            let color = if active {
                ACCENT
            } else if res.hovered() || res.has_focus() {
                Color32::WHITE
            } else {
                MUTED
            };
            icon(ui.painter(), center - vec2(0., 10.), i, color);
            ui.painter().text(
                center + vec2(0., 13.),
                Align2::CENTER_CENTER,
                *name,
                FontId::proportional(12.),
                if active { Color32::WHITE } else { color },
            );
        }
    }
    pub fn sidebar(&mut self, ui: &mut Ui) {
        let expanded = self.expanded;
        let width = if expanded { 204. } else { 72. };
        Panel::left("desktop-nav")
            .exact_size(width)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::NONE)
            .show(ui, |ui| {
                ui.add_space(12.);
                for (i, name) in NAV.iter().chain(std::iter::once(&"Ajustes")).enumerate() {
                    let (r, hit) = ui.allocate_exact_size(
                        vec2(width - 10., if expanded { 42. } else { 68. }),
                        Sense::click(),
                    );
                    let hit = hit.on_hover_cursor(CursorIcon::PointingHand);
                    if hit.clicked() {
                        if self.tab == 0 && i == 0 {
                            self.home();
                        } else {
                            self.tab = i;
                        }
                    }
                    if self.tab == i || hit.hovered() || hit.has_focus() {
                        ui.painter().rect_filled(
                            r,
                            11,
                            if hit.hovered() {
                                Color32::from_gray(55)
                            } else {
                                TILE
                            },
                        );
                    }
                    let pos = if expanded {
                        r.left_center() + vec2(24., 0.)
                    } else {
                        r.center() - vec2(0., 10.)
                    };
                    icon(ui.painter(), pos, i, Color32::WHITE);
                    let (pos, align, size) = if expanded {
                        (pos + vec2(29., 0.), Align2::LEFT_CENTER, 14.)
                    } else {
                        (r.center() + vec2(0., 14.), Align2::CENTER_CENTER, 10.)
                    };
                    ui.painter().text(
                        pos,
                        align,
                        if !expanded && i == 1 {
                            "Canales"
                        } else {
                            *name
                        },
                        FontId::proportional(size),
                        Color32::WHITE,
                    );
                }
            });
    }

    pub fn header(&mut self, ui: &mut Ui, focus: bool) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 64.), Sense::hover());
        let desktop = ui.ctx().content_rect().width() >= 900.;
        let inset = if desktop { 55. } else { 0. };
        if desktop {
            let c = r.left_center() + vec2(22., 0.);
            let hit = ui
                .interact(
                    Rect::from_center_size(c, Vec2::splat(40.)),
                    ui.scope_id().with("menu"),
                    Sense::click(),
                )
                .on_hover_cursor(CursorIcon::PointingHand);
            if hit.clicked() {
                self.expanded = !self.expanded;
            }
            if hit.hovered() {
                ui.painter().circle_filled(c, 20., TILE);
            }
            for y in [-6., 0., 6.] {
                ui.painter().line_segment(
                    [c + vec2(-10., y), c + vec2(10., y)],
                    Stroke::new(1.7, Color32::WHITE),
                );
            }
        }
        let center = r.left_center() + vec2(18. + inset, 0.);
        let p = ui.painter().clone();
        p.rect_filled(Rect::from_center_size(center, vec2(36., 26.)), 8, ACCENT);
        let bolt = [
            (1., -11.),
            (-8., 2.),
            (-1., 2.),
            (-3., 11.),
            (8., -2.),
            (1., -2.),
        ]
        .map(|(x, y)| center + vec2(x, y));
        for tri in [[0, 1, 2], [0, 2, 5], [2, 3, 4], [2, 4, 5]] {
            p.add(Shape::convex_polygon(
                tri.map(|i| bolt[i]).to_vec(),
                Color32::WHITE,
                Stroke::NONE,
            ));
        }
        let wide = r.width() > 530.;
        if wide {
            p.text(
                center + vec2(26., -1.),
                Align2::LEFT_CENTER,
                "VoltTube",
                bold(22.),
                Color32::WHITE,
            );
        }
        let logo = Rect::from_min_size(
            r.min + vec2(inset, 0.),
            vec2(if wide { 143. } else { 40. }, 62.),
        );
        if ui
            .interact(logo, ui.scope_id().with("home"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        {
            self.home();
        }
        let c = r.right_center() - vec2(18., 0.);
        let settings = ui
            .interact(
                Rect::from_center_size(c, Vec2::splat(38.)),
                ui.scope_id().with("config"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        if settings.hovered() || settings.has_focus() || self.tab == 4 {
            p.circle_filled(c, 19., TILE);
        }
        icon(
            &p,
            c,
            4,
            if self.tab == 4 {
                ACCENT
            } else {
                Color32::WHITE
            },
        );
        if settings.clicked() {
            self.tab = 4;
        }
        settings.on_hover_text("Ajustes");
        let width = if wide {
            (r.width() - 316. - 2. * inset).min(640.)
        } else {
            r.width() - 108.
        };
        let bar = Rect::from_center_size(r.center(), vec2(width.max(100.), 38.));
        let id = ui.scope_id().with("query");
        let stroke = if ui.memory(|m| m.has_focus(id)) {
            MUTED
        } else {
            Color32::from_gray(57)
        };
        p.rect(
            bar,
            19,
            Color32::from_gray(18),
            Stroke::new(1., stroke),
            StrokeKind::Inside,
        );
        let mut lens = bar.shrink(1.);
        lens.min.x = lens.max.x - if wide { 62. } else { 42. };
        p.rect_filled(
            lens,
            CornerRadius {
                ne: 19,
                se: 19,
                ..Default::default()
            },
            Color32::from_gray(38),
        );
        let search = lens.center();
        let button = ui
            .interact(
                Rect::from_center_size(search, vec2(42., 38.)),
                id.with("go"),
                Sense::click(),
            )
            .on_hover_cursor(CursorIcon::PointingHand);
        icon(
            &p,
            search,
            5,
            if button.hovered() {
                Color32::WHITE
            } else {
                MUTED
            },
        );
        let input = ui.put(
            Rect::from_min_max(
                bar.min + vec2(16., 7.),
                bar.max - vec2(lens.width() + 6., 6.),
            ),
            TextEdit::singleline(&mut self.q)
                .id(id)
                .frame(Frame::NONE)
                .hint_text("Buscar")
                .font(FontId::proportional(16.)),
        );
        if focus {
            input.request_focus()
        }
        if (button.clicked() || input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
            && self.pending.is_none()
            && !self.q.trim().is_empty()
        {
            self.tab = 0;
            self.page = 1;
            self.topic = None;
            self.request(ui.ctx(), "search", self.q.trim().to_owned());
        }
    }
    fn topic(&mut self, ctx: &Context, n: usize) {
        if self.pending.is_some() {
            return;
        }
        self.topic = Some(n);
        self.page = 1;
        self.q = TOPICS[n].into();
        self.request(ctx, "search", self.q.clone());
    }
    pub fn browse(&mut self, ui: &mut Ui) {
        if let Some(profile) = &self.profile {
            let mut join = false;
            ui.horizontal(|ui| {
                ui.add_sized(
                    [ui.available_width() - 135., 36.],
                    Label::new(RichText::new(&profile.name).font(bold(22.))).truncate(),
                );
                let joined = self.profile_joined;
                join = ui
                    .add_enabled(
                        !joined,
                        Button::new(if joined { "Suscrito" } else { "Suscribirme" }),
                    )
                    .clicked();
            });
            if !profile.description.is_empty() {
                ui.add(Label::new(RichText::new(&profile.description).color(MUTED)).truncate());
            }
            if join {
                self.join_channel(&profile.id.clone(), &profile.name.clone());
            }
        }
        if self.profile.is_none()
            && self.items.is_empty()
            && self.submitted.is_none()
            && self.pending.is_none()
        {
            ui.add_space(2.);
            ui.heading("Explorar");
            ui.add_space(7.);
            let cols = columns(ui.available_width()).min(3);
            let w = ((ui.available_width() - 16. * (cols - 1) as f32) / cols as f32).floor();
            ScrollArea::vertical().id_salt("topics").show(ui, |ui| {
                for row in 0..TOPICS.len().div_ceil(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 16.;
                        for i in row * cols..((row + 1) * cols).min(TOPICS.len()) {
                            let (rect, res) = ui
                                .allocate_exact_size(vec2(w, (w * 0.48).min(176.)), Sense::click());
                            if ui.is_rect_visible(rect) {
                                poster(ui.painter(), rect, i, res.hovered() || res.has_focus());
                            }
                            if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                                self.topic(ui.ctx(), i)
                            }
                        }
                    });
                    ui.add_space(6.);
                }
            });
            return;
        }
        if self.profile.is_none() {
            ScrollArea::horizontal()
                .id_salt("chips")
                .scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (idx, name) in std::iter::once((None, "Todo"))
                            .chain(TOPICS.iter().enumerate().map(|(i, n)| (Some(i), *n)))
                        {
                            let on = self.topic == idx;
                            let fg = if on { BG } else { Color32::from_gray(230) };
                            let bg = if on { Color32::WHITE } else { TILE };
                            if ui
                                .add(
                                    Button::new(RichText::new(name).color(fg))
                                        .fill(bg)
                                        .corner_radius(9)
                                        .stroke(Stroke::NONE),
                                )
                                .clicked()
                            {
                                if let Some(i) = idx {
                                    self.topic(ui.ctx(), i)
                                } else {
                                    self.home();
                                }
                            }
                        }
                        if !self.s.instance.is_empty()
                            && let Some((_, query)) = self.submitted.as_deref()
                            && self.pending.is_none()
                            && ui.button("Siguiente").clicked()
                        {
                            self.page += 1;
                            self.request(ui.ctx(), &format!("search:{}", self.page), query.clone())
                        }
                    });
                });
        }
        ui.add_space(10.);
        if self.items.is_empty() && self.pending.is_none() {
            ui.label("Sin resultados. Probá otra búsqueda.");
        }
        let cols = columns(ui.available_width());
        let gap = 18.;
        let w = ((ui.available_width() - (cols - 1) as f32 * gap) / cols as f32).floor();
        let h = (w * 9. / 16.).round();
        let rows = self.items.len().div_ceil(cols);
        let mut open = None;
        let mut channel = None;
        let mut join = None;
        // Reuse one egui scroll state across searches and channels.
        let mut grid = ScrollArea::vertical().id_salt("grid");
        if std::mem::take(&mut self.reset_grid) {
            grid = grid.vertical_scroll_offset(0.);
        }
        grid.show_rows(ui, h + 94., rows, |ui, range| {
            for row in range {
                let (band, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), h + 94.), Sense::hover());
                for col in 0..cols {
                    let i = row * cols + col;
                    let Some(item) = self.items.get(i) else { break };
                    let r = Rect::from_min_size(
                        band.min + vec2(col as f32 * (w + gap), 0.),
                        vec2(w, h),
                    );
                    let card = Rect::from_min_size(r.min, vec2(w, h + 94.));
                    if !ui.is_rect_visible(card) {
                        continue;
                    }
                    let id = ui.scope_id().with(("video", i));
                    let hit = ui
                        .interact(r, id, Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    let p = ui.painter();
                    if ui.is_rect_visible(r) && !self.cache.show(ui, &item.thumbnail, r) {
                        p.rect_filled(r, 11, TILE);
                        play(p, r.center(), 13., MUTED);
                    }
                    if !item.duration.is_empty()
                        && r.bottom() >= ui.clip_rect().top()
                        && r.bottom() - 32. <= ui.clip_rect().bottom()
                    {
                        let g = p.layout_no_wrap(item.duration.clone(), bold(12.), Color32::WHITE);
                        let pos = r.max - g.size() - vec2(13., 10.);
                        p.rect_filled(
                            Rect::from_min_size(pos, g.size()).expand2(vec2(5., 2.)),
                            5,
                            Color32::from_black_alpha(210),
                        );
                        p.galley(pos, g, Color32::WHITE);
                    }
                    // A partially visible last row often shows only the image.
                    // Preserve its interactions without laying out offscreen text.
                    if r.bottom() >= ui.clip_rect().bottom() {
                        if hit.hovered() || hit.has_focus() {
                            p.rect_stroke(r, 11, Stroke::new(2., ACCENT), StrokeKind::Inside);
                        }
                        if hit.clicked() {
                            open = Some(item.id.clone());
                        }
                        continue;
                    }
                    let mut top = r.left_bottom() + vec2(0., 11.);
                    if !item.author.is_empty() {
                        let color = [0x7652af, 0x26756e, 0xa94d36, 0x3867a4, 0x955376, 0x946726]
                            [item.author.bytes().fold(0usize, |a, b| a + b as usize) % 6];
                        let c = top + vec2(16., 17.);
                        if !item.channel_id.is_empty()
                            && ui
                                .interact(
                                    Rect::from_center_size(c, Vec2::splat(34.)),
                                    id.with("avatar"),
                                    Sense::click(),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                        {
                            channel = Some(item.channel_id.clone());
                        }
                        p.circle_filled(c, 16., rgb(color));
                        p.text(
                            c,
                            Align2::CENTER_CENTER,
                            item.author.chars().take(1).collect::<String>(),
                            bold(15.),
                            Color32::WHITE,
                        );
                        top.x += 43.;
                    }
                    let title_rect =
                        Rect::from_min_size(top, vec2(w - (top.x - r.left()) - 23., 43.));
                    let title = ui
                        .interact(title_rect, id.with("title"), Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                    let hovered =
                        hit.hovered() || title.hovered() || hit.has_focus() || title.has_focus();
                    if hovered {
                        p.rect_stroke(r, 11, Stroke::new(2., ACCENT), StrokeKind::Inside);
                    }
                    if hit.clicked() || title.clicked() {
                        open = Some(item.id.clone())
                    }
                    let th = label(p, title_rect, &item.title, bold(15.), Color32::WHITE, 2);
                    let meta = title_rect.translate(vec2(0., th + 4.));
                    if !item.author.is_empty() {
                        if !item.channel_id.is_empty()
                            && ui
                                .interact(
                                    Rect::from_min_size(meta.min, vec2(meta.width(), 17.)),
                                    id.with("author"),
                                    Sense::click(),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                        {
                            channel = Some(item.channel_id.clone());
                        }
                        if meta.top() <= ui.clip_rect().bottom() {
                            label(p, meta, &item.author, FontId::proportional(13.5), MUTED, 1);
                        }
                    }
                    if !item.detail.is_empty() && meta.top() + 17. <= ui.clip_rect().bottom() {
                        label(
                            p,
                            meta.translate(vec2(0., 17.)),
                            &item.detail,
                            FontId::proportional(13.),
                            MUTED,
                            1,
                        );
                    }
                    let c = r.right_bottom() + vec2(-9., 22.);
                    let menu = ui
                        .interact(
                            Rect::from_center_size(c, vec2(23., 32.)),
                            id.with("menu"),
                            Sense::click(),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand);
                    for y in [-5., 0., 5.] {
                        p.circle_filled(
                            c + vec2(0., y),
                            1.65,
                            if menu.hovered() {
                                Color32::WHITE
                            } else {
                                MUTED
                            },
                        );
                    }
                    Popup::menu(&menu).show(|ui| {
                        if !item.channel_id.is_empty()
                            && ui.button("Suscribirme al canal").clicked()
                        {
                            join = Some((item.channel_id.clone(), item.author.clone()));
                            ui.close();
                        }
                        if ui.button("Agregar a la cola").clicked() {
                            self.status = if super::enqueue(&mut self.queue, &item.id) {
                                self.next_result.take();
                                "Añadido a la cola".into()
                            } else {
                                format!("Cola llena · máximo {} videos", super::MAX_QUEUE_ITEMS)
                            };
                            ui.close()
                        }
                        if ui.button("Guardar en Favoritos").clicked() {
                            self.status = self
                                .db
                                .record(
                                    &item.title,
                                    &format!("https://www.youtube.com/watch?v={}", item.id),
                                    Some("Favoritos"),
                                )
                                .map_or_else(|e| e.to_string(), |_| "Guardado en Favoritos".into());
                            ui.close()
                        }
                    });
                }
            }
        });
        if let Some((id, name)) = join {
            self.join_channel(&id, &name);
        }
        if let Some(id) = channel {
            self.request(ui.ctx(), "channel", id);
        } else if let Some(id) = open {
            self.request(ui.ctx(), "info", id)
        }
    }
}
fn columns(width: f32) -> usize {
    ((width + 18.) / 335.).floor().clamp(1., 5.) as usize
}
pub(super) fn rgb(c: u32) -> Color32 {
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}
fn poster(p: &Painter, r: Rect, i: usize, hover: bool) {
    let p = &p.with_clip_rect(r);
    let (bg, bright, soft) = [
        (0x481839, 0xff708d, 0xffbc9f),
        (0x282155, 0x9585ff, 0x7effed),
        (0x0a4246, 0x49cba5, 0xffda88),
        (0x112e57, 0x448ff2, 0x93eaff),
        (0x392353, 0xce88ff, 0xffc4ad),
        (0x632422, 0xfd765d, 0xffdb9a),
        (0x153b29, 0x9bdc59, 0xf9ed99),
        (0x582c13, 0xffa63a, 0xffe7bc),
        (0x253461, 0x78a3ff, 0xff9baa),
    ][i];
    let (bg, a, b) = (rgb(bg), rgb(bright), rgb(soft));
    p.rect_filled(r, 14, bg);
    let s = r.height() / 160.;
    let c = r.right_center() - vec2(82. * s, 0.);
    let pt = |x: f32, y: f32| c + vec2(x, y) * s;
    let circle = |x, y, r: f32, col| {
        p.circle_filled(pt(x, y), r * s, col);
    };
    let line = |x, y, u, v, w: f32, col| {
        p.line_segment([pt(x, y), pt(u, v)], Stroke::new(w * s, col));
    };
    let poly = |v: &[(f32, f32)], color| {
        p.add(Shape::convex_polygon(
            v.iter().map(|&(x, y)| pt(x, y)).collect(),
            color,
            Stroke::NONE,
        ));
    };
    let ring = |x, y, r: f32, w: f32, col| {
        p.circle_stroke(pt(x, y), r * s, Stroke::new(w * s, col));
    };
    let ink = rgb(0x151322);
    for n in [60., 69., 78.] {
        ring(0., 0., n, 1., a.gamma_multiply(0.18));
    }
    match i {
        0 => {
            circle(0., 0., 54., a);
            for n in [30., 35., 40., 45., 50.] {
                ring(0., 0., n, 1.3, b.gamma_multiply(0.58));
            }
            circle(0., 0., 22., ink);
            circle(0., 0., 6., b);
            line(-60., 31., -60., -19., 5., b);
            line(-60., -19., -37., -27., 6., b);
            circle(-68., 32., 10., b);
        }
        1 => {
            poly(
                &[
                    (-54., 20.),
                    (-43., -27.),
                    (-28., -35.),
                    (28., -35.),
                    (43., -27.),
                    (54., 20.),
                    (38., 31.),
                    (-38., 31.),
                ],
                a,
            );
            for x in [-39., 39.] {
                circle(x, 24., 17., a);
                circle(x * 0.72, -9., 17., ink);
            }
            line(-35., -9., -21., -9., 5., b);
            line(-28., -16., -28., -2., 5., b);
            circle(23., -5., 4., b);
            circle(33., -13., 4., b);
            circle(-9., 15., 5., ink);
            circle(9., 15., 5., ink);
        }
        2 => {
            circle(17., -17., 33., b);
            poly(&[(-76., 38.), (-29., -35.), (20., 38.)], a);
            poly(&[(-6., 38.), (29., -14.), (67., 38.)], a);
            poly(
                &[(-44., -12.), (-29., -35.), (-14., -12.), (-30., -18.)],
                Color32::WHITE,
            );
            line(-46., 48., 35., 48., 3., b);
            line(-24., 56., 18., 56., 2., a);
        }
        3 => {
            for n in -2..=2 {
                let k = n as f32 * 13.;
                line(-52., k, 52., k, 4., a);
                line(k, -52., k, 52., 4., a);
            }
            for (size, col) in [(78., b), (68., ink), (49., a)] {
                p.rect_filled(Rect::from_center_size(c, Vec2::splat(size * s)), 9, col);
            }
            circle(-14., -14., 4., b);
        }
        4 => {
            circle(0., 0., 42., a);
            circle(-11., -8., 31., b);
            circle(-20., -17., 20., a);
            line(-62., 24., 62., -24., 8., bg);
            line(-62., 27., 62., -21., 5., b);
            circle(46., 34., 7., b);
            circle(-47., -36., 4., b);
        }
        5 => {
            p.rect_filled(
                Rect::from_center_size(pt(0., 13.), vec2(98., 66.) * s),
                6,
                a,
            );
            play(p, pt(0., 16.), 17. * s, ink);
            line(-46., -29., 40., -51., 14., b);
            for n in 0..5 {
                let x = n as f32 * 18. - 40.;
                line(
                    x,
                    -36. - (x + 40.) * 0.25,
                    x + 9.,
                    -26. - (x + 40.) * 0.25,
                    6.,
                    bg,
                );
            }
        }
        6 => {
            circle(0., 0., 50., a);
            line(-50., 0., 50., 0., 3., bg);
            line(0., -50., 0., 50., 3., bg);
            for x in [-67., 67.] {
                ring(x, 0., 43., 3., bg);
            }
            line(-76., -15., -57., -15., 3., b);
            line(-82., -5., -60., -5., 3., b);
        }
        7 => {
            circle(0., 0., 49., b);
            circle(0., 0., 39., a);
            for n in 0..8 {
                let (x, y) = (n as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                line(0., 0., x * 39., y * 39., 2., b);
            }
            circle(0., 0., 6., b);
            poly(
                &[(11., -38.), (32., -59.), (58., -54.), (36., -34.)],
                rgb(0x96d483),
            );
        }
        _ => {
            circle(-21., -11., 35., a);
            poly(&[(-6., 40.), (31., -36.), (63., 40.)], b);
            p.rect_filled(
                Rect::from_center_size(pt(-24., 22.), Vec2::splat(48. * s)),
                4,
                rgb(0xffcc70),
            );
        }
    }
    let pos = r.left_center() + vec2(20., 0.);
    p.text(
        pos,
        Align2::LEFT_CENTER,
        TOPICS[i],
        bold((r.width() / 16.).clamp(16., 23.)),
        Color32::WHITE,
    );
    if hover {
        p.rect_stroke(r, 14, Stroke::new(2., b), StrokeKind::Inside);
    }
}

#[test]
fn responsive_columns() {
    for (width, count) in [(366., 1), (750., 2), (1104., 3), (1500., 4), (2100., 5)] {
        assert_eq!(columns(width), count);
    }
}
