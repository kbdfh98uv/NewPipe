mod audio;
mod catalog;
mod discovery;
mod extras;
use np_core::{ChannelInfo, StreamInfo, Track};
use serde_json::{Value as V, json};
use std::{
    borrow::Borrow,
    io::{BufRead, BufReader, Read},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

fn string(v: &V) -> String {
    v.as_str().unwrap_or_default().into()
}
fn owned_string(v: V) -> String {
    match v {
        V::String(s) => s,
        _ => String::new(),
    }
}
const MAX_MEDIA_URL_BYTES: usize = 16 * 1024;
const MAX_THUMB_URL_BYTES: usize = 4 * 1024;

fn prefix(text: &str, limit: usize) -> &str {
    if text.len() <= limit {
        return text;
    }
    text.char_indices()
        .nth(limit)
        .map_or(text, |(end, _)| &text[..end])
}

fn bounded_string(v: &V, max_chars: usize) -> String {
    prefix(v.as_str().unwrap_or_default(), max_chars).to_owned()
}

fn bounded_owned(v: V, max_chars: usize) -> String {
    let text = owned_string(v);
    let short = prefix(&text, max_chars);
    if short.len() == text.len() {
        text
    } else {
        short.to_owned()
    }
}

/// Bound a retained string field in place; non-strings pass through.
fn bound_value(v: &mut V, max_chars: usize) {
    if let Some(text) = v.as_str() {
        let short = prefix(text, max_chars);
        if short.len() != text.len() {
            *v = V::String(short.to_owned());
        }
    }
}

fn valid_thumb_url(url: &str) -> bool {
    url.len() <= MAX_THUMB_URL_BYTES && (url.starts_with("https://") || url.starts_with("http://"))
}

fn thumbnail_index(images: &[V]) -> Option<usize> {
    let mut fallback = None;
    images
        .iter()
        .enumerate()
        .filter_map(|(i, image)| {
            if !valid_thumb_url(image["url"].as_str()?) {
                return None;
            }
            fallback = Some(i);
            let width = image["width"].as_u64()?;
            (width >= 320).then_some((width, i))
        })
        .min()
        .map(|(_, i)| i)
        .or(fallback)
}

fn thumb(v: &V) -> String {
    v["thumbnail"]["thumbnails"]
        .as_array()
        .and_then(|images| images.get(thumbnail_index(images)?))
        .map(|t| string(&t["url"]))
        .unwrap_or_default()
}
#[test]
fn request_only_display_size() {
    let v = json!({"thumbnail":{"thumbnails":[{"width":120,"url":"https://example.org/tiny"},{"width":320,"url":"https://example.org/card"},{"width":1080,"url":"https://example.org/large"}]}});
    assert_eq!(thumb(&v), "https://example.org/card");
}
fn duration(v: &V) -> String {
    let Some(n) = v.as_u64().filter(|n| *n > 0) else {
        return String::new();
    };
    if n >= 3600 {
        format!("{}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
    } else {
        format!("{}:{:02}", n / 60, n % 60)
    }
}
pub fn videos(v: &V) -> Vec<StreamInfo> {
    use serde::Deserialize;
    discovery::Rows::<60>::deserialize(v)
        .map(|rows| rows.0)
        .unwrap_or_default()
}
#[derive(Debug, PartialEq)]
pub enum MediaError {
    Unavailable(String),
    Unsupported,
    Missing,
}
impl std::fmt::Display for MediaError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Unavailable(s) => f.write_str(s),
            Self::Unsupported => f.write_str(
                "El proveedor no ofreció enlaces directos ni manifiestos HLS/DASH compatibles.",
            ),
            Self::Missing => {
                f.write_str("El proveedor devolvió los datos del video sin pistas de reproducción.")
            }
        }
    }
}
impl std::error::Error for MediaError {}
impl From<String> for MediaError {
    fn from(s: String) -> Self {
        Self::Unavailable(s)
    }
}
pub fn info(v: &V) -> Result<StreamInfo, MediaError> {
    media_info(v, false)
}

fn format_keys(flat: bool) -> [&'static str; 2] {
    [
        if flat { "formatStreams" } else { "formats" },
        "adaptiveFormats",
    ]
}

// The public parser and CLI metadata commands must preserve the input.
fn media_info(v: &V, flat: bool) -> Result<StreamInfo, MediaError> {
    let data = if flat { v } else { &v["streamingData"] };
    let formats =
        format_keys(flat).map(|key| data[key].as_array().map(Vec::as_slice).unwrap_or_default());
    read_media(v, flat, formats)
}

// Native playback owns the document. Drain the two lists so each row and
// its source URL are freed as soon as the corresponding Track is built.
fn consume_media(mut v: V, flat: bool) -> Result<StreamInfo, MediaError> {
    let formats = {
        let data = if flat {
            Some(&mut v)
        } else {
            v.get_mut("streamingData")
        };
        let mut object = data.and_then(V::as_object_mut);
        format_keys(flat).map(|key| match object.as_mut().and_then(|o| o.remove(key)) {
            Some(V::Array(rows)) => rows,
            _ => Vec::new(),
        })
    };
    read_media(&v, flat, formats)
}

fn read_media<T>(v: &V, flat: bool, formats: [T; 2]) -> Result<StreamInfo, MediaError>
where
    T: AsRef<[V]> + IntoIterator,
    T::Item: Borrow<V>,
{
    let status = &v["playabilityStatus"];
    if let Some(code) = status["status"].as_str()
        && code != "OK"
    {
        let reason = status["reason"]
            .as_str()
            .unwrap_or("El proveedor no permite reproducir este video");
        return Err(MediaError::Unavailable(format!("{code} · {reason}")));
    }
    let d = if flat { v } else { &v["videoDetails"] };
    let id = d["videoId"]
        .as_str()
        .filter(|id| id.len() <= 128)
        .ok_or_else(|| format!("Vídeo no disponible: {}", v["playabilityStatus"]["reason"]))?;
    let data = if flat { v } else { &v["streamingData"] };
    let count = formats
        .iter()
        .map(|rows| rows.as_ref().len())
        .sum::<usize>();
    let manifests = [
        (
            if flat { "hlsUrl" } else { "hlsManifestUrl" },
            "application/vnd.apple.mpegurl",
        ),
        (
            if flat { "dashUrl" } else { "dashManifestUrl" },
            "application/dash+xml",
        ),
    ];
    let extra = manifests
        .iter()
        .filter(|(k, _)| data[*k].is_string())
        .count();
    let mut tracks = Vec::with_capacity(count.min(128) + extra);
    for rows in formats {
        for row in rows {
            let t: &V = row.borrow();
            if let Some(url) = t["url"].as_str().filter(|s| {
                s.len() <= MAX_MEDIA_URL_BYTES
                    && (s.starts_with("https://") || s.starts_with("http://"))
            }) {
                let (label, role) = audio::metadata(t);
                tracks.push(Track {
                    url: url.into(),
                    mime: bounded_string(&t[if flat { "type" } else { "mimeType" }], 128),
                    height: t["height"]
                        .as_u64()
                        .or_else(|| {
                            if !flat {
                                return None;
                            }
                            ["resolution", "qualityLabel", "size"].iter().find_map(|k| {
                                t[*k]
                                    .as_str()?
                                    .rsplit('x')
                                    .next()?
                                    .split('p')
                                    .next()?
                                    .parse()
                                    .ok()
                            })
                        })
                        .and_then(|h| h.try_into().ok())
                        .unwrap_or_default(),
                    fps: t["fps"]
                        .as_u64()
                        .and_then(|n| n.try_into().ok())
                        .unwrap_or_default(),
                    bitrate: t["bitrate"]
                        .as_u64()
                        .or_else(|| t["bitrate"].as_str()?.parse().ok())
                        .unwrap_or_default(),
                    label,
                    role,
                })
            }
        }
    }
    for (key, mime) in manifests {
        if let Some(url) = data[key].as_str().filter(|s| {
            s.len() <= MAX_MEDIA_URL_BYTES
                && (s.starts_with("https://") || s.starts_with("http://"))
        }) {
            tracks.push(Track {
                url: url.into(),
                mime: mime.into(),
                height: 0,
                fps: 0,
                bitrate: 0,
                label: String::new(),
                role: Default::default(),
            })
        }
    }
    if tracks
        .iter()
        .any(|t| t.role == np_core::AudioRole::Alternate)
        && !tracks
            .iter()
            .any(|t| t.role == np_core::AudioRole::Original)
    {
        return Err(MediaError::Unavailable(
            "Hay pistas alternativas pero no se identificó el audio original.".into(),
        ));
    }
    if tracks.is_empty() {
        if count == 0 {
            return Err(MediaError::Missing);
        }
        return Err(MediaError::Unsupported);
    }
    let mut item = StreamInfo {
        id: id.into(),
        title: bounded_string(&d["title"], 300),
        author: bounded_string(&d["author"], 128),
        channel_id: d["channelId"]
            .as_str()
            .or_else(|| d["authorId"].as_str())
            .map(|value| value.chars().take(256).collect())
            .unwrap_or_default(),
        thumbnail: thumb(d),
        tracks,
        ..Default::default()
    };
    extras::read(v, &mut item);
    Ok(item)
}
pub fn channel(id: &str, v: &V) -> ChannelInfo {
    channel_fields(id, &v["metadata"], videos(&v["contents"]))
}
fn channel_fields(id: &str, metadata: &V, videos: Vec<StreamInfo>) -> ChannelInfo {
    ChannelInfo {
        id: id.into(),
        name: bounded_string(&metadata["channelMetadataRenderer"]["title"], 128),
        description: bounded_string(&metadata["channelMetadataRenderer"]["description"], 4096),
        videos,
    }
}
pub fn script(name: &str, path: &std::path::Path, cmd: &str, arg: &str) -> Result<V, String> {
    let data = run_script(name, path, cmd, arg)?;
    let v: V = serde_json::from_str(&data).map_err(|e| format!("JSON de script inválido: {e}"))?;
    if !v.is_object()
        || name == "payload"
            && (!v["context"].is_object()
                || !v[match cmd {
                    "search" => "query",
                    "info" => "videoId",
                    _ => "browseId",
                }]
                .is_string())
    {
        return Err("Esquema de script incompatible".into());
    }
    Ok(v)
}

