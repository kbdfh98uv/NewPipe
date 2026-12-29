// SPDX-License-Identifier: GPL-3.0-or-later
//! Walk the changing YouTube container hierarchy without retaining every node.
//! At most one renderer is decoded at a time. The remaining input is still
//! consumed and checked for JSON syntax after the page fills up.
use super::{V, thumb, title_limit};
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
                    if let Some(row) = video(map.next_value()?) {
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

fn video(mut r: V) -> Option<StreamInfo> {
    let V::String(id) = r.get_mut("videoId")?.take() else {
        return None;
    };
    if id.len() > 128 {
        return None;
    }
    let bylines = [&r["ownerText"], &r["longBylineText"], &r["shortBylineText"]];
    let mut detail = title_limit(&r["shortViewCountText"], 96);
    let date = title_limit(&r["publishedTimeText"], 64);
    if detail.is_empty() {
        detail = date;
    } else if !date.is_empty() {
        detail.reserve(" · ".len() + date.len());
        detail.push_str(" · ");
        detail.push_str(&date);
    }
    Some(StreamInfo {
        id,
        title: title_limit(&r["title"], 300),
        thumbnail: thumb(&r),
        channel_id: bylines
            .iter()
            .find_map(|k| k["runs"][0]["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str())
            .filter(|id| id.len() <= 256)
            .unwrap_or_default()
            .into(),
        author: bylines
            .into_iter()
            .map(|value| title_limit(value, 128))
            .find(|s| !s.is_empty())
            .unwrap_or_default(),
        duration: title_limit(&r["lengthText"], 24),
        detail,
        ..Default::default()
    })
}
