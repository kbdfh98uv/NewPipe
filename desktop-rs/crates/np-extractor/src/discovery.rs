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
        (&mut rows).deserialize(d)?;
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

impl<'de, const LIMIT: usize> DeserializeSeed<'de> for &mut Rows<LIMIT> {
    type Value = ();
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<(), D::Error> {
        if self.0.len() == LIMIT {
            IgnoredAny::deserialize(d).map(|_| ())
        } else {
            d.deserialize_any(self)
        }
    }
}

impl<'de, const LIMIT: usize> Visitor<'de> for &mut Rows<LIMIT> {
    type Value = ();
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("contenido de YouTube")
    }
    fn visit_map<M: MapAccess<'de>>(self, mut map: M) -> Result<(), M::Error> {
        while self.0.len() < LIMIT {
            match map.next_key::<Key>()? {
                Some(Key::Video) => {
                    if let Some(row) = map.next_value::<Option<Renderer>>()?.and_then(video) {
                        self.0.push(row);
                    }
                }
                Some(Key::Container) => map.next_value_seed(&mut *self)?,
                None => return Ok(()),
            }
        }
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(())
    }
    fn visit_seq<S: SeqAccess<'de>>(self, mut seq: S) -> Result<(), S::Error> {
        while seq.next_element_seed(&mut *self)?.is_some() {}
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