const STOCK: &str = include_str!("../../../extractors/youtube.js");
fn script_source(path: &std::path::Path) -> Result<std::borrow::Cow<'static, str>, String> {
    use std::borrow::Cow;
    const MAX_SCRIPT_BYTES: u64 = 1024 * 1024;
    let source = match std::fs::File::open(path) {
        Ok(file) => {
            let mut source = String::with_capacity(STOCK.len() + 1);
            file.take(MAX_SCRIPT_BYTES + 1)
                .read_to_string(&mut source)
                .map_err(|e| format!("No se pudo leer youtube.js: {e}"))?;
            if source.len() as u64 > MAX_SCRIPT_BYTES {
                return Err("youtube.js supera el límite de 1 MiB".into());
            }
            Cow::Owned(source)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Cow::Borrowed(STOCK),
        Err(e) => return Err(e.to_string()),
    };
    Ok(source)
}

fn identity_mapper(source: &str) -> bool {
    // Any edit, including a change to the prelude, goes through QuickJS.
    source == STOCK
        && STOCK
            .trim_end()
            .ends_with("function mapResponse(cmd, json) { return json; }")
}

fn run_script<'a>(
    name: &str,
    path: &std::path::Path,
    cmd: &str,
    arg: &'a str,
) -> Result<std::borrow::Cow<'a, str>, String> {
    run_source(name, script_source(path)?, cmd, arg)
}

fn run_source<'a>(
    name: &str,
    source: std::borrow::Cow<'static, str>,
    cmd: &str,
    arg: &'a str,
) -> Result<std::borrow::Cow<'a, str>, String> {
    use rquickjs::{Context, Function, Runtime};
    if arg.len() > 8 * 1024 * 1024 {
        return Err("Entrada del extractor supera el límite de 8 MiB".into());
    }
    if name == "mapResponse" && identity_mapper(&source) {
        return Ok(std::borrow::Cow::Borrowed(arg));
    }
    let rt = Runtime::new().map_err(|e| e.to_string())?;
    rt.set_memory_limit(if arg.len() <= 128 * 1024 {
        8 << 20
    } else if arg.len() <= 1024 * 1024 {
        12 << 20
    } else {
        24 << 20
    });
    let start = std::time::Instant::now();
    rt.set_interrupt_handler(Some(Box::new(move || {
        start.elapsed() > Duration::from_millis(200)
    })));
    let context = Context::full(&rt).map_err(|e| e.to_string())?;
    let data = context
        .with(|ctx| -> rquickjs::Result<std::borrow::Cow<'_, str>> {
            ctx.eval::<(), _>(source.into_owned())?;
            ctx.eval::<(), _>("if(globalThis.apiVersion!==1)throw Error('apiVersion')")?;
            let f: Function = ctx.globals().get(name)?;
            // A custom mapper can also return the same input string.
            let input = rquickjs::String::from_str(ctx.clone(), arg)?;
            let mapped: rquickjs::String = f.call((cmd, input.clone()))?;
            Ok(if mapped == input {
                std::borrow::Cow::Borrowed(arg)
            } else {
                std::borrow::Cow::Owned(mapped.to_string()?)
            })
        })
        .map_err(|e| format!("youtube.js: {e}"))?;
    drop(context);
    drop(rt);
    Ok(data)
}

#[test]
fn oversized_external_extractor_is_rejected() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("np-js-large-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join("youtube.js");
    std::fs::write(&path, vec![b' '; 1024 * 1024 + 1]).map_err(|e| e.to_string())?;

    let error = script("payload", &path, "search", "test").unwrap_err();
    assert!(error.contains("1 MiB"));

    std::fs::remove_file(path).map_err(|e| e.to_string())?;
    std::fs::remove_dir(dir).map_err(|e| e.to_string())?;
    Ok(())
}

#[test]
fn oversized_extractor_argument_is_rejected() {
    let error = script(
        "payload",
        std::path::Path::new("missing-youtube.js"),
        "search",
        &"x".repeat(8 * 1024 * 1024 + 1),
    )
    .unwrap_err();
    assert!(error.contains("8 MiB"));
}

#[test]
fn reload() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("np-js-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("youtube.js");
    assert_eq!(script("payload", &path, "search", "test")?["query"], "test");
    std::fs::write(&path, "globalThis.apiVersion=1;function payload(){return JSON.stringify({rev:2,context:{},query:'test'})}").unwrap();
    assert_eq!(script("payload", &path, "search", "test")?["rev"], 2);
    std::fs::write(&path, "throw Error()").unwrap();
    assert!(script("payload", &path, "search", "test").is_err());
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
    Ok(())
}
fn script_path() -> Result<&'static std::path::Path, String> {
    // Cache only the executable-relative path. Every invocation still sees
    // edits and can pick up a newly installed external script.
    static PATH: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    if let Some(path) = PATH.get() {
        return Ok(path);
    }
    let path = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("extractors")
        .join("youtube.js");
    Ok(PATH.get_or_init(|| path))
}

// Only deserialize the public JSON object. Never evaluate page scripts.
fn watch_json(html: &str) -> Result<std::ops::Range<usize>, String> {
    let data = html
        .match_indices("ytInitialPlayerResponse")
        .find_map(|(index, marker)| html[index + marker.len()..].trim_start().strip_prefix('='))
        .ok_or("La página no contiene datos públicos de reproducción.")?;
    // Bound the JSON slice without materializing a second response tree.
    let mut stream = serde_json::Deserializer::from_str(data).into_iter::<serde::de::IgnoredAny>();
    stream
        .next()
        .ok_or("Faltan los datos del video.")?
        .map_err(|_| "Formato de página no compatible.")?;
    let offset = html.len() - data.len();
    Ok(offset..offset + stream.byte_offset())
}

#[cfg(test)]
fn watch_data(html: &str, id: &str) -> Reply {
    Ok(json!(player_reply(&html[watch_json(html)?], id)?))
}

// The native path needs only a small input window. Custom scripts retain
// the full mapResponse contract and the same per-endpoint byte ceiling.
fn youtube_document<T: serde::de::DeserializeOwned>(
    body: &mut ureq::Body,
    path: &std::path::Path,
    cmd: &str,
    limit: u64,
) -> Result<T, String> {
    let source = script_source(path)?;
    let response = body.with_config().limit(limit);
    if !identity_mapper(&source) {
        let raw = response.read_to_string().map_err(|e| e.to_string())?;
        let mapped = run_source("mapResponse", source, cmd, &raw)?;
        return parse_mapped(&mapped);
    }
    // The identity mapper needs neither QuickJS nor the source while reading the body.
    drop(source);
    let mut input = BufReader::with_capacity(16 * 1024, response.reader());
    loop {
        let bytes = input.fill_buf().map_err(|e| e.to_string())?;
        if bytes.is_empty() {
            return Err("Respuesta de YouTube vacía".into());
        }
        if let Some(first) = bytes.iter().find(|c| !c.is_ascii_whitespace()) {
            if *first != b'{' {
                return Err("Esquema de script incompatible".into());
            }
            break;
        }
        let len = bytes.len();
        input.consume(len);
    }
    serde_json::from_reader(input).map_err(|e| format!("JSON de YouTube inválido: {e}"))
}

fn parse_mapped<T: serde::de::DeserializeOwned>(data: &str) -> Result<T, String> {
    if !data.trim_start().starts_with('{') {
        return Err("Esquema de script incompatible".into());
    }
    serde_json::from_str(data).map_err(|e| format!("JSON de script inválido: {e}"))
}

#[derive(serde::Deserialize, Default)]
#[serde(default, rename_all = "camelCase")]
struct PlayerFields {
    playability_status: V,
    video_details: V,
    streaming_data: V,
    captions: V,
    cards: V,
}

fn player_reply(raw: &str, id: &str) -> Result<StreamInfo, String> {
    let data = run_script("mapResponse", script_path()?, "info", raw)?;
    player_fields(parse_mapped(&data)?, id)
}
fn player_fields(fields: PlayerFields, id: &str) -> Result<StreamInfo, String> {
    let v = V::Object(
        [
            ("playabilityStatus".into(), fields.playability_status),
            ("videoDetails".into(), fields.video_details),
            ("streamingData".into(), fields.streaming_data),
            ("captions".into(), fields.captions),
            ("cards".into(), fields.cards),
        ]
        .into_iter()
        .collect(),
    );
    let item = consume_media(v, false).map_err(|e| e.to_string())?;
    if item.id != id {
        return Err("El video recibido no coincide con el solicitado.".into());
    }
    Ok(item)
}

fn watch(id: &str) -> Reply {
    Ok(json!(watch_item(id)?))
}

fn watch_item(id: &str) -> Result<StreamInfo, String> {
    // Use the same browser identity as the player request to obtain visitorData.
    let body = player_payload(id, None);
    let user_agent = body
        .as_ref()
        .ok()
        .and_then(|v| v["context"]["client"]["userAgent"].as_str())
        .unwrap_or("NewPipe-Desktop");
    let html = agent()
        .get("https://www.youtube.com/watch")
        .query("v", id)
        .header("User-Agent", user_agent)
        .header("Accept", "text/html,application/xhtml+xml")
        .header("Accept-Language", "es-419,es;q=0.9,en;q=0.8")
        .call()
        .map_err(|e| youtube_http_error("watch", e))?
        .body_mut()
        .with_config()
        .limit(8 << 20)
        .read_to_string()
        .map_err(|e| youtube_http_error("watch", e))?;
    watch_item_reply(html, id, body)
}

