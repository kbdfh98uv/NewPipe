use np_core::{AudioRole, Settings, Track};
use std::borrow::Cow;
pub fn select<'a>(t: &'a [Track], s: &Settings) -> Result<(&'a str, Option<&'a str>), String> {
    select_tracks(t, s).map(Selection::urls)
}

/// Borrow both tracks for the entire reload/open decision.
#[derive(Clone, Copy)]
pub struct Selection<'a> {
    primary: &'a Track,
    audio: Option<&'a Track>,
    role: AudioRole,
    #[cfg(feature = "mpv")]
    manual_audio: bool,
}
impl<'a> Selection<'a> {
    pub fn urls(self) -> (&'a str, Option<&'a str>) {
        (
            self.primary.url.as_ref(),
            self.audio.map(|a| a.url.as_ref()),
        )
    }
    pub fn primary(self) -> &'a Track {
        self.primary
    }
}

pub fn select_tracks<'a>(t: &'a [Track], s: &Settings) -> Result<Selection<'a>, String> {
    select_manual(t, s, None, None)
}

/// Filter borrowed candidates without duplicating track strings or changing
/// the original audio tags when the user explicitly chooses a dub.
pub fn select_manual<'a>(
    t: &'a [Track],
    s: &Settings,
    height: Option<u32>,
    audio_index: Option<usize>,
) -> Result<Selection<'a>, String> {
    let chosen = match audio_index {
        Some(i) => Some(
            t.get(i)
                .filter(|a| a.mime.starts_with("audio/"))
                .ok_or("Pista de audio no disponible")?,
        ),
        None => None,
    };
    choose(t.iter(), s, height, chosen)
}

/// Exclude the failing URL without copying the remaining descriptions or
/// silently falling back from confirmed original audio to an unknown dub.
pub fn select_alternative<'a>(
    t: &'a [Track],
    s: &Settings,
    failed: &str,
    below: Option<u32>,
) -> Option<Selection<'a>> {
    let candidates = t
        .iter()
        .filter(|v| v.url.as_ref() != failed && below.is_none_or(|h| v.height < h));
    let pair = choose(candidates, s, None, None).ok()?;
    if below.is_some() && pair.primary.height == 0 {
        return None;
    }
    if pair.role != AudioRole::Original && t.iter().any(|v| v.role == AudioRole::Original) {
        return None;
    }
    Some(pair)
}

