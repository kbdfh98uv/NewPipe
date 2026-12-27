use np_core::{Settings, Track};
pub fn select<'a>(t: &'a [Track], s: &Settings) -> Result<(&'a str, Option<&'a str>), String> {
    let audio = t
        .iter()
        .filter(|x| x.mime.starts_with("audio/"))
        .max_by_key(|x| x.bitrate)
        .map(|x| x.url.as_str());
    if s.audio_only
        && let Some(a) = audio
    {
        return Ok((a, None));
    }
    let video = t
        .iter()
        .filter(|x| x.height > 0 && x.height <= s.height)
        .max_by_key(|x| {
            let m = &x.mime;
            let h = m.contains("avc") || m.contains("h264");
            let vp = m.contains("vp9") || m.contains("vp09");
            (
                h || vp,
                if s.codec == "vp9" { vp } else { h },
                x.height,
                x.bitrate,
            )
        });
    if let Some(v) = video {
        return Ok((
            &v.url,
            if v.mime.contains("mp4a") || v.mime.contains("opus") {
                None
            } else {
                audio
            },
        ));
    }
    t.iter()
        .find(|x| x.mime.starts_with("application/"))
        .map(|x| (x.url.as_str(), None))
        .ok_or("Sin pista compatible con el límite".into())
}
pub fn options(s: &Settings) -> Vec<(&'static str, String)> {
    vec![
        ("hwdec", "auto-safe".into()),
        ("cache", "yes".into()),
        ("idle", "yes".into()),
        (
            "force-window",
            if s.audio_only { "no" } else { "yes" }.into(),
        ),
        (
            "demuxer-max-bytes",
            format!("{}MiB", s.ahead_mib.clamp(16, 24)),
        ),
        (
            "demuxer-max-back-bytes",
            format!("{}MiB", s.back_mib.min(8)),
        ),
        ("vid", if s.audio_only { "no" } else { "auto" }.into()),
        ("ytdl", "no".into()),
        ("load-scripts", "no".into()),
        ("network-timeout", "10".into()),
        ("input-default-bindings", "yes".into()),
        ("input-vo-keyboard", "yes".into()),
    ]
}
#[cfg(feature = "mpv")]
mod native;
#[cfg(feature = "mpv")]
pub use native::Player;
#[test]
fn preferences() {
    let mut s = Settings::default();
    let track = |m: &str, h| Track {
        mime: m.into(),
        url: m.into(),
        height: h,
        bitrate: 1,
    };
    let t = [
        track("av01", 720),
        track("vp9", 480),
        track("avc", 1080),
        track("audio/mp4", 0),
    ];
    assert_eq!(select(&t, &s).unwrap(), ("vp9", Some("audio/mp4")));
    s.audio_only = true;
    assert_eq!(select(&t, &s).unwrap().0, "audio/mp4");
    assert!(options(&s).contains(&("demuxer-max-bytes", "20MiB".into())));
    assert!(options(&s).contains(&("vid", "no".into())));
}
