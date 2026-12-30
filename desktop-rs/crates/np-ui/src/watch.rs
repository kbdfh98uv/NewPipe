// SPDX-License-Identifier: GPL-3.0-or-later
use super::{
    App,
    browse::{bold, label},
};
use eframe::egui::*;
use serde_json::Value;
use std::sync::{Arc, mpsc};
const DIM: Color32 = Color32::from_gray(170);

#[derive(Default)]
pub(super) struct Related {
    generation: u64,
    current: Option<String>,
    len: usize,
    indices: Vec<usize>,
}

struct Entry {
    channel: String,
    token: Continuation,
    author: String,
    text: String,
    preview_end: Option<usize>,
    links: std::cell::OnceCell<Box<[TimeLink]>>,
    layout: Option<(f32, f32, f32)>,
    closed_height: Option<f32>,
    date: String,
    likes: u64,
    replies: u64,
    pinned: bool,
    expanded: bool,
}
impl Entry {
    fn estimate(&self, width: f32, parent: bool) -> f32 {
        let bytes = self.preview_end.unwrap_or(self.text.len());
        let columns = ((width - 42.) / 7.).max(12.) as usize;
        let lines = bytes.div_ceil(columns).clamp(1, 12);
        let mut height = 48. + 17. * lines as f32;
        if self.pinned {
            height += 18.;
        }
        if self.preview_end.is_some() {
            height += 24.;
        }
        if parent {
            height += 10.;
            if self.token.is_some() || self.replies > 0 {
                height += 24.;
            }
        }
        height
    }
}

#[derive(Default)]
pub(super) struct Discussion {
    pub open: bool,
    entries: Vec<Entry>,
    error: Option<String>,
    pending: Option<DiscussionRx>,
    base: String,
    thread: Thread,
    loaded: bool,
}
type DiscussionRx = mpsc::Receiver<Result<(Vec<Entry>, String), String>>;
type Continuation = Option<Arc<str>>;
type PageRx = mpsc::Receiver<Result<(Vec<Entry>, Continuation), String>>;
#[derive(Default)]
struct Thread {
    index: Option<usize>,
    rows: Vec<Entry>,
    pending: Option<PageRx>,
    next: Continuation,
    error: Option<String>,
    visible: bool,
}
fn token(value: Value) -> Continuation {
    match value {
        Value::String(t) if !t.is_empty() && t.len() <= 16384 => Some(t.into()),
        _ => None,
    }
}

// Keep the deserializer's allocation for short fields. Drop oversized tails
// without ever cutting UTF-8 in the middle of a character.
fn short_text(value: Value, limit: usize, fallback: &str) -> String {
    let Value::String(mut text) = value else {
        return fallback.into();
    };
    if text.len() > limit
        && let Some((end, _)) = text.char_indices().nth(limit)
    {
        text.truncate(end);
        text.shrink_to_fit();
    }
    text
}

fn parse(v: &Value) -> Result<Vec<Entry>, String> {
    let page = serde_json::from_value::<np_extractor::DiscussionPage>(v.clone())
        .map_err(|e| e.to_string())?;
    Ok(entries(page.comments))
}

fn entries(items: Vec<np_extractor::CommentFields>) -> Vec<Entry> {
    items
        .into_iter()
        .filter_map(|mut x| {
            let Value::String(mut text) = x.content else {
                return None;
            };
            let body = text.trim_start();
            let start = text.len() - body.len();
            let body = body.trim_end();
            // Stop at the visible character budget before shifting or filtering
            // the buffer. A large invisible tail never needs to be copied.
            let visible = |c| !matches!(c, '\u{fe0f}' | '\u{200d}' | '\u{fe0e}');
            let mut preview_end = None;
            let mut retained = 0;
            let mut end = 0;
            for (n, (offset, ch)) in body
                .char_indices()
                .filter(|&(_, c)| visible(c))
                .take(5000)
                .enumerate()
            {
                if n == 240 {
                    preview_end = Some(retained);
                }
                retained += ch.len_utf8();
                end = offset + ch.len_utf8();
            }
            if retained == 0 {
                return None;
            }
            text.truncate(start + end);
            if start > 0 {
                text.drain(..start);
            }
            if retained < end {
                text.retain(visible);
            }
            if text.capacity() > text.len().saturating_mul(2) {
                text.shrink_to_fit();
            }
            Some(Entry {
                channel: match x.author_id {
                    Value::String(id) if id.len() <= 256 => id,
                    _ => String::new(),
                },
                token: x
                    .replies
                    .get_mut("continuation")
                    .and_then(|v| token(v.take())),
                author: short_text(x.author, 80, "Usuario"),
                date: short_text(x.published_text, 64, ""),
                preview_end,
                links: Default::default(),
                layout: None,
                closed_height: None,
                text,
                likes: x.like_count.as_u64().unwrap_or_default(),
                replies: x.replies["replyCount"].as_u64().unwrap_or_default(),
                pinned: x.is_pinned.as_bool().unwrap_or_default(),
                expanded: false,
            })
        })
        .take(50)
        .collect()
}

