// SPDX-License-Identifier: GPL-3.0-or-later
use super::{
    App,
    browse::{bold, label},
};
use eframe::egui::*;
use serde_json::Value;
use std::sync::mpsc;
const DIM: Color32 = Color32::from_gray(170);

struct Entry {
    author: String,
    text: String,
    date: String,
    likes: u64,
    replies: u64,
    pinned: bool,
    expanded: bool,
}
#[derive(Default)]
pub(super) struct Discussion {
    pub open: bool,
    entries: Vec<Entry>,
    error: Option<String>,
    pending: Option<mpsc::Receiver<Result<Vec<Entry>, String>>>,
    loaded: bool,
}
fn parse(v: &Value) -> Result<Vec<Entry>, String> {
    let items = v["comments"]
        .as_array()
        .ok_or("Comentarios no disponibles")?;
    Ok(items
        .iter()
        .filter_map(|x| {
            let body = x["content"].as_str()?.trim();
            if body.is_empty() {
                return None;
            }
            Some(Entry {
                author: x["author"]
                    .as_str()
                    .unwrap_or("Usuario")
                    .chars()
                    .take(80)
                    .collect(),
                date: x["publishedText"]
                    .as_str()
                    .unwrap_or_default()
                    .chars()
                    .take(64)
                    .collect(),
                text: body.chars().take(5000).collect(),
                likes: x["likeCount"].as_u64().unwrap_or_default(),
                replies: x["replies"]["replyCount"].as_u64().unwrap_or_default(),
                pinned: x["isPinned"].as_bool().unwrap_or_default(),
                expanded: false,
            })
        })
        .take(50)
        .collect())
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
        let Some(id) = self.queue.get(self.cursor).cloned() else {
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
        let base = np_extractor::route(&self.s, "comments", &self.preferred);
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        self.comments.error = None;
        match std::thread::Builder::new()
            .stack_size(1024 * 1024)
            .spawn(move || {
                let result = np_extractor::fetch(&base, "comments", &id).and_then(|v| parse(&v));
                let _ = tx.send(result);
                ctx.request_repaint();
            }) {
            Ok(_) => self.comments.pending = Some(rx),
            Err(e) => self.comments.error = Some(e.to_string()),
        }
    }

    fn discussion(&mut self, ui: &mut Ui) {
        if let Some(rx) = &self.comments.pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ui.label("Cargando comentarios…");
                    return;
                }
                Ok(Ok(entries)) => {
                    self.comments.entries = entries;
                    self.comments.loaded = true;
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
        ScrollArea::vertical()
            .id_salt(("discussion", self.cursor))
            .show(ui, |ui| {
                for (i, entry) in self.comments.entries.iter_mut().enumerate() {
                    ui.push_id(i, |ui| {
                        ui.horizontal_top(|ui| {
                            let (avatar, _) =
                                ui.allocate_exact_size(Vec2::splat(34.), Sense::hover());
                            let colors = [0x7854bd, 0xb44462, 0x147b75, 0x3769ab, 0x995718];
                            let hash = entry.author.bytes().map(usize::from).sum::<usize>();
                            ui.painter().circle_filled(
                                avatar.center(),
                                17.,
                                super::browse::rgb(colors[hash % colors.len()]),
                            );
                            let name = entry.author.trim_start_matches('@');
                            ui.painter().text(
                                avatar.center(),
                                Align2::CENTER_CENTER,
                                name.chars().take(1).collect::<String>(),
                                bold(15.),
                                Color32::WHITE,
                            );
                            ui.vertical(|ui| {
                                ui.set_width(ui.available_width());
                                ui.spacing_mut().item_spacing.y = 4.;
                                if entry.pinned {
                                    ui.small("Fijado por el canal");
                                }
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(format!("@{name}"))
                                            .font(bold(13.))
                                            .color(Color32::WHITE),
                                    );
                                    ui.label(RichText::new(&entry.date).size(12.).color(DIM));
                                });
                                let cut = entry.text.char_indices().nth(240).map(|v| v.0);
                                let preview = match (cut, entry.expanded) {
                                    (Some(end), false) => format!("{}…", &entry.text[..end]),
                                    _ => entry.text.clone(),
                                };
                                ui.add(
                                    Label::new(
                                        RichText::new(preview)
                                            .size(14.)
                                            .color(Color32::from_gray(240)),
                                    )
                                    .wrap()
                                    .selectable(true),
                                );
                                if cut.is_some()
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
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(format!("{} Me gusta", entry.likes))
                                            .size(12.)
                                            .color(DIM),
                                    );
                                    if entry.replies > 0 {
                                        ui.small(format!("· {} respuestas", entry.replies));
                                    }
                                });
                            });
                        });
                        ui.add_space(12.);
                    });
                }
            });
    }

    fn related(&mut self, ui: &mut Ui) {
        let mut open = None;
        ScrollArea::vertical().id_salt("related").show(ui, |ui| {
            for item in self
                .items
                .iter()
                .filter(|v| Some(&v.id) != self.queue.get(self.cursor))
            {
                let w = ui.available_width();
                let (r, hit) = ui.allocate_exact_size(vec2(w, 84.), Sense::click());
                if !ui.is_rect_visible(r) {
                    continue;
                }
                let hit = hit.on_hover_cursor(CursorIcon::PointingHand);
                if hit.clicked() {
                    open = Some(item.id.clone());
                }
                let thumb = Rect::from_min_size(r.min, vec2(144., 81.));
                let p = ui.painter();
                p.rect_filled(thumb, 10, Color32::from_gray(38));
                self.cache.show(ui, &item.thumbnail, thumb);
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
        if let Some(id) = open {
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
