// SPDX-License-Identifier: GPL-3.0-or-later
//! Compact Invidious lists. Avoid keeping descriptions, HTML and extra
//! thumbnails for every search result while the network response is parsed.
use super::{
    ApiRequest, ChannelInfo, FeedRow, FeedRows, Page, StreamInfo, V, duration, owned_string,
    read_body,
};
use serde::{
    Deserialize, Deserializer,
    de::{IgnoredAny, SeqAccess, Visitor},
};
use std::fmt;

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
    #[serde(deserialize_with = "thumbnail")]
    video_thumbnails: String,
}

// Keep the URL in the same slot as before, but drop the other sizes before
// loading the next video instead of holding all of them for the entire page.
fn thumbnail<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let mut sizes = V::deserialize(d)?;
    Ok(sizes
        .get_mut(1)
        .and_then(|thumb| thumb.get_mut("url"))
        .map(|url| owned_string(url.take()))
        .unwrap_or_default())
}

impl Video {
    fn into_stream(self) -> StreamInfo {
        StreamInfo {
            id: owned_string(self.video_id),
            title: owned_string(self.title),
            author: owned_string(self.author),
            channel_id: owned_string(self.author_id),
            duration: duration(&self.length_seconds),
            detail: owned_string(self.published_text),
            thumbnail: self.video_thumbnails,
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
                name: owned_string(channel.author),
                description: owned_string(channel.description),
                videos: streams(rows(channel.error, channel.videos)?),
            }))
        }
        _ => Err("Se esperaba una lista o canal".into()),
    }
}

// Published timestamps are needed only by the cross-channel feed merger.
pub(super) fn feed(req: ApiRequest) -> FeedRows {
    // The feed never displays the full channel description or profile.
    #[derive(Deserialize)]
    struct Latest {
        #[serde(default)]
        error: V,
        #[serde(rename = "latestVideos")]
        videos: Option<Videos<{ super::FEED_ROWS }>>,
    }
    let channel: Latest = read_body(req, 4 << 20)?;
    Ok(rows(channel.error, channel.videos)?
        .into_iter()
        .map(|mut row| {
            let published = Some(row.published.take());
            FeedRow {
                stream: row.into_stream(),
                published,
            }
        })
        .collect())
}