fn youtube_http_error(stage: &str, error: ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(code) => format!("YouTube {stage} HTTP {code}"),
        other => format!("YouTube {stage} · {other}"),
    }
}

#[cfg(test)]
fn watch_reply(html: impl Into<String>, id: &str, body: Reply) -> Reply {
    Ok(json!(watch_item_reply(html, id, body)?))
}
fn watch_item_reply(html: impl Into<String>, id: &str, body: Reply) -> Result<StreamInfo, String> {
    let mut html = html.into();
    let visitor = visitor_data(&html);
    let api_key = innertube_api_key(&html);
    // Retain just the public fallback, not the entire page while requesting
    // another response. A broken fallback must not prevent the main request.
    let fallback = watch_json(&html).map(move |range| {
        html.truncate(range.end);
        html.drain(..range.start);
        html.shrink_to_fit();
        html
    });
    let fallback = || player_reply(&fallback?, id);
    let mut body = match body {
        Ok(body) if body["context"]["client"].is_object() => body,
        Ok(_) => {
            return fallback().map_err(|_| "youtube.js · context.client inválido".into());
        }
        Err(error) => return fallback().map_err(|_| error),
    };
    // A player request without visitorData is rejected by YouTube.
    let primary = match (visitor.as_deref(), api_key.as_deref()) {
        (Some(visitor), Some(key)) => {
            body["context"]["client"]["visitorData"] = json!(visitor);
            player_request(id, &body, key)
        }
        (None, _) => Err("YouTube no publicó VISITOR_DATA en la página.".into()),
        (_, None) => Err("YouTube no publicó INNERTUBE_API_KEY en la página.".into()),
    };
    primary.or_else(|first| fallback().map_err(|_| first))
}

fn config_string(html: &str, key: &str) -> Option<String> {
    let marker = format!("\"{key}\"");
    html.match_indices(marker.as_str())
        .find_map(|(index, matched)| {
            let rest = &html[index + matched.len()..];
            let (_, value) = rest.split_once(':')?;
            serde_json::Deserializer::from_str(value.trim_start())
                .into_iter::<String>()
                .next()?
                .ok()
        })
}

fn visitor_data(html: &str) -> Option<String> {
    config_string(html, "VISITOR_DATA")
}

fn innertube_api_key(html: &str) -> Option<String> {
    config_string(html, "INNERTUBE_API_KEY")
}
#[test]
fn reads_visitor_data_and_api_key() {
    let page =
        r#"ytcfg.set({"VISITOR_DATA":"abc\u003d","INNERTUBE_API_KEY":"AIza\u002dexample","x":1});"#;
    assert_eq!(visitor_data(page).as_deref(), Some("abc="));
    assert_eq!(innertube_api_key(page).as_deref(), Some("AIza-example"));
    assert_eq!(visitor_data("consent"), None);
    assert_eq!(innertube_api_key("consent"), None);
    let spaced = r#"{"VISITOR_DATA" : "visitor", "INNERTUBE_API_KEY" : "key"}"#;
    assert_eq!(visitor_data(spaced).as_deref(), Some("visitor"));
    assert_eq!(innertube_api_key(spaced).as_deref(), Some("key"));
    let mentioned = r#"var note = "\"VISITOR_DATA\":\"fake\""; ytcfg.set({"VISITOR_DATA":"real","INNERTUBE_API_KEY":"valid"});"#;
    assert_eq!(visitor_data(mentioned).as_deref(), Some("real"));
    assert_eq!(innertube_api_key(mentioned).as_deref(), Some("valid"));
}
#[test]
fn youtube_http_errors_include_the_stage_and_status() {
    assert_eq!(
        youtube_http_error("player", ureq::Error::StatusCode(403)),
        "YouTube player HTTP 403"
    );
    assert_eq!(
        youtube_http_error("watch", ureq::Error::StatusCode(429)),
        "YouTube watch HTTP 429"
    );
}

#[test]
fn visionos_player_payload() {
    let body = player_payload("abc", Some("visitor-token")).unwrap();
    assert_eq!(body["videoId"], "abc");
    assert_eq!(body["context"]["client"]["clientName"], "VISIONOS");
    assert_eq!(body["context"]["client"]["visitorData"], "visitor-token");
    assert_eq!(
        body["playbackContext"]["contentPlaybackContext"]["html5Preference"],
        "HTML5_PREF_WANTS"
    );
    assert_eq!(body["contentCheckOk"], true);
    assert_eq!(body["racyCheckOk"], true);
}

fn player_payload(id: &str, visitor: Option<&str>) -> Result<V, String> {
    let mut body = script("payload", script_path()?, "info", id)?;
    // YouTube expects visitorData inside context.client, not only as an HTTP header.
    if let Some(visitor) = visitor {
        body["context"]["client"]["visitorData"] = json!(visitor);
    }
    Ok(body)
}

fn player_request(id: &str, body: &V, api_key: &str) -> Result<StreamInfo, String> {
    let client = &body["context"]["client"];
    let visitor = client["visitorData"].as_str();
    let mut request = agent()
        .post("https://www.youtube.com/youtubei/v1/player")
        .query("key", api_key)
        .query("prettyPrint", "false")
        // Numeric id of the VISIONOS client named in youtube.js.
        .header("X-Youtube-Client-Name", "101")
        .header("X-Youtube-Client-Version", string(&client["clientVersion"]))
        .header("User-Agent", string(&client["userAgent"]))
        .header("Origin", "https://www.youtube.com")
        .header("Accept", "application/json");
    if let Some(visitor) = visitor {
        request = request.header("X-Goog-Visitor-Id", visitor);
    }
    let mut response = request
        .send_json(body)
        .map_err(|e| youtube_http_error("player", e))?;
    let fields = youtube_document(response.body_mut(), script_path()?, "info", 8 << 20)?;
    player_fields(fields, id)
}
#[test]
fn watch_only_public_matches() {
    let page = r#"<script>var ytInitialPlayerResponse = {"videoDetails":{"videoId":"abc","title":"};"},"streamingData":{"hlsManifestUrl":"https://example.org/sample.m3u8"}}; throw Error();</script>"#;
    assert_eq!(
        watch_data(page, "abc").unwrap()["tracks"][0]["url"],
        "https://example.org/sample.m3u8"
    );
    assert!(watch_data(page, "xyz").is_err());
    assert!(watch_data("consent", "abc").is_err());
    let unprefixed = r#"var note = "ytInitialPlayerResponse"; ytInitialPlayerResponse = {"videoDetails":{"videoId":"abc"},"streamingData":{"hlsManifestUrl":"https://example.org/live.m3u8"}};"#;
    assert_eq!(
        watch_data(unprefixed, "abc").unwrap()["tracks"][0]["url"],
        "https://example.org/live.m3u8"
    );

    // If InnerTube configuration is unavailable, keep the public page fallback.
    let public_page = r#"var ytInitialPlayerResponse = {"videoDetails":{"videoId":"abc"},"streamingData":{"formats":[{"url":"https://example.org/video.mp4","mimeType":"video/mp4","height":360}]}};"#;
    for payload in [
        Err("payload inválido".into()),
        Ok(json!({"context":{"client":7}})),
    ] {
        assert_eq!(
            watch_reply(public_page, "abc", payload).unwrap()["id"],
            "abc"
        );
    }
    assert_eq!(
        watch_reply("consent", "abc", Err("payload inválido".into())).unwrap_err(),
        "payload inválido"
    );
    let fallback = watch_reply(public_page, "abc", player_payload("abc", None)).unwrap();
    assert_eq!(
        fallback["tracks"][0]["url"],
        "https://example.org/video.mp4"
    );
    assert!(
        watch_reply("consent", "abc", player_payload("abc", None))
            .unwrap_err()
            .contains("VISITOR_DATA")
    );
    assert!(watch_data(r#"var ytInitialPlayerResponse={"videoDetails":{"videoId":"abc"},"streamingData":{"formats":[{"signatureCipher":"x"}]}};"#,"abc").is_err());
}

#[test]
fn compact_watch_preserves_metadata() {
    let html = format!(
        r#"🎥 {} ytInitialPlayerResponse = {{
        "videoDetails":{{"videoId":"abc","title":"¡Vídeo!"}},
        "streamingData":{{"formats":[{{"url":"https://example.org/test.mp4"}}]}},
        "captions":[{{"url":"https://example.org/text","label":"ES"}}],
        "trackingParams":"{}"
    }}; ignored"#,
        "á".repeat(32000),
        "x".repeat(8000)
    );
    let item = watch_reply(html, "abc", Err("sin conexión".into())).unwrap();
    assert_eq!(item["title"], "¡Vídeo!");
    assert_eq!(item["captions"][0]["label"], "ES");
    assert!(item.get("trackingParams").is_none());
}

