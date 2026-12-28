// SPDX-License-Identifier: GPL-3.0-or-later
// Local-only offline fixtures for the Linux interactive benchmark.
use std::{
    fs,
    io::{Read, Write},
    net::TcpListener,
    sync::Arc,
    thread,
};
fn main() -> std::io::Result<()> {
    let server = TcpListener::bind("127.0.0.1:0")?;
    let base = format!("http://{}", server.local_addr()?);
    let cards:Vec<_>=(0..8).map(|i|format!(r#"{{"title":"Prueba {i}","author":"Banco local","videoId":"id{i}","lengthSeconds":3,"videoThumbnails":[{{}},{{"url":"{base}/card.jpg?img={i}"}}]}}"#)).collect();
    let search = format!("[{}]", cards.join(","));
    let info = format!(
        r#"{{"title":"Prueba 0","videoId":"id0","adaptiveFormats":[{{"url":"{base}/clip.mp4","resolution":"360p","type":"video/mp4; codecs=avc1"}},{{"url":"{base}/silent.m4a","type":"audio/mp4","audioTrack":{{"id":"es.or"}}}}]}}"#
    );
    let data = Arc::new([
        ("/api/v1/search", search.into_bytes()),
        ("/api/v1/videos/id0", info.into_bytes()),
        ("/clip.mp4", fs::read("clip.mp4")?),
        ("/silent.m4a", fs::read("silent.m4a")?),
        ("/card.jpg", fs::read("card.jpg")?),
    ]);
    fs::write(
        "settings.json",
        format!(
            r#"{{"instance":"{base}","height":360,"profile":"nano","textures_mib":4,"ahead_mib":8,"back_mib":2}}"#
        ),
    )?;
    for mut c in server.incoming().flatten() {
        let d = data.clone();
        thread::spawn(move || {
            let mut buf = [0; 4096];
            let n = c.read(&mut buf).unwrap_or(0);
            let request = String::from_utf8_lossy(&buf[..n]);
            let uri = request
                .split_whitespace()
                .nth(1)
                .unwrap_or("")
                .split('?')
                .next()
                .unwrap_or("");

            let Some((_, body)) = d.iter().find(|(k, _)| uri == *k) else {
                let _ = write!(c, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                return;
            };
            let offset = request
                .lines()
                .find_map(|s| {
                    s.strip_prefix("Range: bytes=")?
                        .split_once('-')?
                        .0
                        .parse::<usize>()
                        .ok()
                })
                .unwrap_or(0)
                .min(body.len());
            let status = if offset > 0 {
                format!(
                    "206 Partial Content\r\nContent-Range: bytes {}-{}/{}",
                    offset,
                    body.len() - 1,
                    body.len()
                )
            } else {
                "200 OK".into()
            };
            let _ = write!(
                c,
                "HTTP/1.1 {status}\r\nAccept-Ranges: bytes\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len() - offset
            );
            let _ = c.write_all(&body[offset..]);
        });
    }
    Ok(())
}
