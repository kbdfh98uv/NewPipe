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
fn payload(path: &std::path::Path, cmd: &str, arg: &str) -> Result<V, String> {
    use rquickjs::{Context, Function, Runtime};
    let source = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            include_str!("../../../extractors/youtube.js").to_owned()
        }
        Err(e) => return Err(e.to_string()),
    };
    let rt = Runtime::new().map_err(|e| e.to_string())?;
    rt.set_memory_limit(4 * 1024 * 1024);
    let start = std::time::Instant::now();
    rt.set_interrupt_handler(Some(Box::new(move || {
        start.elapsed() > Duration::from_millis(200)
    })));
    let context = Context::full(&rt).map_err(|e| e.to_string())?;
    let data = context
        .with(|ctx| -> rquickjs::Result<String> {
            ctx.eval::<(), _>(source)?;
            let f: Function = ctx.globals().get("payload")?;
            f.call((cmd, arg))
        })
        .map_err(|e| format!("youtube.js: {e}"))?;
    serde_json::from_str(&data).map_err(|e| e.to_string())
}

#[test]
fn reload() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("np-js-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("youtube.js");
    assert_eq!(payload(&path, "search", "test")?["query"], "test");
    std::fs::write(&path, "function payload(){return JSON.stringify({rev:2})}").unwrap();
    assert_eq!(payload(&path, "search", "test")?["rev"], 2);
    std::fs::write(&path, "throw Error()").unwrap();
    assert!(payload(&path, "search", "test").is_err());
    std::fs::remove_file(path).unwrap();
    std::fs::remove_dir(dir).unwrap();
    Ok(())
}
fn request(agent: &ureq::Agent, cmd: &str, arg: &str) -> Result<V, String> {
    let endpoint = match cmd {
        "search" => "search",
        "info" => "player",
        "channel" => "browse",
        _ => return Err("Comando desconocido".into()),
    };
    let path = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .with_file_name("extractors")
        .join("youtube.js");
    let body = payload(&path, cmd, arg)?;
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