/// What direct YouTube can do, as (script command, InnerTube endpoint).
fn direct_command(cmd: &str) -> Result<(&'static str, &'static str), String> {
    Err(match cmd {
        "search" | "search:1" => return Ok(("search", "search")),
        "info" => return Ok(("info", "player")),
        "channel" => return Ok(("channel", "browse")),
        "comments" | "playlist" => {
            "Requiere Invidious: desactivá «YouTube directo» o configurá una instancia"
        }
        _ if cmd.starts_with("search:") => "La paginación requiere una instancia Invidious",
        _ => "Comando desconocido",
    }
    .into())
}
#[test]
fn direct_commands() {
    assert_eq!(direct_command("search:1"), Ok(("search", "search")));
    for cmd in ["search:2", "comments", "playlist"] {
        assert!(direct_command(cmd).unwrap_err().contains("Invidious"));
    }
}
fn request(agent: &ureq::Agent, cmd: &str, arg: &str) -> Result<V, String> {
    let (cmd, endpoint) = direct_command(cmd)?;
    if cmd == "info" {
        return watch(arg).map_err(|e| format!("YouTube · {e}"));
    }
    serde_json::to_value(browse_direct(agent, cmd, endpoint, arg)?).map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
#[serde(untagged)]
pub enum Page {
    Rows(Vec<StreamInfo>),
    Channel(ChannelInfo),
}

pub fn browse(base: &str, cmd: &str, arg: &str) -> Result<(Page, String), String> {
    if base.is_empty() {
        let (cmd, endpoint) = direct_command(cmd)?;
        if cmd == "info" {
            return Err("Se esperaba una lista o canal".into());
        }
        return Ok((browse_direct(agent(), cmd, endpoint, arg)?, String::new()));
    }
    let (cmd, page) = paged_command(cmd);
    try_servers(base, |url| {
        let req = api_request(agent(), url, cmd, arg, page)?;
        Ok((catalog::page(req, cmd, arg)?, url.to_owned()))
    })
}

fn browse_direct(
    agent: &ureq::Agent,
    cmd: &str,
    endpoint: &str,
    arg: &str,
) -> Result<Page, String> {
    if cmd == "search" {
        let (rows, _) = direct_fields::<60, serde::de::IgnoredAny>(agent, cmd, endpoint, arg)?;
        return Ok(Page::Rows(rows));
    }
    let (videos, metadata) = direct_fields::<60, ChannelMetadata>(agent, cmd, endpoint, arg)?;
    let profile = metadata.and_then(|m| m.channel).unwrap_or_default();
    Ok(Page::Channel(ChannelInfo {
        id: arg.into(),
        name: bounded_owned(profile.title, 128),
        description: bounded_owned(profile.description, 4096),
        videos,
    }))
}
#[derive(serde::Deserialize)]
struct BrowseFields<const LIMIT: usize, Metadata> {
    contents: Option<discovery::Rows<LIMIT>>,
    metadata: Option<Metadata>,
}
#[derive(serde::Deserialize)]
struct ChannelMetadata {
    #[serde(rename = "channelMetadataRenderer")]
    channel: Option<ChannelProfile>,
}
#[derive(Default, serde::Deserialize)]
#[serde(default)]
struct ChannelProfile {
    title: V,
    description: V,
}

// Chrome on Windows: the WEB client declared by youtube.js runs in a
// browser, and some YouTube edges reject the bare ureq user agent.
const WEB_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// Identify the WEB client on search and channel requests the same way
/// player_request identifies VISIONOS. Without these headers YouTube may
/// answer as if the traffic were a bot (400/403) or change its shape.
fn direct_request(endpoint: &str, body: &V) -> Result<ureq::http::Request<String>, String> {
    let version = string(&body["context"]["client"]["clientVersion"]);
    let payload = serde_json::to_string(body).map_err(|e| e.to_string())?;
    let mut builder = ureq::http::Request::builder()
        .method("POST")
        .uri(format!(
            "https://www.youtube.com/youtubei/v1/{endpoint}?prettyPrint=false"
        ))
        // Numeric id of the WEB client named in youtube.js.
        .header("X-Youtube-Client-Name", "1")
        .header("User-Agent", WEB_USER_AGENT)
        .header("Origin", "https://www.youtube.com")
        .header("Accept", "application/json")
        .header("Content-Type", "application/json");
    if !version.is_empty() {
        builder = builder.header("X-Youtube-Client-Version", version);
    }
    builder.body(payload).map_err(|e| e.to_string())
}

fn direct_fields<const LIMIT: usize, Metadata: serde::de::DeserializeOwned>(
    agent: &ureq::Agent,
    cmd: &str,
    endpoint: &str,
    arg: &str,
) -> Result<(Vec<StreamInfo>, Option<Metadata>), String> {
    let path = script_path()?;
    let body = script("payload", path, cmd, arg)?;
    let mut response = agent
        .run(direct_request(endpoint, &body)?)
        .map_err(|e| e.to_string())?;
    let limit = if cmd == "search" { 4 << 20 } else { 6 << 20 };
    let fields: BrowseFields<LIMIT, Metadata> =
        youtube_document(response.body_mut(), path, cmd, limit)?;
    let rows = fields
        .contents
        .ok_or("Respuesta sin contenido compatible")?;
    Ok((rows.0, fields.metadata))
}

const FEED_ROWS: usize = 10;
// One budget for the whole feed merge; see merged_feed_within.
const FEED_DEADLINE: Duration = Duration::from_secs(45);
// Keep timestamps alongside native rows only until the merge. The legacy
// JSON entry points still expose the original flattened objects.
#[derive(serde::Serialize)]
struct FeedRow {
    #[serde(flatten)]
    stream: StreamInfo,
    #[serde(skip_serializing_if = "Option::is_none")]
    published: Option<V>,
}
type FeedRows = Result<Vec<FeedRow>, String>;

fn feed_rows(base: &str, id: &str) -> FeedRows {
    if base.is_empty() {
        let (rows, _) =
            direct_fields::<FEED_ROWS, serde::de::IgnoredAny>(agent(), "channel", "browse", id)?;
        return Ok(rows
            .into_iter()
            .map(|stream| FeedRow {
                stream,
                published: None,
            })
            .collect());
    }
    try_servers(base, |url| {
        catalog::feed(api_request(agent(), url, "channel", id, 1)?)
    })
}
type Reply = Result<V, String>;
enum Job {
    Query(String, String, mpsc::SyncSender<Reply>),
    Feed(String, mpsc::SyncSender<FeedRows>),
}
pub struct Pool {
    tx: mpsc::SyncSender<Job>,
    feed_limit: usize,
}
impl Pool {
    pub fn new() -> std::io::Result<Self> {
        Self::with_instance(std::env::var("NP_INSTANCE").unwrap_or_default())
    }
    pub fn with_instance(instance: String) -> std::io::Result<Self> {
        Self::for_profile(instance, false)
    }
    pub fn for_profile(instance: String, nano: bool) -> std::io::Result<Self> {
        let workers = if nano { 1 } else { 2 };
        let feed_limit = feed_limit_for_profile(nano);
        let (tx, rx) = mpsc::sync_channel::<Job>(if nano { 2 } else { 8 });
        let rx = Arc::new(Mutex::new(rx));
        let instance = Arc::new(instance);
        for _ in 0..workers {
            let rx = rx.clone();
            let base = instance.clone();
            thread::Builder::new()
                .name("np-extractor".into())
                .stack_size(1024 * 1024)
                .spawn(move || {
                    loop {
                        let job = match rx.lock() {
                            Ok(q) => q.recv(),
                            Err(_) => break,
                        };
                        match job {
                            Ok(Job::Feed(id, reply)) => {
                                let _ = reply.send(feed_rows(&base, &id));
                            }
                            Ok(Job::Query(cmd, arg, reply)) => {
                                let result = if cmd == "feed-channel" {
                                    feed_rows(&base, &arg).and_then(feed_json)
                                } else {
                                    fetch(&base, &cmd, &arg)
                                };
                                let _ = reply.send(result);
                            }
                            Err(_) => break,
                        }
                    }
                })?;
        }
        Ok(Self { tx, feed_limit })
    }
    pub fn submit(&self, cmd: String, arg: String) -> Result<mpsc::Receiver<Reply>, String> {
        let (tx, rx) = mpsc::sync_channel(1);
        self.tx
            .try_send(Job::Query(cmd, arg, tx))
            .map_err(|e| e.to_string())?;
        Ok(rx)
    }
}
fn api_response(
    a: &ureq::Agent,
    base: &str,
    cmd: &str,
    arg: &str,
    page: u32,
    metadata: bool,
) -> Reply {
    read_api(api_request(a, base, cmd, arg, page)?, cmd, metadata)
}
type ApiRequest = ureq::RequestBuilder<ureq::typestate::WithoutBody>;
fn api_request(
    a: &ureq::Agent,
    base: &str,
    cmd: &str,
    arg: &str,
    page: u32,
) -> Result<ApiRequest, String> {
    let root = base.trim_end_matches('/');
    let id = arg
        .bytes()
        .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c));
    let req = match cmd {
        "search" => a
            .get(format!("{root}/api/v1/search"))
            .query("type", "video")
            .query("q", arg)
            .query("page", page.to_string()),
        "playlist" if id => a
            .get(format!("{root}/api/v1/playlists/{arg}"))
            .query("page", page.to_string()),
        "comments" if id => a.get(format!("{root}/api/v1/comments/{arg}")),
        "channel" if id => a.get(format!("{root}/api/v1/channels/{arg}")),
        "info" if id => a.get(format!("{root}/api/v1/videos/{arg}")),
        _ => return Err("Comando o ID no válido".into()),
    };
    Ok(req)
}
fn invidious(
    a: &ureq::Agent,
    base: &str,
    cmd: &str,
    arg: &str,
    page: u32,
    metadata: bool,
) -> Reply {
    let v = api_response(a, base, cmd, arg, page, metadata)?;
    if cmd == "comments" && v["comments"].is_array() {
        return Ok(v);
    }
    if cmd == "comments" {
        return Err("Comentarios no disponibles".into());
    }
    normalize_api(base, cmd, arg, v, metadata)
}
pub fn discussion(bases: &str, id: &str) -> Result<(DiscussionPage, String), String> {
    if bases.is_empty() {
        return Err("Los comentarios requieren una instancia Invidious".into());
    }
    try_servers(bases, |base| {
        let req = api_request(agent(), base, "comments", id, 1)?;
        Ok((read_discussion(req)?, base.to_owned()))
    })
}
pub fn replies(base: &str, id: &str, token: &str) -> Reply {
    read_api(reply_request(base, id, token)?, "comments", false)
}
/// Continuations belong to the server that returned the parent thread.
pub fn discussion_replies(base: &str, id: &str, token: &str) -> Result<DiscussionPage, String> {
    read_discussion(reply_request(base, id, token)?)
}
fn reply_request(base: &str, id: &str, token: &str) -> Result<ApiRequest, String> {
    if id.is_empty()
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
        || token.is_empty()
        || token.len() > 16384
        || !(base.starts_with("https://") || base.starts_with("http://"))
    {
        return Err("Hilo no disponible".into());
    }
    let req = api_request(agent(), base, "comments", id, 1)?.query("continuation", token);
    Ok(req)
}
// The UI only needs playback fields. Invidious can also send large arrays of
// recommendations and HTML descriptions. Skip these in the streaming reader.
// The CLI metadata route still gets the entire document.
struct PlaybackFields(V);

