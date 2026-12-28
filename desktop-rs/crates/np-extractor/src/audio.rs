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
fn tag(input: &str, requested: &str) -> Option<String> {
    if input.len() > 4096 {
        return None;
    }
    let raw = BASE64_URL_SAFE_NO_PAD
        .decode(input.trim_end_matches('='))
        .ok()?;
    let mut bytes = raw.as_slice();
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
        if key == requested {
            return Some(value.chars().take(70).collect());
        }
    }
    None
}
pub fn label(format: &Value) -> String {
    let meta = &format["audioTrack"];
    meta["displayName"]
        .as_str()
        .or_else(|| meta["id"].as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(70).collect())
        .or_else(|| tag(format["xtags"].as_str()?, "lang"))
        .unwrap_or_default()
}
fn tags(input: &str) -> Option<AudioRole> {
    let value = tag(input, "acont")?;
    match value.as_str() {
        "original" => Some(AudioRole::Original),
        "dubbed" | "dubbed-auto" | "descriptive" | "secondary" => Some(AudioRole::Alternate),
        _ => None,
    }
}
pub fn role(format: &Value) -> AudioRole {
    if let Some(role) = format["xtags"].as_str().and_then(tags) {
        return role;
    }
    let meta = &format["audioTrack"];
    let suffix = meta["id"]
        .as_str()
        .and_then(|s| s.rsplit_once('.'))
        .map(|v| v.1);
    let name = meta["displayName"]
        .as_str()
        .unwrap_or_default()
        .to_lowercase();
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
