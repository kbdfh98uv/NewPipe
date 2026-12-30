// SPDX-License-Identifier: GPL-3.0-or-later
//! Compact Invidious lists. Avoid keeping descriptions, HTML and extra
//! thumbnails for every search result while the network response is parsed.
use super::{
    ApiRequest, ChannelInfo, FeedRow, FeedRows, Page, StreamInfo, V, bounded_owned, duration,
    owned_string, read_body, valid_thumb_url,
};
use serde::{
    Deserialize, Deserializer,
    de::{DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor},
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

// Read only videoThumbnails[1].url. Missing or malformed optional fields
// still yield an empty URL without losing the surrounding video or page.
fn thumbnail<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    d.deserialize_any(Thumbnail::Sizes)
}

enum Thumbnail {
    Sizes,
    Entry,
    Url,
}

impl<'de> DeserializeSeed<'de> for Thumbnail {
    type Value = String;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<String, D::Error> {
        d.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Thumbnail {
    type Value = String;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("miniatura de video")
    }

    fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<String, S::Error> {
        let mut url = String::new();
        if matches!(self, Self::Sizes) {
            if seq.next_element::<IgnoredAny>()?.is_none() {
                return Ok(url);
            }
            let Some(value) = seq.next_element_seed(Self::Entry)? else {
                return Ok(url);
            };
            url = value;
        }
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(url)
    }

    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<String, M::Error> {
        #[derive(Deserialize)]
        #[serde(field_identifier)]
        enum Key {
            #[serde(rename = "url")]
            Url,
            #[serde(other)]
            Other,
        }
        let mut url = String::new();
        while let Some(key) = map.next_key::<Key>()? {
            if matches!(self, Self::Entry) && matches!(key, Key::Url) {
                url = map.next_value_seed(Self::Url)?;
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(url)
    }

    fn visit_str<E>(self, url: &str) -> Result<String, E> {
        if matches!(self, Self::Url) && valid_thumb_url(url) {
            Ok(url.to_owned())
        } else {
            Ok(String::new())
        }
    }

    fn visit_unit<E>(self) -> Result<String, E> {
        Ok(String::new())
    }
    fn visit_bool<E>(self, _: bool) -> Result<String, E> {
        Ok(String::new())
    }
    fn visit_i64<E>(self, _: i64) -> Result<String, E> {
        Ok(String::new())
    }
    fn visit_u64<E>(self, _: u64) -> Result<String, E> {
        Ok(String::new())
    }
    fn visit_f64<E>(self, _: f64) -> Result<String, E> {
        Ok(String::new())
    }
}

impl Video {
    fn into_stream(self) -> StreamInfo {
        StreamInfo {
            id: owned_string(self.video_id),
            title: bounded_owned(self.title, 300),
            author: bounded_owned(self.author, 128),
            channel_id: bounded_owned(self.author_id, 256),
            duration: duration(&self.length_seconds),
            detail: bounded_owned(self.published_text, 160),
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
        self.video_id.as_str().is_some_and(|id| id.len() <= 128)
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
        return Err(message.chars().take(256).collect());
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
                name: bounded_owned(channel.author, 128),
                description: bounded_owned(channel.description, 4096),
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
            let published = match row.published.take() {
                V::Number(n) => Some(V::Number(n)),
                V::String(s) if s.len() <= 128 => Some(V::String(s)),
                _ => Some(V::Null),
            };
            FeedRow {
                stream: row.into_stream(),
                published,
            }
        })
        .collect())
}

#[test]
fn thumbnails_skip_unused_sizes_and_tolerate_invalid_values() {
    let page = serde_json::json!([
        {"videoId":"first","videoThumbnails":[
            {"url":"https://example.org/first"},
            {"width":320,"url":"https://example.org/selected","extra":{"nested":[1,2]}},
            {"url":"https://example.org/last"}
        ]},
        {"videoId":"second","videoThumbnails":[{},{"url":"file:///not-allowed"}]},
        {"videoId":"third","videoThumbnails":[{},{"url":format!("https://example.org/{}", "x".repeat(4096))}]},
        {"videoId":"fourth","videoThumbnails":[{},{"url":["bad"]}]},
        {"videoId":"fifth","videoThumbnails":true},
        {"videoId":"sixth","videoThumbnails":[]},
        {"videoId":"seventh","videoThumbnails":[{}]},
        {"videoId":"eighth"}
    ]);
    let json = page.to_string();
    let rows: Videos<10> = serde_json::from_reader(json.as_bytes()).unwrap();
    assert_eq!(rows.0.len(), 8);
    assert_eq!(rows.0[0].video_thumbnails, "https://example.org/selected");
    assert!(
        rows.0[1..]
            .iter()
            .all(|row| row.video_thumbnails.is_empty())
    );
}