impl<'de> serde::Deserialize<'de> for PlaybackFields {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        d.deserialize_map(PlaybackPart::Video).map(Self)
    }
}

// Apply a different projection inside each format and its audio metadata.
// Unknown fields are skipped directly in the reader, even for large arrays.
#[derive(Clone, Copy)]
enum PlaybackPart {
    Video,
    Formats,
    Track,
    Audio,
}
impl<'de> serde::de::DeserializeSeed<'de> for PlaybackPart {
    type Value = V;

    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<V, D::Error> {
        d.deserialize_any(self)
    }
}
impl<'de> serde::de::Visitor<'de> for PlaybackPart {
    type Value = V;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("datos de reproducción")
    }

    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<V, A::Error> {
        let mut kept = serde_json::Map::new();
        while let Some(key) = map.next_key::<String>()? {
            let value = match (self, key.as_str()) {
                (Self::Video, "formatStreams" | "adaptiveFormats") => {
                    map.next_value_seed(Self::Formats)?
                }
                (Self::Track, "audioTrack") => map.next_value_seed(Self::Audio)?,
                (
                    Self::Video,
                    "error" | "videoId" | "title" | "author" | "authorId" | "channelId"
                    | "thumbnail" | "hlsUrl" | "dashUrl" | "captions" | "cards",
                )
                | (
                    Self::Track,
                    "url" | "type" | "height" | "resolution" | "qualityLabel" | "size" | "fps"
                    | "bitrate" | "xtags",
                )
                | (Self::Audio, "displayName" | "id") => map.next_value()?,
                _ => {
                    map.next_value::<serde::de::IgnoredAny>()?;
                    continue;
                }
            };
            kept.insert(key, value);
        }
        Ok(V::Object(kept))
    }

    fn visit_seq<S: serde::de::SeqAccess<'de>>(self, mut seq: S) -> Result<V, S::Error> {
        if !matches!(self, Self::Formats) {
            while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
            return Ok(V::Null);
        }
        let mut formats = Vec::new();
        let mut present = false;
        while let Some(row) = seq.next_element_seed(Self::Track)? {
            present = true;
            if row["url"]
                .as_str()
                .is_some_and(|url| url.len() <= MAX_MEDIA_URL_BYTES)
            {
                formats.push(row);
            }
        }
        // read_media distinguishes an unsupported list from an empty list.
        if present && formats.is_empty() {
            formats.push(V::Null);
        }
        Ok(V::Array(formats))
    }

    // As with Value::as_array / get, ignore optional fields of the wrong type.
    fn visit_unit<E>(self) -> Result<V, E> {
        Ok(V::Null)
    }
    fn visit_bool<E>(self, _: bool) -> Result<V, E> {
        Ok(V::Null)
    }
    fn visit_str<E>(self, _: &str) -> Result<V, E> {
        Ok(V::Null)
    }
    fn visit_f64<E>(self, _: f64) -> Result<V, E> {
        Ok(V::Null)
    }
    fn visit_i64<E>(self, _: i64) -> Result<V, E> {
        Ok(V::Null)
    }
    fn visit_u64<E>(self, _: u64) -> Result<V, E> {
        Ok(V::Null)
    }
}
// Skip nested HTML, avatars and unrelated channel metadata before creating a JSON tree.
#[derive(serde::Deserialize, serde::Serialize)]
pub struct DiscussionPage<Rows = Vec<CommentFields>> {
    pub comments: Rows,
    #[serde(default)]
    pub continuation: V,
}
#[derive(serde::Deserialize, serde::Serialize, Default)]
#[serde(default, rename_all = "camelCase")]
pub struct CommentFields {
    pub author: V,
    pub author_id: V,
    pub content: V,
    pub published_text: V,
    pub is_pinned: V,
    pub like_count: V,
    pub replies: V,
}
#[test]
fn compact_thread_keeps_replies() {
    let page:DiscussionPage=serde_json::from_value(json!({"comments":[{"authorId":"id","content":"hola","contentHtml":"ignored","replies":{"continuation":"x"}}]})).unwrap();
    let row = &json!(page)["comments"][0];
    assert_eq!(row["authorId"], "id");
    assert_eq!(row["replies"]["continuation"], "x");
    assert!(row.get("contentHtml").is_none());
}
impl catalog::Row for CommentFields {
    fn visible(&self) -> bool {
        self.content.as_str().is_some_and(|s| !s.trim().is_empty())
    }
}

fn read_discussion(req: ApiRequest) -> Result<DiscussionPage, String> {
    let page: DiscussionPage<catalog::Limited<CommentFields, 50>> = read_body(req, 2 << 20)?;
    // The body cap bounds every field together; each retained string gets
    // its own ceiling so one huge comment cannot inflate rows and SQLite.
    let mut comments = page.comments.0;
    for row in &mut comments {
        bound_value(&mut row.author, 128);
        bound_value(&mut row.author_id, 128);
        bound_value(&mut row.content, 4096);
        bound_value(&mut row.published_text, 64);
    }
    Ok(DiscussionPage {
        comments,
        continuation: page.continuation,
    })
}

fn read_body<T: serde::de::DeserializeOwned>(req: ApiRequest, limit: u64) -> Result<T, String> {
    let mut response = req
        .config()
        .timeout_global(Some(Duration::from_secs(8)))
        .build()
        .call()
        .map_err(|e| match e {
            ureq::Error::StatusCode(code) => format!("HTTP {code}"),
            other => other.to_string(),
        })?;
    let body = response.body_mut();
    if body.content_length().is_some_and(|len| len <= 128 * 1024) {
        return body
            .with_config()
            .limit(limit)
            .read_json()
            .map_err(|e| e.to_string());
    }
    let input = BufReader::with_capacity(16 * 1024, body.with_config().limit(limit).reader());
    serde_json::from_reader(input).map_err(|e| e.to_string())
}
fn read_api(req: ApiRequest, cmd: &str, metadata: bool) -> Reply {
    match cmd {
        "comments" => serde_json::to_value(read_body::<DiscussionPage>(req, 2 << 20)?)
            .map_err(|e| e.to_string()),
        "info" if !metadata => read_body::<PlaybackFields>(req, 8 << 20).map(|v| v.0),
        "info" => read_body(req, 8 << 20),
        _ => read_body(req, 4 << 20),
    }
}
// Host of an absolute URL, without port or userinfo.
fn url_host(url: &str) -> Option<&str> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    let host = authority.split(':').next().unwrap_or("");
    (!host.is_empty()).then_some(host)
}

/// Track URLs must stay on the instance that returned them or on YouTube's
/// own CDN. Anything else — cloud metadata services or arbitrary internal
/// hosts — is dropped before libmpv could request it from inside the
/// user's network. The direct YouTube path builds its URLs from
/// youtube.com's own HTML, so it only ever reaches these suffixes.
fn host_allowed(url: &str, base: &str) -> bool {
    let Some(host) = url_host(url) else {
        return false;
    };
    if let Some(instance) = url_host(base)
        && host.eq_ignore_ascii_case(instance)
    {
        return true;
    }
    const SUFFIX: [&str; 6] = [
        ".youtube.com",
        ".youtube-nocookie.com",
        ".googlevideo.com",
        ".ytimg.com",
        ".googleusercontent.com",
        ".ggpht.com",
    ];
    let host = host.to_ascii_lowercase();
    host == "youtube.com" || SUFFIX.iter().any(|suffix| host.ends_with(suffix))
}

fn absolutized(url: &str, base: &str) -> String {
    let mut value = V::String(url.to_owned());
    absolute(&mut value, base);
    string(&value)
}