fn choose<'a>(
    mut tracks: impl Iterator<Item = &'a Track> + Clone,
    s: &Settings,
    height: Option<u32>,
    chosen: Option<&'a Track>,
) -> Result<Selection<'a>, String> {
    let muxed =
        |v: &Track| v.mime.contains("mp4a") || v.mime.contains("opus") || v.mime.contains("vorbis");
    let visible = |v: &Track| height.is_none_or(|h| v.height == h);
    let (role, audio) = if let Some(a) = chosen {
        (a.role, Some(a))
    } else {
        // Determine eligibility and bitrate in one pass. A visible original
        // video also rules out an untagged audio track seen earlier.
        let mut role = AudioRole::Unknown;
        let mut best: Option<&Track> = None;
        for track in tracks.clone() {
            if track.role == AudioRole::Alternate {
                continue;
            }
            let is_audio = track.mime.starts_with("audio/");
            if role != AudioRole::Original
                && track.role == AudioRole::Original
                && (is_audio || visible(track))
            {
                role = AudioRole::Original;
                best = None;
            }
            // Keep max_by_key's last-wins rule for equal bitrates.
            if is_audio && track.role == role && best.is_none_or(|a| track.bitrate >= a.bitrate) {
                best = Some(track);
            }
        }
        (role, best)
    };
    let original = role == AudioRole::Original;
    if s.audio_only
        && let Some(a) = audio
    {
        return Ok(Selection {
            primary: a,
            audio: None,
            role,
            #[cfg(feature = "mpv")]
            manual_audio: chosen.is_some(),
        });
    }
    let has = |c: &str| s.hardware.iter().any(|x| x == c);
    let (av1_hw, h264_hw, vp9_hw) = (has("av1"), has("h264"), has("vp9"));
    let nano = s.nano();
    let prefer_vp9 = s.codec == "vp9";
    let accept_video_only = audio.is_some() || !original;
    let video = tracks
        .clone()
        .filter(|x| {
            visible(x) && x.height > 0 && x.height <= s.height && x.role != AudioRole::Alternate
        })
        .filter(|x| {
            let accept_muxed = chosen.is_none() && x.role == role;
            // Skip MIME scans when the presence of audio cannot change eligibility.
            if accept_muxed == accept_video_only {
                accept_muxed
            } else {
                muxed(x) == accept_muxed
            }
        })
        .max_by_key(|x| {
            let m = &x.mime;
            let av = av1_hw && (m.contains("av01") || m.contains("av1"));
            let h = m.contains("avc") || m.contains("h264");
            let vp = m.contains("vp9") || m.contains("vp09");
            (
                // If separate audio is missing, prefer a playable combined
                // stream over a higher-ranked but silent adaptive video.
                audio.is_some() || muxed(x),
                !nano || x.fps <= 30,
                av,
                h && h264_hw || vp && vp9_hw,
                h || vp,
                if prefer_vp9 { vp } else { h },
                x.height,
                x.bitrate,
            )
        });
    if let Some(v) = video {
        return Ok(Selection {
            primary: v,
            role,
            audio: if muxed(v) { None } else { audio },
            #[cfg(feature = "mpv")]
            manual_audio: chosen.is_some(),
        });
    }
    if !original
        && chosen.is_none()
        && let Some(x) = tracks.find(|x| x.mime.starts_with("application/") && visible(x))
    {
        return Ok(Selection {
            primary: x,
            audio: None,
            role: x.role,
            #[cfg(feature = "mpv")]
            manual_audio: false,
        });
    }
    Err(format!(
        "Sin pista compatible con {}p. Probá otra calidad en Ajustes o activá Solo audio.",
        s.height
    ))
}
#[cfg(feature = "mpv")]
const YOUTUBE_CDN_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";

#[cfg(feature = "mpv")]
fn is_youtube_cdn(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return false;
    };
    if !matches!(scheme, "http" | "https") {
        return false;
    }
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority
        .rsplit('@')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("");
    host.eq_ignore_ascii_case("googlevideo.com")
        || host
            .as_bytes()
            .last_chunk::<16>()
            .is_some_and(|tail| tail.eq_ignore_ascii_case(b".googlevideo.com"))
}

/// HTTP headers expected by YouTube's Google Video CDN.
#[cfg(feature = "mpv")]
fn stream_network_options<'a>(url: &str) -> [(&'static str, Cow<'a, str>); 3] {
    if !is_youtube_cdn(url) {
        return [
            ("user-agent", "".into()),
            ("referrer", "".into()),
            ("http-header-fields", "".into()),
        ];
    }
    [
        ("user-agent", YOUTUBE_CDN_USER_AGENT.into()),
        ("referrer", "https://www.youtube.com/".into()),
        (
            "http-header-fields",
            "Origin: https://www.youtube.com".into(),
        ),
    ]
}

#[cfg(feature = "mpv")]
fn same_network_policy(current: &str, next: &str) -> bool {
    is_youtube_cdn(current) == is_youtube_cdn(next)
}

#[cfg(feature = "mpv")]
#[test]
fn player_reuse_requires_matching_network_policy() {
    assert!(same_network_policy(
        "https://rr1.googlevideo.com/videoplayback",
        "https://rr2.googlevideo.com/videoplayback"
    ));
    assert!(same_network_policy(
        "https://invidious.example/api/v1/videos/a",
        "https://cdn.example/video.mp4"
    ));
    assert!(!same_network_policy(
        "https://rr1.googlevideo.com/videoplayback",
        "https://invidious.example/api/v1/videos/a"
    ));
}