impl Discussion {
    pub(super) fn from_fixture(data: &Value) -> Result<Self, String> {
        Ok(Self {
            entries: parse(data)?,
            loaded: true,
            ..Default::default()
        })
    }
}
impl App {
    pub(super) fn show_comments(&mut self, ctx: &Context) {
        let Some(id) = self.queue.get(self.cursor) else {
            return;
        };
        if self.full {
            self.full = false;
            ctx.send_viewport_cmd(ViewportCommand::Fullscreen(false));
        }
        self.comments.open = true;
        if self.comments.loaded || self.comments.pending.is_some() {
            return;
        }
        let id = id.clone();
        let base = np_extractor::route(&self.s, "comments", &self.preferred);
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        self.comments.error = None;
        match std::thread::Builder::new()
            .stack_size(1024 * 1024)
            .spawn(move || {
                let result = np_extractor::discussion(&base, &id)
                    .map(|(page, base)| (entries(page.comments), base));
                if tx.send(result).is_ok() {
                    super::notify_ready(&ctx);
                }
            }) {
            Ok(_) => self.comments.pending = Some(rx),
            Err(e) => self.comments.error = Some(e.to_string()),
        }
    }

    fn discussion(&mut self, ui: &mut Ui) {
        let mut scroll = ScrollArea::vertical().id_salt("discussion");
        if let Some(rx) = &self.comments.pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ui.label("Cargando comentarios…");
                    return;
                }
                Ok(Ok((entries, base))) => {
                    self.comments.base = base;
                    self.comments.entries = entries;
                    self.comments.loaded = true;
                    scroll = scroll.vertical_scroll_offset(0.);
                }
                Ok(Err(e)) => self.comments.error = Some(e),
                Err(_) => self.comments.error = Some("La consulta se interrumpió.".into()),
            }
            self.comments.pending = None;
        }
        if let Some(error) = &self.comments.error {
            ui.label("No se pudieron cargar los comentarios.");
            ui.small(error);
            if ui.button("Reintentar").clicked() {
                self.show_comments(ui.ctx());
            }
            return;
        }
        if self.comments.entries.is_empty() {
            ui.label("Sin comentarios disponibles.");
            return;
        }
        let mut action = None;
        let mut load = None;
        let thread = &mut self.comments.thread;
        if let Some(rx) = &thread.pending {
            match rx.try_recv() {
                Ok(Ok((rows, next))) => {
                    thread.next = if next == thread.next { None } else { next };
                    thread.rows = rows;
                    thread.pending = None;
                }
                Err(mpsc::TryRecvError::Empty) => (),
                other => {
                    thread.error = Some(match other {
                        Ok(Err(e)) => e,
                        _ => "Consulta interrumpida".into(),
                    });
                    thread.pending = None;
                }
            }
        }
        scroll.show(ui, |ui| {
            let width = ui.available_width();
            let scale = ui.pixels_per_point();
            let clip = ui.clip_rect();
            let ahead = clip.bottom() + clip.height() * 0.5;
            for (i, entry) in self.comments.entries.iter_mut().enumerate() {
                let open = thread.index == Some(i) && thread.visible;
                if !open {
                    let top = ui.next_widget_position().y;
                    if let Some(height) = entry.closed_height
                        && entry
                            .layout
                            .is_some_and(|(w, dpi, _)| w == width && dpi == scale)
                        && (top > clip.bottom() || top + height < clip.top())
                    {
                        ui.allocate_space(vec2(width, height));
                        continue;
                    }
                    // Only estimate below the viewport. Every preceding row
                    // has an exact height, even after a scrollbar jump.
                    if top > ahead {
                        ui.allocate_space(vec2(width, entry.estimate(width, true)));
                        continue;
                    }
                }
                let block = ui.push_id(i, |ui| {
                    comment(ui, entry, &mut action);
                    if entry.replies > 0 || entry.token.is_some() {
                        ui.indent("thread", |ui| {
                            if entry.token.is_none() {
                                ui.small(format!(
                                    "{} respuestas · el servidor no envió el hilo",
                                    entry.replies
                                ));
                            } else if ui
                                .add_enabled(
                                    thread.pending.is_none(),
                                    Link::new(if open {
                                        "Ocultar respuestas".to_owned()
                                    } else {
                                        format!("Ver respuestas ({})", entry.replies)
                                    }),
                                )
                                .clicked()
                            {
                                if thread.index == Some(i) {
                                    thread.visible = !thread.visible;
                                } else {
                                    *thread = Thread {
                                        index: Some(i),
                                        visible: true,
                                        next: entry.token.clone(),
                                        ..Default::default()
                                    };
                                    load = thread.next.clone();
                                }
                            }
                            if open {
                                for (n, row) in thread.rows.iter_mut().enumerate() {
                                    if row.layout.is_none() && ui.next_widget_position().y > ahead {
                                        let width = ui.available_width();
                                        ui.allocate_space(vec2(width, row.estimate(width, false)));
                                        continue;
                                    }
                                    ui.push_id(n, |ui| comment(ui, row, &mut action));
                                }
                                if thread.pending.is_some() {
                                    ui.weak("Cargando respuestas…");
                                } else if let Some(e) = &thread.error {
                                    ui.weak(e);
                                    if ui.button("Reintentar").clicked() {
                                        load = thread.next.clone();
                                    }
                                } else if thread.next.is_some() {
                                    if ui.link("Página siguiente").clicked() {
                                        load = thread.next.clone();
                                    }
                                } else if thread.rows.is_empty() {
                                    ui.weak("Sin respuestas disponibles");
                                }
                            }
                        });
                    }
                    ui.add_space(10.);
                });
                entry.closed_height =
                    (!open && entry.layout.is_some()).then_some(block.response.rect.height());
            }
        });
        if let Some(token_value) = load
            && let Some(id) = self.queue.get(self.cursor).cloned()
        {
            let base = self.comments.base.clone();
            let ctx = ui.ctx().clone();
            let (tx, rx) = mpsc::sync_channel(1);
            thread.error = None;
            match std::thread::Builder::new()
                .stack_size(1024 * 1024)
                .spawn(move || {
                    let result = np_extractor::discussion_replies(&base, &id, &token_value)
                        .map(|page| (entries(page.comments), token(page.continuation)));
                    if tx.send(result).is_ok() {
                        super::notify_ready(&ctx);
                    }
                }) {
                Ok(_) => thread.pending = Some(rx),
                Err(e) => thread.error = Some(e.to_string()),
            }
        }
        match action {
            Some(CommentAction::Seek(sec)) => {
                self.mpv(&["seek", &sec.to_string(), "absolute+exact"])
            }
            Some(CommentAction::Join(id, name)) => self.join_channel(&id, &name),
            Some(CommentAction::Channel(id)) => self.request(ui.ctx(), "channel", id),
            None => (),
        }
    }

    fn related(&mut self, ui: &mut Ui) {
        let mut open = None;
        let mut channel = None;
        let current = self.queue.get(self.cursor);
        if self.related.generation != self.generation
            || self.related.current.as_ref() != current
            || self.related.len != self.items.len()
        {
            self.related.generation = self.generation;
            self.related.current = current.cloned();
            self.related.len = self.items.len();
            self.related.indices.clear();
            self.related.indices.extend(
                self.items
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| Some(&v.id) != current)
                    .map(|(i, _)| i),
            );
        }
        let count = self.related.indices.len();
        ScrollArea::vertical()
            .id_salt("related")
            .show_rows(ui, 84., count, |ui, range| {
                for &index in &self.related.indices[range] {
                    let item = &self.items[index];
                    let w = ui.available_width();
                    let (r, hit) = ui.allocate_exact_size(vec2(w, 84.), Sense::click());
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let hit = hit.on_hover_cursor(CursorIcon::PointingHand);
                    if hit.clicked() {
                        if !item.channel_id.is_empty()
                            && hit.interact_pointer_pos().is_some_and(|point| {
                                point.x > r.left() + 154.
                                    && (42.0..60.).contains(&(point.y - r.top()))
                            })
                        {
                            channel = Some(item.channel_id.clone());
                        } else {
                            open = Some(item.id.clone());
                        }
                    }
                    let thumb = Rect::from_min_size(r.min, vec2(144., 81.));
                    let p = ui.painter();
                    if ui.is_rect_visible(thumb) && !self.cache.show(ui, &item.thumbnail, thumb) {
                        p.rect_filled(thumb, 10, Color32::from_gray(38));
                    }
                    if !item.duration.is_empty() {
                        let g = p.layout_no_wrap(item.duration.clone(), bold(11.), Color32::WHITE);
                        let pos = thumb.max - g.size() - vec2(8., 6.);
                        p.rect_filled(
                            Rect::from_min_size(pos, g.size()).expand(2.),
                            3,
                            Color32::from_black_alpha(210),
                        );
                        p.galley(pos, g, Color32::WHITE);
                    }
                    let title = Rect::from_min_max(r.min + vec2(154., 0.), r.max);
                    label(
                        p,
                        title,
                        &item.title,
                        bold(14.),
                        if hit.hovered() {
                            Color32::LIGHT_BLUE
                        } else {
                            Color32::WHITE
                        },
                        2,
                    );
                    for (y, text) in [(42., &item.author), (60., &item.detail)] {
                        if text.is_empty() {
                            continue;
                        }
                        label(
                            p,
                            title.translate(vec2(0., y)),
                            text,
                            FontId::proportional(12.),
                            DIM,
                            1,
                        );
                    }
                }
            });
        if let Some(id) = channel {
            self.request(ui.ctx(), "channel", id);
        } else if let Some(id) = open {
            self.request(ui.ctx(), "info", id);
        }
    }
    fn side(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            for (comments, name) in [(false, "Más videos"), (true, "Comentarios")] {
                let active = self.comments.open == comments;
                if ui
                    .add(
                        Button::new(RichText::new(name).color(if active {
                            Color32::BLACK
                        } else {
                            Color32::WHITE
                        }))
                        .fill(if active {
                            Color32::WHITE
                        } else {
                            Color32::from_gray(42)
                        })
                        .corner_radius(8),
                    )
                    .clicked()
                {
                    if comments {
                        self.show_comments(ui.ctx())
                    } else {
                        self.comments.open = false;
                    }
                }
            }
        });
        ui.add_space(8.);
        if self.comments.open {
            self.discussion(ui)
        } else {
            self.related(ui)
        }
    }
    pub fn watch(&mut self, ui: &mut Ui) -> Option<[i32; 4]> {
        #[cfg(feature = "mpv")]
        if self.controls.page.is_some() {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.controls.page = None;
                return self.player_view(ui);
            }
            let frame = Frame::NONE
                .fill(Color32::from_gray(31))
                .inner_margin(14)
                .corner_radius(14);
            if ui.available_width() < 720. {
                frame.show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    self.control_panel(ui)
                });
                return None;
            }
            Panel::right("player-menu")
                .exact_size(320.)
                .resizable(false)
                .show_separator_line(false)
                .frame(frame)
                .show(ui, |ui| self.control_panel(ui));
            return self.player_view(ui);
        }
        if !self.full
            && self.controls.mini.is_none()
            && !self.controls.cinema
            && (!self.queue.is_empty() || !self.items.is_empty())
        {
            if ui.available_width() >= 960. {
                let width = (ui.available_width() * 0.32).clamp(340., 420.);
                Panel::right("watch-side")
                    .exact_size(width)
                    .resizable(false)
                    .show_separator_line(false)
                    .frame(Frame::NONE.inner_margin(Margin {
                        left: 16,
                        ..Default::default()
                    }))
                    .show(ui, |ui| self.side(ui));
            } else if self.comments.open {
                Panel::bottom("discussion")
                    .exact_size((ui.available_height() * 0.38).min(320.))
                    .resizable(false)
                    .show(ui, |ui| self.side(ui));
            }
        }
        self.player_view(ui)
    }
}