fn normalize_video(base: &str, normalized: &mut V) -> Result<(), String> {
    if !normalized.is_object() {
        return Err("Respuesta de video inválida".into());
    }

    for key in ["hlsUrl", "dashUrl"] {
        let Some(url) = normalized.get(key).and_then(V::as_str).map(str::to_owned) else {
            continue;
        };
        let absolute_url = absolutized(&url, base);
        if host_allowed(&absolute_url, base) {
            if let Some(slot) = normalized.get_mut(key) {
                *slot = V::String(absolute_url);
            }
        } else {
            normalized.as_object_mut().map(|row| row.remove(key));
        }
    }
    for key in ["adaptiveFormats", "formatStreams", "captions"] {
        if let Some(formats) = normalized.get_mut(key).and_then(V::as_array_mut) {
            for row in formats.iter_mut() {
                let allowed = row
                    .get("url")
                    .and_then(V::as_str)
                    .is_some_and(|url| host_allowed(&absolutized(url, base), base));
                if !allowed {
                    row.as_object_mut().map(|row| row.remove("url"));
                } else if let Some(url) = row.get_mut("url") {
                    absolute(url, base);
                }
            }
        }
    }
    Ok(())
}
fn normalize_api(base: &str, cmd: &str, arg: &str, v: V, metadata: bool) -> Reply {
    if cmd == "playlist" {
        return map_api("search", arg, &v["videos"]);
    }
    if cmd == "info" {
        let mut normalized = v;
        normalize_video(base, &mut normalized)?;
        let mut item = map_api(cmd, arg, &normalized)?;
        if metadata {
            item["metadata"] = normalized;
        }
        return Ok(item);
    }
    map_api(cmd, arg, &v)
}
fn absolute(v: &mut V, base: &str) {
    if let Some(path) = v.as_str()
        && path.starts_with('/')
        && !path.starts_with("//")
    {
        *v = V::String(format!("{}{path}", base.trim_end_matches('/')))
    }
}
fn api_rows(list: &V, limit: usize) -> Reply {
    let items:Vec<_>=list.as_array().ok_or("Lista ausente")?.iter().filter(|x|x["videoId"].is_string()).take(limit).map(|x|json!({
        "id":x["videoId"],
        "author":bounded_string(&x["author"],128),
        "channel_id":bounded_string(&x["authorId"],256),
        "duration":duration(&x["lengthSeconds"]),
        "detail":bounded_string(&x["publishedText"],160),
        "published":x["published"],
        "title":bounded_string(&x["title"],300),
        "thumbnail":x["videoThumbnails"][1]["url"].as_str().filter(|u|valid_thumb_url(u)).unwrap_or_default(),
        "tracks":[]
    })).collect();
    Ok(V::Array(items))
}
/// An instance answers with a body of its own; refuse a different video so
/// a redirecting or malicious server cannot substitute content.
fn expect_id(id: &str, v: &V) -> Result<(), String> {
    if id.is_empty() {
        return Ok(());
    }
    match v["videoId"].as_str() {
        Some(found) if found != id => {
            Err("El video recibido no coincide con el solicitado.".into())
        }
        _ => Ok(()),
    }
}
fn map_api(cmd: &str, arg: &str, v: &V) -> Reply {
    if let Some(e) = v["error"].as_str() {
        return Err(e.into());
    }
    if cmd == "info" {
        expect_id(arg, v)?;
        return serde_json::to_value(media_info(v, true).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string());
    }
    let list = if cmd == "channel" {
        &v["latestVideos"]
    } else {
        v
    };
    let rows = api_rows(list, 60)?;
    if cmd != "channel" {
        return Ok(rows);
    }
    let mut channel = json!({
        "name": bounded_string(&v["author"], 128),
        "description": bounded_string(&v["description"], 4096),
        "id": arg
    });
    channel["videos"] = rows;
    Ok(channel)
}
#[test]
fn small_player_reply_keeps_tracks_and_drops_metadata() {
    let input = json!({"videoId":"v","title":"📺","hlsUrl":"/video.m3u8","recommendedVideos":[{"videoId":"r"}]});
    let mut full = normalize_api("https://example.org", "info", "v", input.clone(), true).unwrap();
    let small = normalize_api("https://example.org", "info", "v", input, false).unwrap();
    assert!(full.as_object_mut().unwrap().remove("metadata").is_some());
    assert_eq!(small, full);
}
#[test]
fn native_playback_matches_full_metadata_without_extra_fields() {
    let base = "https://instance.example";
    let mut full = json!({
        "videoId":"v","title":"Demo","authorId":"creator",
        "formatStreams":[{"url":"/muxed","type":"video/mp4","qualityLabel":"360p"}],
        "adaptiveFormats":[
            {"url":"/video","type":"video/mp4","size":"1280x720","fps":30,"bitrate":"1500000","unused":[1,2,3]},
            {"url":"/audio","type":"audio/mp4","audioTrack":{"id":"ja.or","displayName":"日本語","unused":"ignored"}}
        ],
        "hlsUrl":"/playlist.m3u8","dashUrl":"/manifest.mpd",
        "captions":[{"url":"/captions","label":"Español"}],
        "recommendedVideos":[{"videoId":"ignored"}]
    });
    let json = full.to_string();
    let PlaybackFields(mut compact) = serde_json::from_reader(json.as_bytes()).unwrap();
    assert!(compact.get("recommendedVideos").is_none());
    assert!(compact["adaptiveFormats"][0].get("unused").is_none());
    assert!(
        compact["adaptiveFormats"][1]["audioTrack"]
            .get("unused")
            .is_none()
    );
    normalize_video(base, &mut compact).unwrap();
    normalize_video(base, &mut full).unwrap();
    let item = consume_media(compact, true).unwrap();
    assert_eq!(item.tracks.len(), 5);
    assert_eq!(item.tracks[1].height, 720);
    assert_eq!(item.tracks[2].role, np_core::AudioRole::Original);
    assert_eq!(item.captions[0].url, "https://instance.example/captions");
    assert_eq!(json!(item), json!(media_info(&full, true).unwrap()));
}

#[test]
fn filtered_formats_keep_missing_and_unsupported_distinct() {
    for (formats, error) in [
        (json!([]), MediaError::Missing),
        (
            json!([null, false, {"type":"video/mp4"}]),
            MediaError::Unsupported,
        ),
        (
            json!([{"url":format!("https://example.org/{}", "z".repeat(MAX_MEDIA_URL_BYTES))}]),
            MediaError::Unsupported,
        ),
    ] {
        let raw = json!({"videoId":"v","adaptiveFormats":formats});
        let PlaybackFields(doc) = serde_json::from_value(raw).unwrap();
        assert_eq!(consume_media(doc, true).unwrap_err(), error);
    }
}
#[test]
fn mapped_response_preserves_input_and_edits() {
    let path = std::env::temp_dir().join(format!("mapping-{}.js", std::process::id()));
    let data = r#"{"test":"á 🌞"}"#;
    for (body, expected) in [
        ("return s", "á 🌞"),
        ("return s.replace('á','ok')", "ok 🌞"),
    ] {
        std::fs::write(
            &path,
            format!("globalThis.apiVersion=1;function mapResponse(c,s){{{body}}}"),
        )
        .unwrap();
        assert_eq!(
            script("mapResponse", &path, "info", data).unwrap()["test"],
            expected
        );
    }
    std::fs::remove_file(path).unwrap();
}
#[test]
fn media_sources() {
    assert_eq!(info(&json!({"videoDetails":{"videoId":"a"},"streamingData":{"formats":[{"signatureCipher":"x"}]}})).unwrap_err(),MediaError::Unsupported);
    let m = map_api(
        "info",
        "a",
        &json!({"videoId":"a","hlsUrl":"https://example.org/a","dashUrl":"https://example.org/b"}),
    )
    .unwrap();
    assert_eq!(m["tracks"].as_array().unwrap().len(), 2);
}
fn paged_command(cmd: &str) -> (&str, u32) {
    let (cmd, p) = cmd.split_once(':').unwrap_or((cmd, "1"));
    let page = p.parse::<u32>().unwrap_or(1).clamp(1, 1000);
    (cmd, page)
}
fn providers(a: &ureq::Agent, bases: &str, cmd: &str, arg: &str, metadata: bool) -> Reply {
    let (cmd, page) = paged_command(cmd);
    try_servers(bases, |url| {
        let mut v = invidious(a, url, cmd, arg, page, metadata)?;
        if v.is_object() {
            v["instance"] = json!(url)
        } else if let Some(row) = v.get_mut(0) {
            row["instance"] = json!(url)
        }
        Ok(v)
    })
}
fn try_servers<T>(
    bases: &str,
    mut request: impl FnMut(&str) -> Result<T, String>,
) -> Result<T, String> {
    let mut errors = Vec::new();
    for url in bases.split(',').map(str::trim).take(3) {
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err("URL de instancia no válida".into());
        }
        match request(url) {
            Ok(value) => return Ok(value),
            Err(e) => {
                let label = if PUBLIC.contains(&url) {
                    url.trim_start_matches("https://").to_owned()
                } else {
                    format!("Servidor {}", errors.len() + 1)
                };
                errors.push(format!("{label} ({e})"));
            }
        }
    }
    Err(errors.join(" · "))
}
pub const FEED_LIMIT: usize = 32;
pub const NANO_FEED_LIMIT: usize = 8;
pub const fn feed_limit_for_profile(nano: bool) -> usize {
    if nano { NANO_FEED_LIMIT } else { FEED_LIMIT }
}
/// Newest first when every video has a date. Direct YouTube sends none,
/// so there the channels take turns instead of appearing one after another.
fn merge(channels: Vec<Vec<FeedRow>>) -> Vec<FeedRow> {
    let longest = channels.iter().map(Vec::len).max().unwrap_or(0);
    let mut channels: Vec<_> = channels.into_iter().map(Vec::into_iter).collect();
    let mut items = Vec::with_capacity(channels.iter().map(|c| c.len()).sum());
    for _ in 0..longest {
        items.extend(channels.iter_mut().filter_map(Iterator::next));
    }
    drop(channels);
    let published = |v: &FeedRow| v.published.as_ref().and_then(V::as_u64);
    if items.iter().all(|v| published(v).is_some()) {
        items.sort_by_cached_key(|v| std::cmp::Reverse(published(v)));
    } else if items
        .iter()
        .all(|v| matches!(&v.published, Some(V::String(_))))
    {
        items.sort_by(|a, b| {
            let left = a.published.as_ref().and_then(V::as_str);
            let right = b.published.as_ref().and_then(V::as_str);
            right.cmp(&left)
        });
    } else if items
        .iter()
        .all(|v| matches!(&v.published, Some(t) if !t.is_null()))
    {
        items.sort_by_cached_key(|v| {
            std::cmp::Reverse(
                published(v)
                    .map(|n| format!("{n:020}"))
                    .unwrap_or_else(|| v.published.as_ref().map(string).unwrap_or_default()),
            )
        });
    }
    // Borrow IDs while marking duplicates. Move each unique row at most once.
    let mut seen = std::collections::HashSet::with_capacity(items.len());
    let keep: Vec<_> = items
        .iter()
        .map(|v| seen.insert(v.stream.id.as_str()))
        .collect();
    drop(seen);
    let mut keep = keep.into_iter();
    items.retain(|_| keep.next().unwrap_or(false));
    items
}

fn feed_json(rows: Vec<FeedRow>) -> Reply {
    serde_json::to_value(rows).map_err(|e| e.to_string())
}