pub fn options(s: &Settings) -> Vec<(&'static str, String)> {
    playback_options(s)
        .into_iter()
        .map(|(k, v)| (k, v.into_owned()))
        .collect()
}

fn demux_limits(s: &Settings) -> (String, String) {
    let ahead = s.ahead_mib.clamp(s.min_ahead(), 24);
    if s.nano() && s.audio_only {
        // Audio playback in Nano keeps over a minute of typical 128 kbit/s
        // audio available within a 2 MiB ceiling. Leave other profiles alone.
        ("2MiB".into(), format!("{}MiB", s.back_mib.min(1)))
    } else if s.nano() && s.back_mib <= 1 {
        // The Nano preset asks for 128 KiB of back-cache: on the N100 each
        // demuxer (video + audio) allocated a full MiB for it, ~1.8 MB that
        // measurably pushed YouTube playback past the 100 MB budget.
        // Explicit larger values from a saved profile stay honoured.
        (format!("{ahead}MiB"), "128KiB".into())
    } else {
        (format!("{ahead}MiB"), format!("{}MiB", s.back_mib.min(8)))
    }
}

// Player reuse must preserve the software decoder policy. Crossing 480p in
// the standard profile switches between a thread limit and mpv auto mode.
fn decoder_limit(s: &Settings) -> Option<u8> {
    if s.audio_only {
        None
    } else if s.nano() && s.height <= 360 {
        Some(1)
    } else if s.nano() || s.height <= 480 {
        Some(2)
    } else {
        None
    }
}

