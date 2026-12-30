// SPDX-License-Identifier: GPL-3.0-or-later
use super::V;
use np_core::{Caption, StreamInfo};

// Keep labels bounded even when a response contains a long rich-text field.
fn title(v: &V, limit: usize) -> String {
    if let Some(text) = v["simpleText"].as_str() {
        return prefix(text, limit).to_owned();
    }
    v["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["text"].as_str())
        .flat_map(str::chars)
        .take(limit)
        .collect()
}

fn prefix(text: &str, limit: usize) -> &str {
    if text.len() <= limit {
        return text;
    }
    text.char_indices().nth(limit).map_or(text, |(end, _)| &text[..end])
}

pub(super) fn read(v: &V, item: &mut StreamInfo) {
    let captions = &v["captions"];
    let list = &captions["playerCaptionsTracklistRenderer"];
    for t in list["captionTracks"]
        .as_array()
        .or_else(|| captions.as_array())
        .into_iter()
        .flatten()
        .take(128)
    {
        let Some(url) = t["baseUrl"]
            .as_str()
            .or_else(|| t["url"].as_str())
            .filter(|url| url.starts_with("https://") || url.starts_with("http://"))
        else {
            continue;
        };
        let mut label = t["label"].as_str().map_or_else(
            || title(&t["name"], 80),
            |name| prefix(name, 80).to_owned(),
        );
        if label.is_empty() {
            let code = t["languageCode"]
                .as_str()
                .or_else(|| t["language_code"].as_str())
                .unwrap_or("Subtítulos");
            label.push_str(prefix(code, 80));
        }
        item.captions.push(Caption {
            label,
            url: url.into(),
            translatable: t["isTranslatable"].as_bool() == Some(true),
        });
    }
    for t in list["translationLanguages"]
        .as_array()
        .into_iter()
        .flatten()
        .take(256)
    {
        if let Some(code) = t["languageCode"].as_str().filter(|s| {
            !s.is_empty()
                && s.len() < 24
                && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        }) {
            let label = title(&t["languageName"], 80);
            item.translations.push((
                code.into(),
                if label.is_empty() {
                    code.into()
                } else {
                    label
                },
            ));
        }
    }
    for t in v["cards"]["cardCollectionRenderer"]["cards"]
        .as_array()
        .into_iter()
        .flatten()
        .take(32)
    {
        let r = &t["cardRenderer"];
        let teaser = &r["teaser"]["simpleCardTeaserRenderer"];
        let start = &r["cueRanges"][0]["startCardActiveMs"];
        if let Some(ms) = start.as_u64().or_else(|| start.as_str()?.parse().ok())
        {
            let text = title(&teaser["message"], 140);
            if !text.trim().is_empty() {
                item.cards.push((ms, text));
            }
        }
    }
}
#[test]
fn player_metadata() {
    let mut item = StreamInfo::default();
    read(
        &serde_json::json!({"captions":{"playerCaptionsTracklistRenderer":{
            "captionTracks":[{"baseUrl":"https://example.com/a","name":{"simpleText":"Italiano"},"isTranslatable":true},{"baseUrl":"file:///bad"}],
            "translationLanguages":[{"languageCode":"es","languageName":{"runs":[{"text":"Español"}]}},{"languageCode":"&x=y"}]}},
            "cards":{"cardCollectionRenderer":{"cards":[{"cardRenderer":{"teaser":{"simpleCardTeaserRenderer":{"message":{"simpleText":"En vivo"}}},"cueRanges":[{"startCardActiveMs":"1234"}]}}]}}
        }),
        &mut item,
    );
    assert_eq!(item.captions.len(), 1);
    assert!(item.captions[0].translatable);
    assert_eq!(item.translations, [("es".into(), "Español".into())]);
    assert_eq!(item.cards, [(1234, "En vivo".into())]);
}