#[test]
fn feed_order() {
    let ids = |v: Vec<FeedRow>| v.into_iter().map(|v| v.stream.id).collect::<String>();
    let plain = |id: &str| FeedRow {
        stream: StreamInfo {
            id: id.into(),
            ..Default::default()
        },
        published: None,
    };
    let dated = |id: &str, t: u64| FeedRow {
        published: Some(t.into()),
        ..plain(id)
    };
    assert_eq!(
        ids(merge(vec![vec![plain("a"), plain("b")], vec![plain("c")]])),
        "acb"
    );
    assert_eq!(
        ids(merge(vec![
            vec![dated("a", 3), dated("b", 1)],
            vec![dated("c", 2)]
        ])),
        "acb"
    );
}

#[test]
fn nano_feed_deduplicates_after_sorting_and_keeps_the_latest_upload() {
    let pool = Pool::for_profile(String::new(), true).unwrap();
    assert_eq!(pool.feed_limit, 8);
    assert_eq!(feed_limit_for_profile(false), 32);
    let row = |id: &str, date: u64| FeedRow {
        stream: StreamInfo {
            id: id.to_owned(),
            title: date.to_string(),
            ..Default::default()
        },
        published: Some(date.into()),
    };
    let rows = merge(vec![
        vec![row("same", 2), row("other", 3)],
        vec![row("same", 4)],
    ]);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].stream.title, "4");
    assert_eq!(rows[1].stream.id, "other");
    let raw = feed_json(rows).unwrap();
    assert_eq!(raw[0]["id"], "same");
    assert_eq!(raw[0]["published"], 4);
}
impl Pool {
    pub fn feed(&self, ids: &str) -> Reply {
        feed_json(self.merged_feed(ids)?)
    }

    pub fn feed_streams(&self, ids: &str) -> Result<Vec<StreamInfo>, String> {
        Ok(self
            .merged_feed(ids)?
            .into_iter()
            .map(|row| row.stream)
            .collect())
    }

    fn merged_feed(&self, ids: &str) -> FeedRows {
        self.merged_feed_within(ids, FEED_DEADLINE)
    }

    /// Per-request timeouts bound each call, not the whole merge: with two
    /// channels per round and up to three bases each, a slow instance per
    /// round could hold the loader for minutes. Anything still pending
    /// when the budget expires is dropped; whatever arrived is merged.
    fn merged_feed_within(&self, ids: &str, budget: Duration) -> FeedRows {
        let mut channels = Vec::with_capacity(self.feed_limit);
        let deadline = std::time::Instant::now() + budget;
        let mut ids = ids.lines().filter(|s| !s.is_empty()).take(self.feed_limit);
        let submit = |id: &str| {
            let (tx, rx) = mpsc::sync_channel(1);
            self.tx.try_send(Job::Feed(id.to_owned(), tx)).ok()?;
            Some(rx)
        };
        while let Some(first) = ids.next() {
            if std::time::Instant::now() >= deadline {
                break;
            }
            let jobs = [submit(first), ids.next().and_then(submit)];
            for job in jobs.into_iter().flatten() {
                let left = deadline.saturating_duration_since(std::time::Instant::now());
                if left.is_zero() {
                    break;
                }
                match job.recv_timeout(left) {
                    Ok(Ok(rows)) => channels.push(rows),
                    _ => break,
                }
            }
        }
        let items = merge(channels);
        if items.is_empty() {
            return Err("Feed vacío o no disponible".into());
        }
        Ok(items)
    }
}

// Keep the public list identical to the previous manual playback action.
pub const PUBLIC: [&str; 3] = [
    "https://invidious.nerdvpn.de",
    "https://yt.chocolatemoo53.com",
    "https://invidious.tiekoetter.com",
];

pub fn route(s: &np_core::Settings, cmd: &str, preferred: &str) -> String {
    if !s.instance.trim().is_empty() {
        return s.instance.trim().to_owned();
    }
    if s.direct_experimental
        || !matches!(
            cmd.split(':').next(),
            Some("info" | "comments" | "playlist")
        )
    {
        return String::new();
    }
    public_order(preferred)
}

pub fn public_order(preferred: &str) -> String {
    let mut servers = PUBLIC;
    if let Some(i) = servers.iter().position(|s| *s == preferred) {
        servers[..=i].rotate_right(1)
    }
    servers.join(",")
}

// One blocking call on the caller's worker. Clones of Agent share idle connections.
fn agent() -> &'static ureq::Agent {
    static HTTP: std::sync::LazyLock<ureq::Agent> = std::sync::LazyLock::new(|| {
        ureq::Agent::config_builder()
            // Dead servers fail fast; slow but working ones may finish.
            .timeout_connect(Some(Duration::from_secs(4)))
            .timeout_recv_response(Some(Duration::from_secs(6)))
            .timeout_global(Some(Duration::from_secs(8)))
            // A redirect chain is an easy way to reach hosts the user never
            // chose. YouTube and Invidious answer directly; two hops cover
            // their http→https and trailing-slash redirects.
            .max_redirects(2)
            // Feed requests run in pairs; keep both TLS connections warm.
            .max_idle_connections(4)
            .max_idle_connections_per_host(2)
            .build()
            .into()
    });
    &HTTP
}
pub fn fetch(base: &str, cmd: &str, arg: &str) -> Reply {
    if base.is_empty() {
        request(agent(), cmd, arg)
    } else {
        providers(agent(), base, cmd, arg, true)
    }
}
/// Skip retaining the raw API response when only playback data is needed.
pub fn playback(base: &str, id: &str) -> Reply {
    if base.is_empty() {
        request(agent(), "info", id)
    } else {
        providers(agent(), base, "info", id, false)
    }
}
/// Only for the built-in automatic playback route. Explicit instances
/// and manual retries must never send their IDs to another provider.
pub fn automatic_video(bases: &str, id: &str) -> Reply {
    automatic(bases, id, true)
}
pub fn automatic_playback(bases: &str, id: &str) -> Reply {
    automatic(bases, id, false)
}
fn validate_automatic(bases: &str, id: &str) -> Result<(), String> {
    if (!bases.is_empty() && !bases.split(',').all(|url| PUBLIC.contains(&url)))
        || id.is_empty()
        || !id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
    {
        return Err("Servidor o identificador de video inválido".into());
    }
    Ok(())
}

/// Native UI path. Keep the selected tracks in Rust, including shared URLs.
pub fn playback_item(
    bases: &str,
    id: &str,
    automatic: bool,
) -> Result<(StreamInfo, String), String> {
    if automatic {
        validate_automatic(bases, id)?;
    }
    let direct = || watch_item(id).map(|item| (item, String::new()));
    if bases.is_empty() {
        let label = if automatic {
            "YouTube directo"
        } else {
            "YouTube"
        };
        return direct().map_err(|e| format!("{label} · {e}"));
    }
    let result = try_servers(bases, |url| {
        let mut v = api_response(agent(), url, "info", id, 1, false)?;
        normalize_video(url, &mut v)?;
        if let Some(error) = v["error"].as_str() {
            return Err(error.to_owned());
        }
        expect_id(id, &v)?;
        let item = consume_media(v, true).map_err(|e| e.to_string())?;
        Ok((item, url.to_owned()))
    });
    if automatic {
        with_direct(result, direct)
    } else {
        result
    }
}

fn automatic(bases: &str, id: &str, metadata: bool) -> Reply {
    validate_automatic(bases, id)?;
    if bases.is_empty() {
        return watch(id).map_err(|e| format!("YouTube directo · {e}"));
    }
    resolve_video(bases, id, metadata, || watch(id))
}

fn resolve_video(bases: &str, id: &str, metadata: bool, direct: impl FnOnce() -> Reply) -> Reply {
    with_direct(providers(agent(), bases, "info", id, metadata), direct)
}
fn with_direct<T>(
    result: Result<T, String>,
    direct: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    result.or_else(|errors| {
        direct().map_err(|reason| {
            format!(
                "No se pudo reproducir el video. Invidious · {errors}\nYouTube directo · {}",
                reason.trim_start_matches("YouTube · ")
            )
        })
    })
}

