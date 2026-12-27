use np_core::{ChannelInfo, StreamInfo, Track};
use serde_json::{Value as V, json};
use std::{
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

fn string(v: &V) -> String {
    v.as_str().unwrap_or_default().into()
}
fn title(v: &V) -> String {
    if let Some(s) = v["simpleText"].as_str() {
        return s.into();
    }
    v["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| r["text"].as_str())
        .collect()
}
fn thumb(v: &V) -> String {
    v["thumbnail"]["thumbnails"]
        .as_array()
        .and_then(|a| a.last())
        .map(|t| string(&t["url"]))
        .unwrap_or_default()
}
pub fn videos(v: &V) -> Vec<StreamInfo> {
    fn visit(v: &V, out: &mut Vec<StreamInfo>) {
        if out.len() >= 60 {
            return;
        }
        match v {
            V::Array(a) => {
                for item in a {
                    visit(item, out)
                }
            }
            V::Object(m) => {
                if let Some(r) = m
                    .get("videoRenderer")
                    .or_else(|| m.get("gridVideoRenderer"))
                {
                    if let Some(id) = r["videoId"].as_str() {
                        out.push(StreamInfo {
                            id: id.into(),
                            title: title(&r["title"]),
                            thumbnail: thumb(r),
                            tracks: vec![],
                        })
                    }
                } else {
                    for child in m.values() {
                        visit(child, out)
                    }
                }
            }
            _ => (),
        }
    }
    let mut out = vec![];
    visit(v, &mut out);
    out
}
pub fn info(v: &V) -> Result<StreamInfo, String> {
    let d = &v["videoDetails"];
    let id = d["videoId"]
        .as_str()
        .ok_or_else(|| format!("Vídeo no disponible: {}", v["playabilityStatus"]["reason"]))?;
    let data = &v["streamingData"];
    let mut tracks = vec![];
    for k in ["formats", "adaptiveFormats"] {
        for t in data[k].as_array().into_iter().flatten() {
            if let Some(url) = t["url"].as_str().filter(|s| s.starts_with("https://")) {
                tracks.push(Track {
                    url: url.into(),
                    mime: string(&t["mimeType"]),
                    height: t["height"]
                        .as_u64()
                        .and_then(|h| h.try_into().ok())
                        .unwrap_or_default(),
                    bitrate: t["bitrate"].as_u64().unwrap_or_default(),
                })
            }
        }
    }
    for (key, mime) in [
        ("hlsManifestUrl", "application/vnd.apple.mpegurl"),
        ("dashManifestUrl", "application/dash+xml"),
    ] {
        if let Some(url) = data[key].as_str().filter(|s| s.starts_with("https://")) {
            tracks.push(Track {
                url: url.into(),
                mime: mime.into(),
                height: 0,
                bitrate: 0,
            })
        }
    }
    Ok(StreamInfo {
        id: id.into(),
        title: string(&d["title"]),
        thumbnail: thumb(d),
        tracks,
    })
}
pub fn channel(id: &str, v: &V) -> ChannelInfo {
    ChannelInfo {
        id: id.into(),
        name: string(&v["metadata"]["channelMetadataRenderer"]["title"]),
        videos: videos(&v["contents"]),
    }
}
fn request(agent: &ureq::Agent, cmd: &str, arg: &str) -> Result<V, String> {
    let (endpoint, mut body) = match cmd {
        "search" => ("search", json!({"query":arg})),
        "info" => ("player", json!({"videoId":arg})),
        "channel" => (
            "browse",
            json!({"browseId":arg,"params":"EgZ2aWRlb3PyBgQKAjoA"}),
        ),
        _ => return Err("Usa search TEXTO | info VIDEO_ID | channel UC_ID".into()),
    };
    body["context"] =
        json!({"client":{"clientName":"WEB","clientVersion":"2.20250620.01.00","hl":"es"}});
    let mut response = agent
        .post(format!(
            "https://www.youtube.com/youtubei/v1/{endpoint}?prettyPrint=false"
        ))
        .send_json(body)
        .map_err(|e| e.to_string())?;
    let v: V = response
        .body_mut()
        .with_config()
        .limit(8 * 1024 * 1024)
        .read_json()
        .map_err(|e| e.to_string())?;
    if cmd != "info" && v["contents"].is_null() {
        return Err("Respuesta sin contenido compatible".into());
    }
    Ok(match cmd {
        "info" => json!(info(&v)?),
        "search" => json!(videos(&v["contents"])),
        _ => json!(channel(arg, &v)),
    })
}
type Reply = Result<V, String>;
type Job = (String, String, mpsc::Sender<Reply>);
pub struct Pool(mpsc::SyncSender<Job>);
impl Pool {
    pub fn new() -> std::io::Result<Self> {
        let (tx, rx) = mpsc::sync_channel::<Job>(8);
        let rx = Arc::new(Mutex::new(rx));
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(12)))
            .build()
            .into();
        for _ in 0..2 {
            let rx = rx.clone();
            let agent = agent.clone();
            thread::Builder::new().spawn(move || {
                loop {
                    let job = match rx.lock() {
                        Ok(q) => q.recv(),
                        Err(_) => break,
                    };
                    let Ok((cmd, arg, reply)) = job else { break };
                    let _ = reply.send(request(&agent, &cmd, &arg));
                }
            })?;
        }
        Ok(Self(tx))
    }
    pub fn submit(&self, cmd: String, arg: String) -> Result<mpsc::Receiver<Reply>, String> {
        let (tx, rx) = mpsc::channel();
        self.0.try_send((cmd, arg, tx)).map_err(|e| e.to_string())?;
        Ok(rx)
    }
}
