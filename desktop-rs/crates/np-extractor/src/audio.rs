// SPDX-License-Identifier: GPL-3.0-or-later
// Metadata only. Schema: TeamNewPipe/NewPipeExtractor, youtube/video/xtags.proto.
use base64::prelude::*;
use np_core::AudioRole;
use serde_json::Value;

// XTags and its key/value entries contain only length-delimited strings/messages.
fn field<'a>(bytes: &mut &'a [u8]) -> Option<(u8, &'a [u8])> {
    let (&tag, rest) = bytes.split_first()?;
    if tag & 7 != 2 {
        return None;
    }
    let mut n = 0usize;
    for (i, &b) in rest.iter().take(2).enumerate() {
        n |= usize::from(b & 127) << (7 * i);
        if b < 128 {
            let (value, tail) = rest.get(i + 1..)?.split_at_checked(n)?;
            *bytes = tail;
            return Some((tag >> 3, value));
        }
    }
    None
}
// Borrow both tags from one bounded decode. Avoid allocating a Vec per
// format, including for video-only streams with unrelated metadata.
fn tags<'a>(input: &str, raw: &'a mut [u8; 3072]) -> Option<(Option<AudioRole>, Option<&'a str>)> {
    if input.len() > 4096 {
        return None;
    }
    let n = BASE64_URL_SAFE_NO_PAD
        .decode_slice(input.trim_end_matches('='), raw)
        .ok()?;
    let mut bytes = &raw[..n];
    let mut role = None;
    let mut language = None;
    while !bytes.is_empty() {
        let (1, mut pair) = field(&mut bytes)? else {
            continue;
        };
        let (mut key, mut value) = ("", "");
        while !pair.is_empty() {
            let (tag, data) = field(&mut pair)?;
            match tag {
                1 => key = std::str::from_utf8(data).ok()?,
                2 => value = std::str::from_utf8(data).ok()?,
                _ => (),
            }
        }
        match key {
            "acont" if role.is_none() => {
                role = match value {
                    "original" => Some(AudioRole::Original),
                    "dubbed" | "dubbed-auto" | "descriptive" | "secondary" => {
                        Some(AudioRole::Alternate)
                    }
                    _ => None,
                }
            }
            "lang" if language.is_none() => language = Some(value),
            _ => (),
        }
        if role.is_some() && language.is_some() {
            break;
        }
    }
    Some((role, language))
}

pub fn metadata(format: &Value) -> (String, AudioRole) {
    let meta = &format["audioTrack"];
    let mut raw;
    let (tag_role, lang) = if let Some(input) = format["xtags"].as_str() {
        raw = [0; 3072];
        tags(input, &mut raw).unwrap_or_default()
    } else {
        (None, None)
    };
    let label = meta["displayName"]
        .as_str()
        .or_else(|| meta["id"].as_str())
        .filter(|s| !s.is_empty())
        .or(lang)
        .map(|s| s.chars().take(70).collect())
        .unwrap_or_default();
    (label, tag_role.unwrap_or_else(|| fallback_role(meta)))
}
#[cfg(test)]
fn role(format: &Value) -> AudioRole {
    metadata(format).1
}
fn fallback_role(meta: &Value) -> AudioRole {
    let suffix = meta["id"]
        .as_str()
        .and_then(|s| s.rsplit_once('.'))
        .map(|v| v.1);
    let name = meta["displayName"].as_str().unwrap_or_default();
    if name.is_empty() && suffix.is_none() {
        return AudioRole::Unknown;
    }
    let name = name.to_lowercase();
    if matches!(suffix, Some("dub" | "dub-auto" | "des" | "sec"))
        || name.contains("dubbed")
        || name.contains("doblado")
    {
        AudioRole::Alternate
    } else if suffix == Some("or")
        || name
            .split(|c: char| !c.is_alphabetic())
            .any(|s| s == "original")
    {
        AudioRole::Original
    } else {
        AudioRole::Unknown
    }
}

#[test]
fn metadata_beats_default_language() {
    use serde_json::json;
    for (text, expected) in [
        ("original", AudioRole::Original),
        ("dubbed-auto", AudioRole::Alternate),
    ] {
        let tag = format!(
            "\x0a{}\x0a\x05acont\x12{}{text}",
            (9 + text.len() as u8) as char,
            text.len() as u8 as char
        );
        assert_eq!(
            role(
                &json!({"xtags":BASE64_URL_SAFE_NO_PAD.encode(tag),"audioTrack":{"audioIsDefault":true}})
            ),
            expected
        );
    }
    assert_eq!(
        role(&json!({"xtags":"bad","audioTrack":{"id":"ja.or"}})),
        AudioRole::Original
    );
    assert_eq!(
        role(&json!({"audioTrack":{"audioIsDefault":true}})),
        AudioRole::Unknown
    );
}