#[test]
fn comments_keep_metadata_and_bound_text() {
    let v = serde_json::json!({"comments":[{"content":"  "},{"author":"@Ana","content":"á".repeat(8000),"replies":{"replyCount":4},"likeCount":8,"isPinned":true}]});
    let list = parse(&v).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].text.chars().count(), 5000);
    assert!(list[0].pinned && list[0].likes == 8 && list[0].replies == 4);
}

enum CommentAction {
    Seek(u32),
    Channel(String),
    Join(String, String),
}
fn timestamp(word: &str) -> Option<u32> {
    let mut parts = word.split(':');
    let first = parts.next()?;
    if first.is_empty() || first.len() > 4 || !first.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let mut n = first.parse::<u32>().ok()?;
    let mut count = 0;
    for part in parts {
        if count == 2 || part.len() != 2 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let v = part.parse::<u32>().ok()?;
        if v >= 60 {
            return None;
        }
        n = n * 60 + v;
        count += 1;
    }
    (count > 0).then_some(n)
}
// The 5000-character limit bounds both byte and character offsets to u16.
// egui uses character positions for hit testing, Rust slices use bytes.
struct TimeLink {
    bytes: std::ops::Range<u16>,
    chars: std::ops::Range<u16>,
    seconds: u32,
}

fn timestamps(text: &str) -> Box<[TimeLink]> {
    if !text.contains(':') {
        return Box::default();
    }
    let mut links = Vec::new();
    let mut index = 0u16;
    let mut chars = text.char_indices().peekable();
    while let Some((start, ch)) = chars.next() {
        if !ch.is_ascii_digit() && ch != ':' {
            index += 1;
            continue;
        }
        let from = index;
        index += 1;
        while chars
            .peek()
            .is_some_and(|(_, c)| c.is_ascii_digit() || *c == ':')
        {
            chars.next();
            index += 1;
        }
        let end = chars.peek().map_or(text.len(), |p| p.0);
        if let Some(seconds) = timestamp(&text[start..end]) {
            links.push(TimeLink {
                bytes: start as u16..end as u16,
                chars: from..index,
                seconds,
            });
        }
    }
    links.into_boxed_slice()
}

