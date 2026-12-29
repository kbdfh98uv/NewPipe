// SPDX-License-Identifier: GPL-3.0-or-later
//! Compact Invidious lists. Avoid keeping descriptions, HTML and extra
//! thumbnails for every search result while the network response is parsed.
use super::{ApiRequest, ChannelInfo, FeedItem, Page, StreamInfo, V, duration, read_body};
use serde::{
    Deserialize, Deserializer,
    de::{IgnoredAny, SeqAccess, Visitor},
};
use std::fmt;

fn text(v: V) -> String {
    match v {
        V::String(s) => s,
        _ => String::new(),
    }
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Video {
    video_id: V,
    title: V,
    author: V,
    author_id: V,
    length_seconds: V,
    published_text: V,
    published: V,
    video_thumbnails: V,
}

impl Video {
    fn into_stream(mut self) -> StreamInfo {
        let thumbnail = self
            .video_thumbnails
            .get_mut(1)
            .and_then(|thumb| thumb.get_mut("url"))
            .map(|url| text(url.take()))
            .unwrap_or_default();
        StreamInfo {
            id: text(self.video_id),
            title: text(self.title),
            author: text(self.author),
            channel_id: text(self.author_id),
            duration: duration(&self.length_seconds),
            detail: text(self.published_text),
            thumbnail,
            ..Default::default()
        }
    }
}

type Videos<const N: usize> = Limited<Video, N>;

pub(super) trait Row {
    fn visible(&self) -> bool;
}
impl Row for Video {
    fn visible(&self) -> bool {
        self.video_id.is_string()
    }
}

// Bound retained rows even for responses containing many tiny records.
// Empty rows do not consume a visible slot.
pub(super) struct Limited<T, const N: usize>(pub Vec<T>);
impl<'de, T: Deserialize<'de> + Row, const N: usize> Deserialize<'de> for Limited<T, N> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_seq(Self(Vec::new()))
    }
}
impl<'de, T: Deserialize<'de> + Row, const N: usize> Visitor<'de> for Limited<T, N> {
    type Value = Self;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("lista de resultados")
    }
    fn visit_seq<S: SeqAccess<'de>>(mut self, mut seq: S) -> Result<Self, S::Error> {
        self.0.reserve(seq.size_hint().unwrap_or(0).min(N));
        while self.0.len() < N {
            let Some(row) = seq.next_element::<Option<T>>()? else {
                return Ok(self);
            };
            if let Some(row) = row
                && row.visible()
            {
                self.0.push(row);
            }
        }
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(self)
    }
}

#[derive(Deserialize)]
struct Channel<const N: usize> {
    #[serde(default)]
    error: V,
    #[serde(default)]
    author: V,
    #[serde(default)]
    description: V,
    #[serde(rename = "latestVideos")]
    videos: Option<Videos<N>>,
}

#[derive(Deserialize)]
struct Playlist {
    #[serde(default)]
    error: V,
    videos: Option<Videos<60>>,
}

fn rows<const N: usize>(error: V, videos: Option<Videos<N>>) -> Result<Vec<Video>, String> {
    if let V::String(message) = error {
        return Err(message);
    }
    Ok(videos.ok_or("Lista ausente")?.0)
}

pub(super) fn page(req: ApiRequest, cmd: &str, arg: &str) -> Result<Page, String> {
    let streams = |rows: Vec<Video>| rows.into_iter().map(Video::into_stream).collect();
    match cmd {
        "search" => Ok(Page::Rows(streams(
            read_body::<Videos<60>>(req, 4 << 20)?.0,
        ))),
        "playlist" => {
            let list: Playlist = read_body(req, 4 << 20)?;
            Ok(Page::Rows(streams(rows(list.error, list.videos)?)))
        }
        "channel" => {
            let channel: Channel<60> = read_body(req, 4 << 20)?;
            Ok(Page::Channel(ChannelInfo {
                id: arg.into(),
                name: text(channel.author),
                description: text(channel.description),
                videos: streams(rows(channel.error, channel.videos)?),
            }))
        }
        _ => Err("Se esperaba una lista o canal".into()),
    }
}

// Published timestamps are retained only as compact sort keys.
pub(super) fn feed(req: ApiRequest) -> Result<Vec<FeedItem>, String> {
    let channel: Channel<{ super::FEED_ROWS }> = read_body(req, 4 << 20)?;
    let mut items = Vec::with_capacity(super::FEED_ROWS);
    for mut row in rows(channel.error, channel.videos)? {
        let published = match row.published.take() {
            V::Null => None,
            V::String(value) => Some(value),
            V::Number(value) => Some(
                value
                    .as_u64()
                    .map(|timestamp| format!("{timestamp:020}"))
                    .unwrap_or_default(),
            ),
            _ => Some(String::new()),
        };
        items.push(FeedItem {
            stream: row.into_stream(),
            published,
        });
    }
    Ok(items)
}