// The native path borrows literals and audio URLs through mpv_initialize.
fn playback_options<'a>(s: &Settings) -> Vec<(&'static str, Cow<'a, str>)> {
    let nano = s.nano();
    let (ahead, back) = demux_limits(s);
    // Software H.264 up to 480p costs about 3% of one core on a low-end iGPU
    // but frees ~16 MiB of private memory, ~33 MiB of GPU shared memory and
    // the whole video-decode engine (~3.7% GPU) that the d3d11va surface pool
    // needs. Above 480p, or for VP9/AV1, the CPU cost outgrows that saving and
    // the hardware decoder stays in charge. Measured on Intel N100, 480p30.
    let hwdec = if !s.audio_only && s.height <= 480 && s.codec == "h264" {
        "no"
    } else {
        "auto-safe"
    };
    let mut opts: Vec<(&'static str, Cow<'a, str>)> = Vec::with_capacity(32);
    opts.extend([
        ("hwdec", Cow::Borrowed(hwdec)),
        ("cache", "yes".into()),
        ("cache-pause", "yes".into()),
        ("cache-pause-initial", "yes".into()),
        ("cache-pause-wait", if nano { "3" } else { "2" }.into()),
        (
            "demuxer-readahead-secs",
            if nano { "6" } else { "12" }.into(),
        ),
        ("framedrop", if nano { "decoder" } else { "vo" }.into()),
        ("idle", "yes".into()),
        (
            "force-window",
            if s.audio_only { "no" } else { "yes" }.into(),
        ),
        ("demuxer-max-bytes", ahead.into()),
        ("demuxer-max-back-bytes", back.into()),
        ("vid", if s.audio_only { "no" } else { "auto" }.into()),
        ("ytdl", "no".into()),
        ("load-scripts", "no".into()),
        // Give slow TCP/TLS handshakes and brief route changes time to recover.
        ("network-timeout", "30".into()),
        (
            "stream-lavf-o",
            // Quote the comma inside the HTTP status list for mpv's option parser.
            concat!(
                "reconnect=1,reconnect_streamed=1,reconnect_on_network_error=1,",
                "reconnect_on_http_error=\"429,5xx\",reconnect_delay_max=5,",
                "reconnect_max_retries=5,reconnect_delay_total_max=30"
            )
            .into(),
        ),
        ("input-default-bindings", "yes".into()),
        ("input-vo-keyboard", "yes".into()),
    ]);
    if nano {
        // Keep mpv's documented default-sized socket/demuxer handoff buffer.
        opts.push(("stream-buffer-size", "128KiB".into()));
    }
    if nano && !s.audio_only {
        // Keep the hardware surface pool and presentation queue bounded even
        // when a Nano user manually selects a resolution above the preset.
        opts.push(("hwdec-extra-frames", "2".into()));
        opts.push(("swapchain-depth", "1".into()));
    }
    if let Some(limit) = decoder_limit(s) {
        let dual = limit > 1 && std::thread::available_parallelism().is_ok_and(|n| n.get() > 1);
        opts.push(("vd-lavc-threads", if dual { "2" } else { "1" }.into()));
    }
    opts
}
/// Compares against the last saved position, not the previous frame.
pub fn progress_due(saved: f64, position: f64) -> bool {
    (position - saved).abs() >= 5.
}
#[cfg(feature = "mpv")]
#[test]
fn youtube_cdn_headers_are_scoped() {
    let headers = stream_network_options("https://rr1---sn-a5mekn6l.googlevideo.com/videoplayback");
    assert_eq!(headers.len(), 3);
    assert!(
        headers
            .iter()
            .any(|(key, value)| { *key == "user-agent" && value.contains("Safari/605.1.15") })
    );
    assert!(
        headers
            .iter()
            .any(|(key, value)| { *key == "referrer" && value == "https://www.youtube.com/" })
    );
    assert!(
        include_str!("../../../extractors/youtube.js").contains(YOUTUBE_CDN_USER_AGENT),
        "mpv and the InnerTube extractor must use the same VISIONOS user-agent"
    );
    assert!(is_youtube_cdn(
        "https://RR1.GOOGLEVIDEO.COM:443/videoplayback"
    ));
    assert!(
        stream_network_options("https://invidious.example/api/v1/videos/abc")
            .iter()
            .all(|(_, value)| value.is_empty())
    );
    assert!(!is_youtube_cdn(
        "https://googlevideo.com.attacker.example/video"
    ));
    assert!(!is_youtube_cdn("file:///tmp/video.mp4"));
}
#[test]
fn progress_accumulates_between_frames() {
    let mut saved = 0.;
    let mut writes = 0;
    for frame in 1..=20 {
        let position = f64::from(frame) * 0.5;
        if progress_due(saved, position) {
            saved = position;
            writes += 1;
        }
    }
    assert_eq!((writes, saved), (2, 10.));
}
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Ended,
    Closed,
    Failed(i32),
}
/// `mpv_end_file_reason` from mpv/client.h. STOP and REDIRECT are not final.
pub fn end_file(reason: i32, error: i32) -> Option<Outcome> {
    match reason {
        0 => Some(Outcome::Ended),
        3 => Some(Outcome::Closed),
        4 => Some(Outcome::Failed(error)),
        _ => None,
    }
}
#[test]
fn quit_is_not_end_of_file() {
    assert_eq!(end_file(0, 0), Some(Outcome::Ended));
    assert_eq!(end_file(3, 0), Some(Outcome::Closed));
    assert_eq!(end_file(4, -13), Some(Outcome::Failed(-13)));
    assert_eq!(end_file(2, 0), None);
    assert_eq!(end_file(5, 0), None);
}
/// A position counts only when it belongs to the requested file. While mpv
/// loads there is none, which is not the same as zero.
pub fn position_of(path: Option<&str>, url: &str, time_pos: Option<f64>) -> Option<f64> {
    if path != Some(url) {
        return None;
    }
    time_pos.filter(|v| v.is_finite() && *v >= 0.)
}
#[test]
fn nano_audio_limits() {
    let mut s = Settings::default();
    s.preset("nano");
    s.audio_only = true;
    let opts = options(&s);
    for (key, value) in [
        ("demuxer-max-bytes", "2MiB"),
        ("demuxer-max-back-bytes", "1MiB"),
        ("vid", "no"),
        ("force-window", "no"),
    ] {
        assert!(opts.contains(&(key, value.into())));
    }
    assert!(!opts.iter().any(|(k, _)| *k == "vd-lavc-threads"));
}
#[test]
fn loading_has_no_position() {
    for invalid in [f64::NAN, f64::INFINITY, -1.] {
        assert_eq!(position_of(Some("a"), "a", Some(invalid)), None);
    }
    assert_eq!(position_of(Some("a"), "a", Some(12.5)), Some(12.5));
    assert_eq!(position_of(Some("a"), "a", None), None);
    assert_eq!(position_of(None, "a", Some(12.5)), None);
    assert_eq!(position_of(Some("old"), "a", Some(12.5)), None);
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
        fps: 0,
        bitrate: 1,
        label: String::new(),
        role: Default::default(),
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
    assert!(options(&s).contains(&("demuxer-max-bytes", "16MiB".into())));
    assert!(options(&s).contains(&("vid", "no".into())));
}
pub fn detect() -> Vec<String> {
    #[cfg(not(target_os = "linux"))]
    {
        Vec::new()
    }
    #[cfg(target_os = "linux")]
    {
        let mut found = vec![];
        #[cfg(target_os = "linux")]
        if let Ok(out) = std::process::Command::new("vainfo").output() {
            for line in String::from_utf8_lossy(&out.stdout)
                .lines()
                .filter(|l| l.contains("VAEntrypointVLD"))
            {
                for (profile, name) in [
                    ("VAProfileAV1", "av1"),
                    ("VAProfileVP9", "vp9"),
                    ("VAProfileH264", "h264"),
                ] {
                    if line.contains(profile) {
                        found.push(name.to_owned())
                    }
                }
            }
        }
        found.sort();
        found.dedup();
        found
    }
}
#[derive(Default)]
pub struct Retry {
    pub attempt: u8,
    pub position: f64,
}
impl Retry {
    pub fn delay(&mut self, code: i32) -> Option<std::time::Duration> {
        if self.attempt >= 3 || !matches!(code, -13 | -18 | -20) {
            return None;
        }
        let d = 1 << self.attempt;
        self.attempt += 1;
        Some(std::time::Duration::from_secs(d))
    }
}
#[test]
fn caps() {
    let mut s = Settings {
        height: 720,
        ..Default::default()
    };
    let t = ["av01", "vp9"].map(|m| Track {
        mime: m.into(),
        url: m.into(),
        height: 720,
        fps: 0,
        bitrate: 1,
        label: String::new(),
        role: Default::default(),
    });
    assert_eq!(select(&t, &s).unwrap().0, "vp9");
    s.hardware.push("av1".into());
    assert_eq!(select(&t, &s).unwrap().0, "av01");
    s.height = 480;
    assert!(select(&t, &s).is_err());
    let mut r = Retry::default();
    assert_eq!((0..5).filter_map(|_| r.delay(-13)).count(), 3);
}

