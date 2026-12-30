// SPDX-License-Identifier: GPL-3.0-or-later
//! Walk the changing YouTube container hierarchy without retaining every node.
//! At most one renderer is decoded at a time. The remaining input is still
//! consumed and checked for JSON syntax after the page fills up.
use super::{V, bounded_owned, extras, owned_string, thumbnail_index};
use np_core::StreamInfo;
use serde::{
    Deserialize, Deserializer,
    de::{DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor},
};
use std::fmt;

pub(super) struct Rows<const LIMIT: usize>(pub Vec<StreamInfo>);

impl<'de, const LIMIT: usize> Deserialize<'de> for Rows<LIMIT> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let mut rows = Self(Vec::new());
        Node::Container(&mut rows).deserialize(d)?;
        Ok(rows)
    }
}

#[derive(Deserialize)]
#[serde(field_identifier)]
enum Key {
    #[serde(rename = "videoRenderer", alias = "gridVideoRenderer")]
    Video,
    #[serde(other)]
    Container,
}

// A renderer must be an object. A malformed sibling (including a scalar or
// an array) should not discard all the usable videos in the same response.
enum Node<'a, const LIMIT: usize> {
    Container(&'a mut Rows<LIMIT>),
    Video(&'a mut Rows<LIMIT>),
}

impl<'de, const LIMIT: usize> DeserializeSeed<'de> for Node<'_, LIMIT> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        d.deserialize_any(self)
    }
}

impl<'de, const LIMIT: usize> Visitor<'de> for Node<'_, LIMIT> {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("contenido de YouTube")
    }
    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<(), M::Error> {
        let rows = match self {
            Self::Container(rows) => rows,
            Self::Video(rows) => {
                let renderer =
                    Renderer::deserialize(serde::de::value::MapAccessDeserializer::new(map))?;
                if let Some(row) = video(renderer) {
                    rows.0.push(row);
                }
                return Ok(());
            }
        };
        while rows.0.len() < LIMIT {
            match map.next_key::<Key>()? {
                Some(Key::Video) => map.next_value_seed(Node::Video(rows))?,
                Some(Key::Container) => map.next_value_seed(Node::Container(rows))?,
                None => return Ok(()),
            }
        }
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(())
    }
    fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<(), S::Error> {
        if let Self::Container(rows) = self {
            while rows.0.len() < LIMIT {
                if seq.next_element_seed(Node::Container(rows))?.is_none() {
                    return Ok(());
                }
            }
        }
        while seq.next_element::<IgnoredAny>()?.is_some() {}
        Ok(())
    }
    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }
    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        Ok(())
    }
    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }
    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }
    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }
}

// Let serde skip menus, overlays, tracking data and navigation actions at the
// source. The visible text fields vary between simpleText and multiple runs.
#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Renderer {
    video_id: V,
    title: V,
    thumbnail: V,
    owner_text: V,
    long_byline_text: V,
    short_byline_text: V,
    short_view_count_text: V,
    published_time_text: V,
    length_text: V,
}

fn text(mut field: V, limit: usize) -> String {
    if let Some(value) = field.get_mut("simpleText").filter(|v| v.is_string()) {
        return bounded_owned(value.take(), limit);
    }
    if let Some(runs) = field.get_mut("runs").and_then(V::as_array_mut)
        && let [run] = runs.as_mut_slice()
        && let Some(value) = run.get_mut("text")
    {
        return bounded_owned(value.take(), limit);
    }
    extras::title(&field, limit)
}

fn video(mut r: Renderer) -> Option<StreamInfo> {
    let V::String(id) = r.video_id else {
        return None;
    };
    if id.len() > 128 {
        return None;
    }
    let thumbnail = r
        .thumbnail
        .get_mut("thumbnails")
        .and_then(V::as_array_mut)
        .and_then(|images| {
            let index = thumbnail_index(images)?;
            images.get_mut(index)?.get_mut("url")
        })
        .map(|url| owned_string(url.take()))
        .unwrap_or_default();
    let bylines = [r.owner_text, r.long_byline_text, r.short_byline_text];
    let mut detail = text(r.short_view_count_text, 96);
    let date = text(r.published_time_text, 64);
    if detail.is_empty() {
        detail = date;
    } else if !date.is_empty() {
        detail.reserve(" · ".len() + date.len());
        detail.push_str(" · ");
        detail.push_str(&date);
    }
    Some(StreamInfo {
        id,
        title: text(r.title, 300),
        thumbnail,
        channel_id: bylines
            .iter()
            .find_map(|k| k["runs"][0]["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str())
            .filter(|id| id.len() <= 256)
            .unwrap_or_default()
            .into(),
        author: bylines
            .into_iter()
            .map(|field| text(field, 128))
            .find(|s| !s.is_empty())
            .unwrap_or_default(),
        duration: text(r.length_text, 24),
        detail,
        ..Default::default()
    })
}

#[test]
fn malformed_renderer_does_not_discard_surrounding_results() {
    let input = serde_json::json!([
        {"gridVideoRenderer":{"videoId":"first","title":{"simpleText":"uno"}}},
        {"videoRenderer":false},
        {"videoRenderer":["not a video"]},
        {"videoRenderer":{"videoId":"a".repeat(129)}},
        {"nested":{"videoRenderer":{
            "videoId":"second",
            "title":{"runs":[{"text":"🎵".repeat(299)},{"text":"árbol"}]},
            "thumbnail":{"thumbnails":[
                {"width":320,"url":"file:///invalid"},
                {"width":240,"url":"https://example.org/small"}
            ]}
        }}},
        {"videoRenderer":{"videoId":"past page limit"}}
    ]);
    let json = input.to_string();
    let rows: Rows<2> = serde_json::from_reader(json.as_bytes()).unwrap();
    assert_eq!(rows.0.len(), 2);
    assert_eq!(rows.0[0].id, "first");
    assert_eq!(rows.0[1].id, "second");
    assert_eq!(rows.0[1].title, format!("{}á", "🎵".repeat(299)));
    assert_eq!(rows.0[1].thumbnail, "https://example.org/small");
    assert_eq!(super::videos(&input).len(), 3);
}
