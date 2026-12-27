use std::{
    io::{Read, Write},
    net::TcpListener,
};
fn server(status: u16, body: &'static str) -> String {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut b = [0; 2048];
        s.read_exact(&mut b[..1]).unwrap();
        let _ = s.read(&mut b);
        write!(
            s,
            "HTTP/1.1 {status} Response\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .unwrap();
    });
    format!("http://{addr}")
}
fn query(base: String, cmd: &str) -> serde_json::Value {
    np_extractor::Pool::with_instance(base)
        .unwrap()
        .submit(cmd.into(), "example".into())
        .unwrap()
        .recv()
        .unwrap()
        .unwrap()
}
#[test]
fn retry_instance() {
    for code in [429, 500] {
        let bad = server(code, "{}");
        let good = server(200, r#"[{"videoId":"id","title":"Example"}]"#);
        assert_eq!(query(format!("{bad},{good}"), "search:2")[0]["id"], "id");
    }
}
#[test]
fn peer() {
    let u = server(
        200,
        r#"{"name":"test","files":[{"fileUrl":"https://example.org/test","resolution":{"id":480}}],"streamingPlaylists":[{"playlistUrl":"https://example.org/hls"}]}"#,
    );
    assert_eq!(
        query(format!("pt+{u}"), "info")["tracks"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}
#[test]
fn invalid_js() {
    let p = std::env::temp_dir().join(format!("np-script-{}.js", std::process::id()));
    for src in [
        "function {",
        "globalThis.apiVersion=1;function payload(){return '[]'}",
        "globalThis.apiVersion=2;function payload(){return '{}'}",
    ] {
        std::fs::write(&p, src).unwrap();
        assert!(np_extractor::script("payload", &p, "info", "sample").is_err())
    }
    std::fs::remove_file(p).unwrap();
}
#[test]
fn default_playback_diagnostics() {
    use np_extractor::{MediaError, info};
    use serde_json::json;
    assert_eq!(
        info(&json!({"videoDetails":{"videoId":"id"}})).unwrap_err(),
        MediaError::Missing
    );
    assert!(
        matches!(info(&json!({"videoDetails":{"videoId":"id"},"playabilityStatus":{"status":"LOGIN_REQUIRED","reason":"Acceso"}})),Err(MediaError::Unavailable(s)) if s.contains("Acceso"))
    );
}
#[test]
fn alternate_video() {
    let bad = server(200, r#"{"videoId":"example","formatStreams":[]}"#);
    let good = server(
        200,
        r#"{"videoId":"example","title":"demo","formatStreams":[{"url":"/video.mp4","qualityLabel":"720p60","type":"video/mp4"}],"hlsUrl":"/index.m3u8"}"#,
    );
    let v = query(format!("{bad},{good}"), "info");
    assert_eq!(v["tracks"][0]["url"], format!("{good}/video.mp4"));
    assert_eq!(v["tracks"][0]["height"], 720);
    assert_eq!(v["tracks"][1]["url"], format!("{good}/index.m3u8"));
}