#[test]
fn original_beats_dub_and_combined_video() {
    let track = |url: &str, mime: &str, height, bitrate, role| Track {
        url: url.into(),
        mime: mime.into(),
        height,
        fps: 0,
        bitrate,
        label: String::new(),
        role,
    };
    let t = [
        track("dub", "audio/mp4", 0, 256000, AudioRole::Alternate),
        track("original", "audio/webm", 0, 64000, AudioRole::Original),
        track(
            "combined",
            "video/mp4; avc1,mp4a",
            720,
            200000,
            AudioRole::Unknown,
        ),
        track("video", "video/mp4; avc1", 480, 160000, AudioRole::Unknown),
    ];
    let mut s = Settings::default();
    assert_eq!(select(&t, &s).unwrap(), ("video", Some("original")));
    let manual = select_manual(&t, &s, None, Some(0)).unwrap();
    assert_eq!(manual.urls(), ("video", Some("dub")));
    assert_eq!(manual.role, AudioRole::Alternate);
    #[cfg(feature = "mpv")]
    assert!(manual.manual_audio);
    assert_eq!(select(&t, &s).unwrap(), ("video", Some("original")));
    s.audio_only = true;
    assert_eq!(
        select_manual(&t, &s, None, Some(0)).unwrap().urls(),
        ("dub", None)
    );
    assert_eq!(select(&t, &s).unwrap(), ("original", None));
    assert!(select(&t[..1], &s).is_err());
}
#[test]
fn combined_video_wins_when_no_separate_audio_is_available() {
    let track = |url: &str, mime: &str, height| Track {
        url: url.into(),
        mime: mime.into(),
        height,
        bitrate: 1,
        fps: 30,
        label: String::new(),
        role: AudioRole::Unknown,
    };
    let tracks = [
        track("silent", "video/mp4; codecs=avc1", 480),
        track("combined", "video/mp4; codecs=avc1,mp4a", 360),
        track("audio", "audio/webm; codecs=opus", 0),
    ];
    let settings = Settings::default();
    assert_eq!(select(&tracks[..2], &settings).unwrap(), ("combined", None));
    assert_eq!(
        select(&tracks, &settings).unwrap(),
        ("silent", Some("audio"))
    );
}
#[cfg(feature = "mpv")]
#[test]
fn nano_limits_survive_player_options() {
    let mut s = Settings::default();
    s.preset("nano");
    let opts = options(&s);
    for (key, value) in [
        ("demuxer-max-bytes", "1MiB"),
        ("demuxer-max-back-bytes", "128KiB"),
        ("cache-pause-wait", "3"),
        ("stream-buffer-size", "128KiB"),
        ("hwdec-extra-frames", "2"),
        ("vd-lavc-threads", "1"),
    ] {
        assert_eq!(
            opts.iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| v.as_str()),
            Some(value),
            "{key}"
        );
    }
    // Saved profiles from before the 1 MiB Nano ceiling may ask for more;
    // explicit values above the floor are still honoured.
    s.ahead_mib = 2;
    assert!(options(&s).contains(&("demuxer-max-bytes", "2MiB".into())));
}