#[test]
fn after_public_servers_fail() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let worker = std::thread::spawn(move || {
        for code in [503, 403, 403, 403, 200] {
            let (mut socket, _) = listener.accept().unwrap();
            let mut headers = Vec::new();
            let mut buf = [0; 1024];
            while !headers.ends_with(b"\r\n\r\n") {
                let n = socket.read(&mut buf).unwrap();
                assert!(n > 0);
                headers.extend_from_slice(&buf[..n]);
            }
            let body = r#"{"videoId":"abc","hlsUrl":"/live.m3u8"}"#;
            write!(
                socket,
                "HTTP/1.1 {code} Response\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    let first = resolve_video(&format!("{url},{url},{url}"), "abc",false, || {
        watch_data(r#"var ytInitialPlayerResponse = {"videoDetails":{"videoId":"abc"},"streamingData":{"formats":[{"url":"https://example.org/test.mp4"}]}};"#,"abc")
    })
    .unwrap();
    assert_eq!(first["tracks"][0]["url"], "https://example.org/test.mp4");
    let err = resolve_video(&url, "abc", false, || Err("UNPLAYABLE".into())).unwrap_err();
    assert!(err.contains("HTTP 403") && err.contains("UNPLAYABLE"));
    let good = resolve_video(&url, "abc", false, || panic!("unnecessary direct request")).unwrap();
    assert_eq!(good["instance"], url);
    worker.join().unwrap();
    assert!(automatic_video(&url, "abc").is_err());
}

#[test]
fn hybrid_routes() {
    let mut s: np_core::Settings = serde_json::from_str(r#"{"instance":""}"#).unwrap();
    for cmd in ["search", "feed", "channel"] {
        assert!(route(&s, cmd, "").is_empty());
    }
    assert_eq!(
        route(&s, "info", PUBLIC[2]),
        [PUBLIC[2], PUBLIC[0], PUBLIC[1]].join(",")
    );
    assert_eq!(
        route(&s, "info", "https://untrusted.invalid"),
        PUBLIC.join(",")
    );
    s.direct_experimental = true;
    assert!(route(&s, "info", "").is_empty());
    s.instance = "https://example.org".into();
    for cmd in ["search", "info", "channel"] {
        assert_eq!(route(&s, cmd, ""), s.instance)
    }
}

#[test]
fn card_metadata() {
    let items = videos(&json!({"videoRenderer":{
        "videoId":"one","shortBylineText":{"runs":[{"text":"Canal"}]},
        "lengthText":{"simpleText":"1:02"},
        "shortViewCountText":{"simpleText":"40 vistas"},
        "publishedTimeText":{"simpleText":"ayer"}
    }}));
    assert_eq!(items[0].author, "Canal");
    assert_eq!(items[0].duration, duration(&json!(62)));
    assert_eq!(items[0].detail, "40 vistas · ayer");
    assert_eq!(duration(&json!(3661)), "1:01:01");
    assert!(duration(&V::Null).is_empty());
}

#[test]
fn channel_links_from_both_sources() {
    let direct = videos(
        &json!({"videoRenderer":{"videoId":"v","ownerText":{"runs":[{"text":"Ruta","navigationEndpoint":{"browseEndpoint":{"browseId":"UC1"}}}]}}}),
    );
    assert_eq!(direct[0].channel_id, "UC1");
    let page=map_api("channel","UC1",&json!({"author":"Ruta","description":"Perfil","latestVideos":[{"videoId":"v","authorId":"UC1","title":"Lago"}]})).unwrap();
    let channel: ChannelInfo = serde_json::from_value(page).unwrap();
    assert_eq!(channel.description, "Perfil");
    assert_eq!(channel.videos[0].channel_id, "UC1");
}
#[test]
fn reply_continuation_is_a_single_encoded_query_param() {
    use std::io::Write;
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", l.local_addr().unwrap());
    let worker = thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut buf = [0; 2048];
        let n = s.read(&mut buf).unwrap();
        let line = String::from_utf8_lossy(&buf[..n]).to_lowercase();
        let body = r#"{"comments":[{"content":"ok"}],"continuation":"more"}"#;
        write!(
            s,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        )
        .unwrap();
        assert!(line.starts_with("get /api/v1/comments/id?continuation=a%2bb%26c "));
    });
    let result = replies(&base, "id", "a+b&c").unwrap();
    assert_eq!(result["continuation"], "more");
    worker.join().unwrap();
}

// Auditoría A2: per-request timeouts do not bound the whole merge. With two
// channels per round and up to three bases each, one dead instance per round
// could hold the loader for minutes.
#[test]
fn feed_obeys_an_overall_deadline() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let _hold = thread::spawn(move || {
        let mut held = Vec::new();
        for socket in listener.incoming().take(4).flatten() {
            held.push(socket);
        }
        // Hold the connections open past any reasonable budget.
        thread::sleep(Duration::from_secs(10));
        drop(held);
    });
    let pool = Pool::with_instance(url).unwrap();
    let started = std::time::Instant::now();
    let rows = pool.merged_feed_within("UC1\nUC2\n", Duration::from_millis(300));
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "feed merge exceeded its budget: {:?}",
        started.elapsed()
    );
    assert!(rows.unwrap_or_default().is_empty());
}

// Auditoría A3: unbounded profile strings reach the UI and SQLite.
#[test]
fn channel_fields_bounds_profile_text() {
    let long = "x".repeat(10_000);
    let info = channel_fields(
        "UC1",
        &json!({"channelMetadataRenderer":{"title":long.clone(),"description":long.clone()}}),
        Vec::new(),
    );
    assert_eq!(info.name.len(), 128);
    assert_eq!(info.description.len(), 4096);
}
#[test]
fn map_api_channel_profile_strings_are_bounded() {
    let long = "x".repeat(10_000);
    let v = json!({"author":long.clone(),"description":long.clone(),"latestVideos":[]});
    let row = map_api("channel", "UC1", &v).unwrap();
    assert_eq!(row["name"].as_str().unwrap().len(), 128);
    assert_eq!(row["description"].as_str().unwrap().len(), 4096);
}
#[test]
fn api_rows_bounds_retained_text_fields() {
    let long = "x".repeat(10_000);
    let list = json!([{
        "videoId":"v1","author":long.clone(),"authorId":long.clone(),
        "title":long.clone(),"publishedText":long.clone(),"lengthSeconds":"10",
        "videoThumbnails":[{"url":"https://ok.example/a.png"},{"url":"javascript:alert(1)"}]
    }]);
    let rows = api_rows(&list, 5).unwrap();
    assert_eq!(rows.as_array().unwrap().len(), 1);
    let row = &rows[0];
    assert_eq!(row["author"].as_str().unwrap().len(), 128);
    assert_eq!(row["channel_id"].as_str().unwrap().len(), 256);
    assert_eq!(row["title"].as_str().unwrap().len(), 300);
    assert_eq!(row["detail"].as_str().unwrap().len(), 160);
    assert_eq!(row["thumbnail"], "", "non-http thumbnail must be dropped");
}
#[test]
fn bound_value_truncates_retained_strings() {
    let mut text = json!("x".repeat(50_000));
    bound_value(&mut text, 4096);
    assert_eq!(text.as_str().unwrap().len(), 4096);
    let mut other = json!(42);
    bound_value(&mut other, 4096);
    assert_eq!(other, 42, "non-string fields pass through");
    let mut short = json!("ok");
    bound_value(&mut short, 4096);
    assert_eq!(short, "ok");
}

// Auditoría A4: an instance must answer with the video that was asked for.
#[test]
fn map_api_info_rejects_a_foreign_video_id() {
    let v = json!({"videoId":"other","title":"T","adaptiveFormats":[]});
    let err = map_api("info", "wanted", &v).unwrap_err();
    assert!(err.contains("no coincide"), "{err}");
}
#[test]
fn playback_item_rejects_a_foreign_video_id() {
    use std::io::Write;
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let worker = thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut buf = [0; 2048];
        let n = socket.read(&mut buf).unwrap();
        assert!(n > 0);
        let body = r#"{"videoId":"other","title":"T","formatStreams":[]}"#;
        write!(
            socket,
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });
    let err = playback_item(&base, "wanted", false).unwrap_err();
    assert!(err.contains("no coincide"), "{err}");
    worker.join().unwrap();
}

// Auditoría A5: track URLs must stay on the instance or YouTube's own CDN.
#[test]
fn track_urls_reject_private_and_link_local_hosts() {
    let base = "https://instance.example";
    let mut v = json!({
        "hlsUrl":"http://169.254.169.254/latest/meta-data",
        "adaptiveFormats":[
            {"url":"http://192.168.1.10/seg.ts"},
            {"url":"https://internal.corp/x"},
            {"url":"https://www.gstatic.com/x"},
            {"url":"/relative/seg.ts"},
            {"url":"https://rr4---sn.googlevideo.com/videoplayback?q=1"}
        ],
        "formatStreams":[]
    });
    normalize_video(base, &mut v).unwrap();
    assert!(v.get("hlsUrl").is_none(), "metadata host must be dropped");
    let formats = v["adaptiveFormats"].as_array().unwrap();
    assert!(formats[0].get("url").is_none(), "private host kept");
    assert!(formats[1].get("url").is_none(), "arbitrary host kept");
    assert!(formats[2].get("url").is_none(), "non-YouTube suffix kept");
    assert_eq!(
        formats[3]["url"], "https://instance.example/relative/seg.ts",
        "relative URL must resolve against the instance"
    );
    assert!(
        formats[4]["url"]
            .as_str()
            .unwrap()
            .starts_with("https://rr4---sn.googlevideo.com/"),
        "YouTube CDN host must be kept"
    );
}
#[test]
fn instance_requests_limit_redirects_to_two() {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let worker = thread::spawn(move || {
        for hop in 0..8 {
            let (mut socket, _) = match listener.accept() {
                Ok(s) => s,
                Err(_) => return,
            };
            let mut buf = [0; 2048];
            let n = socket.read(&mut buf).unwrap_or(0);
            let request = String::from_utf8_lossy(&buf[..n]).to_lowercase();
            let path = request
                .split_whitespace()
                .nth(1)
                .unwrap_or("/")
                .trim_start_matches('/')
                .parse::<u32>()
                .unwrap_or(0);
            let next = path + 1;
            let response = if next > 6 {
                "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".to_owned()
            } else {
                format!(
                    "HTTP/1.1 302 Found\r\nLocation: /{next}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
            };
            let _ = socket.write_all(response.as_bytes());
            let _ = socket.flush();
            let _ = hop;
        }
    });
    let err = agent().get(&format!("{url}/0")).call().unwrap_err();
    let text = err.to_string();
    assert!(
        text.to_lowercase().contains("redirect"),
        "redirect chain was not capped: {text}"
    );
    drop(worker);
}

// Auditoría A6: the WEB client must identify itself like player_request does
// for VISIONOS, or YouTube may answer as if the traffic were a bot.
#[test]
fn direct_request_carries_the_web_client_identity() {
    let body = json!({
        "context":{"client":{"clientName":"WEB","clientVersion":"2.20250620.01.00"}},
        "query":"hola"
    });
    let request = direct_request("search", &body).unwrap();
    assert_eq!(request.method(), "POST");
    let uri = request.uri().to_string();
    assert!(
        uri.ends_with("/youtubei/v1/search?prettyPrint=false"),
        "{uri}"
    );
    let headers = request.headers();
    assert_eq!(headers.get("X-Youtube-Client-Name").unwrap(), "1");
    assert_eq!(
        headers.get("X-Youtube-Client-Version").unwrap(),
        "2.20250620.01.00"
    );
    assert_eq!(headers.get("Content-Type").unwrap(), "application/json");
    assert!(headers.get("Origin").unwrap() == "https://www.youtube.com");
    let user_agent = headers.get("User-Agent").unwrap().to_str().unwrap();
    assert!(user_agent.contains("Mozilla/5.0"), "{user_agent}");
    let sent: V = serde_json::from_str(request.body()).unwrap();
    assert_eq!(sent["query"], "hola");
}