fn body(ui: &mut Ui, entry: &Entry, action: &mut Option<CommentAction>) {
    let end = if entry.expanded {
        entry.text.len()
    } else {
        entry.preview_end.unwrap_or(entry.text.len())
    };
    let text = &entry.text[..end];
    let clipped = end < entry.text.len();
    let all = entry.links.get_or_init(|| timestamps(&entry.text));
    let links = if clipped {
        &all[..all.partition_point(|l| usize::from(l.bytes.end) <= end)]
    } else {
        all.as_ref()
    };
    let normal = TextFormat::simple(FontId::proportional(14.), Color32::from_gray(240));
    if links.is_empty() {
        let plain = if clipped {
            RichText::new(format!("{text}…"))
        } else {
            RichText::new(text)
        };
        ui.add(
            Label::new(plain.size(14.).color(normal.color))
                .wrap()
                .selectable(true),
        );
        return;
    }
    let mut job = text::LayoutJob::default();
    job.text.reserve(text.len() + 3);
    job.sections
        .reserve(links.len() * 2 + 1 + usize::from(clipped));
    let mut offset = 0;
    for link in links {
        let start = usize::from(link.bytes.start);
        let end = usize::from(link.bytes.end);
        if start > offset {
            job.append(&text[offset..start], 0., normal.clone());
        }
        job.append(
            &text[start..end],
            0.,
            TextFormat::simple(FontId::proportional(14.), Color32::from_rgb(96, 184, 255)),
        );
        offset = end;
    }
    job.append(&text[offset..], 0., normal);
    if clipped {
        job.append(
            "…",
            0.,
            TextFormat::simple(FontId::proportional(14.), Color32::from_gray(240)),
        );
    }
    let (pos, g, hit) = Label::new(job)
        .wrap()
        .sense(Sense::click())
        .layout_in_ui(ui);
    if hit.hovered()
        && let Some(point) = ui.ctx().pointer_hover_pos()
    {
        let cursor = g.cursor_from_pos(point - pos);
        let x = g.pos_from_cursor(cursor).min.x;
        let idx = if point.x - pos.x < x {
            cursor.index.saturating_sub(1)
        } else {
            cursor.index
        };
        let index = idx.0 as u16;
        if let Some(link) = links.get(links.partition_point(|l| l.chars.end <= index))
            && link.chars.contains(&index)
        {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            if hit.clicked() {
                *action = Some(CommentAction::Seek(link.seconds));
            }
        }
    }
    ui.painter().galley(pos, g, Color32::WHITE);
}
fn comment(ui: &mut Ui, entry: &mut Entry, action: &mut Option<CommentAction>) {
    let width = ui.available_width();
    let scale = ui.ctx().pixels_per_point();
    if let Some((w, dpi, height)) = entry.layout
        && w == width
        && dpi == scale
        && !ui.is_rect_visible(Rect::from_min_size(
            ui.next_widget_position(),
            vec2(width, height),
        ))
    {
        ui.allocate_space(vec2(width, height));
        return;
    }
    let expanded = entry.expanded;
    let row = ui.horizontal_top(|ui| {
        let can_open = !entry.channel.is_empty();
        let (avatar, hit) = ui.allocate_exact_size(
            Vec2::splat(32.),
            if can_open {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let name = entry.author.trim_start_matches('@');
        let colors = [0x7854bd, 0xb44462, 0x147b75, 0x3769ab, 0x995718];
        let hash = entry.author.bytes().map(usize::from).sum::<usize>();
        ui.painter().circle_filled(
            avatar.center(),
            16.,
            super::browse::rgb(colors[hash % colors.len()]),
        );
        ui.painter().text(
            avatar.center(),
            Align2::CENTER_CENTER,
            name.chars().take(1).collect::<String>(),
            bold(14.),
            Color32::WHITE,
        );
        if can_open && hit.on_hover_cursor(CursorIcon::PointingHand).clicked() {
            *action = Some(CommentAction::Channel(entry.channel.clone()));
        }
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.;
            if entry.pinned {
                ui.small("Fijado por el canal");
            }
            ui.horizontal_wrapped(|ui| {
                let name = entry.author.trim_start_matches('@');
                let author = RichText::new(format!("@{name}"))
                    .font(bold(13.))
                    .color(Color32::WHITE);
                if can_open {
                    let link = ui.link(author);
                    link.context_menu(|ui| {
                        if ui.button("Suscribirme").clicked() {
                            *action = Some(CommentAction::Join(
                                entry.channel.clone(),
                                entry.author.clone(),
                            ));
                            ui.close();
                        }
                    });
                    if link.clicked() {
                        *action = Some(CommentAction::Channel(entry.channel.clone()));
                    }
                } else {
                    ui.label(author);
                }
                ui.label(RichText::new(&entry.date).size(12.).color(DIM));
            });
            body(ui, entry, action);
            if entry.preview_end.is_some()
                && ui
                    .small_button(if entry.expanded {
                        "Mostrar menos"
                    } else {
                        "Leer más"
                    })
                    .clicked()
            {
                entry.expanded = !entry.expanded;
            }
            ui.label(
                RichText::new(format!("{} Me gusta", entry.likes))
                    .size(12.)
                    .color(DIM),
            );
        });
    });
    entry.layout =
        (expanded == entry.expanded).then_some((width, scale, row.response.rect.height()));
}
#[test]
fn timestamps_in_comments() {
    assert_eq!(timestamp("4:11"), Some(251));
    assert_eq!(timestamp("1:04:11"), Some(3851));
    for s in ["4:60", "2:3", "0", "0:00:00:00", "1:99:01"] {
        assert_eq!(timestamp(s), None);
    }
}