#[cfg(feature = "mpv")]
#[test]
fn small_h264_skips_the_hw_decoder() {
    let mut s = Settings::default();
    s.preset("nano");
    s.height = 480;
    assert!(options(&s).contains(&("hwdec", "no".into())));
    // Taller video needs the hardware decoder again.
    s.height = 720;
    assert!(options(&s).contains(&("hwdec", "auto-safe".into())));
    // VP9/AV1 software decode costs far more than H.264 at the same height.
    s.height = 480;
    s.codec = "vp9".into();
    assert!(options(&s).contains(&("hwdec", "auto-safe".into())));
    // Audio-only playback never decodes video; keep the default request.
    s.codec = "h264".into();
    s.audio_only = true;
    assert!(options(&s).contains(&("hwdec", "auto-safe".into())));
}

#[test]
fn nano_prefers_lower_frame_rate_without_excluding_available_video() {
    let mut s = Settings::default();
    s.preset("nano");
    let tracks = [30, 60].map(|fps| Track {
        url: fps.to_string().into(),
        mime: "video/mp4; avc1".into(),
        height: 360,
        fps,
        bitrate: fps.into(),
        role: AudioRole::Unknown,
        label: String::new(),
    });
    assert_eq!(select(&tracks, &s).unwrap().0, "30");
    assert_eq!(select(&tracks[1..], &s).unwrap().0, "60");
    assert_eq!(select(&tracks, &Settings::default()).unwrap().0, "60");
}

#[test]
fn nano_keeps_explicit_cache_and_bounds_full_hd_surfaces() {
    let mut s = Settings::default();
    s.preset("nano");
    s.ahead_mib = 12;
    s.back_mib = 6;
    s.height = 1080;
    let opts = options(&s);
    assert!(opts.contains(&("demuxer-max-bytes", "12MiB".into())));
    assert!(opts.contains(&("demuxer-max-back-bytes", "6MiB".into())));
    assert!(opts.contains(&("hwdec-extra-frames", "2".into())));
    assert!(opts.contains(&("swapchain-depth", "1".into())));
}
