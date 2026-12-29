// SPDX-License-Identifier: GPL-3.0-or-later
//! Compact Invidious lists. Avoid keeping descriptions, HTML and extra
//! thumbnails for every search result while the network response is parsed.
use super::{ApiRequest, ChannelInfo, Page, Reply, StreamInfo, V, duration, read_body};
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

struct Videos<const N: usize>(Vec<Video>);

impl<'de, const N: usize> Deserialize<'de> for Videos<N> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Rows<const LIMIT: usize>;
        impl<'de, const LIMIT: usize> Visitor<'de> for Rows<LIMIT> {
            type Value = Videos<LIMIT>;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("lista de videos")
            }
            fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<Self::Value, S::Error> {
                let mut videos = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(LIMIT));
                while videos.len() < LIMIT {
                    let Some(row) = seq.next_element::<Option<Video>>()? else {
                        return Ok(Videos(videos));
                    };
                    if let Some(video) = row
                        && video.video_id.is_string()
                    {
                        videos.push(video);
                    }
                }
                while seq.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Videos(videos))
            }
        }
        d.deserialize_seq(Rows::<N>)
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

// Published timestamps are needed only by the cross-channel feed merger.
pub(super) fn feed(req: ApiRequest) -> Reply {
    let channel: Channel<{ super::FEED_ROWS }> = read_body(req, 4 << 20)?;
    let mut items = Vec::new();
    for mut row in rows(channel.error, channel.videos)? {
        let published = row.published.take();
        let mut item = serde_json::to_value(row.into_stream()).map_err(|e| e.to_string())?;
        item["published"] = published;
        items.push(item);
    }
    Ok(V::Array(items))
}
