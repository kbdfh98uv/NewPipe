#[cfg(feature = "mpv")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use np_core::{Settings, Track};
    let url = std::env::args().nth(1).ok_or("URL")?;
    let audio = std::env::args().nth(2);
    let second = std::env::args().nth(3);
    let mut settings = Settings::default();
    if std::env::var_os("NP_STRESS_NANO").is_some() {
        settings.preset("nano");
        settings.configure_allocator();
    }
    if let Ok(profile) = std::env::var("NP_BENCH_PROFILE") {
        settings.preset(&profile);
        settings.configure_allocator();
    }
    let height = std::env::var("NP_HEIGHT")
        .ok()
        .and_then(|n| n.parse::<u32>().ok())
        .unwrap_or(360);
    settings.height = height;
    let hold = std::env::var("NP_HOLD")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0)
        .min(600);
    let mut db = np_db::Db::open("stress.db".as_ref())?;
    let reuse = std::env::var_os("NP_STRESS_REUSE").is_some();
    let mut player: Option<np_player::Player> = None;
    let mut private = Vec::new();
    let cycles = std::env::var("NP_CYCLES")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(30)
        .clamp(1, 5000);
    for i in 1..=cycles {
        let audio = if i % 2 == 0 {
            second.as_ref().or(audio.as_ref())
        } else {
            audio.as_ref()
        };
        for n in 0..20 {
            np_extractor::script(
                "payload",
                "extractors/youtube.js".as_ref(),
                "search",
                "test",
            )?;
            db.record("test", &format!("test-{n}"), None)?;
            db.list(np_db::List::History)?;
        }
        {
            let mut tracks = vec![Track {
                url: url.clone().into(),
                mime: if audio.is_some() {
                    "video/mp4"
                } else {
                    "application/direct"
                }
                .into(),
                height: if audio.is_some() { height } else { 0 },
                fps: 0,
                bitrate: 0,
                label: String::new(),
                role: Default::default(),
            }];
            if let Some(a) = audio {
                tracks.push(Track {
                    url: a.clone().into(),
                    mime: "audio/mp4".into(),
                    height: 0,
                    fps: 0,
                    bitrate: 0,
                    label: String::new(),
                    role: Default::default(),
                });
            }
            if let Some(p) = &mut player {
                p.reload(&settings, &tracks, None, 0., false)?;
            } else {
                player = Some(np_player::Player::open(&settings, &tracks, None)?);
            }
        }
        let p = player.as_ref().ok_or("player")?;
        std::thread::sleep(std::time::Duration::from_millis(650));
        for _ in 0..60 {
            std::thread::sleep(std::time::Duration::from_millis(50));
            if p.property("width").is_some() {
                break;
            }
        }
        if p.property("width").is_none() {
            return Err("sin vídeo".into());
        }
        if audio.is_some() && p.property("audio-codec-name").is_none() {
            return Err("sin audio externo".into());
        }
        if second.is_some() {
            let expected = audio.ok_or("falta audio")?;
            if !(0..8).any(|i| {
                p.property(&format!("track-list/{i}/external-filename"))
                    .as_ref()
                    == Some(expected)
            }) {
                return Err("pista equivocada".into());
            }
        }
        if hold > 0 {
            std::thread::sleep(std::time::Duration::from_secs(hold));
            for key in [
                "width",
                "height",
                "hwdec-current",
                "video-codec",
                "time-pos",
                "frame-drop-count",
                "decoder-frame-drop-count",
                "mistimed-frame-count",
            ] {
                println!("{key}={:?}", p.property(key));
            }
            println!("active {:?}", np_core::metrics::sample());
            if p.position().is_none_or(|pos| pos < (hold as f64) * 0.9) {
                return Err("sin avance suficiente".into());
            }
        }
        for cmd in [
            ["set", "pause", "yes"],
            ["set", "pause", "no"],
            ["seek", "1", "absolute"],
            ["set", "speed", "1.5"],
            ["set", "mute", "yes"],
            ["set", "volume", "25"],
            ["set", "vid", "no"],
            ["set", "vid", "auto"],
        ] {
            p.command(&cmd)?;
            let valid = match cmd {
                ["set", "pause", state] => p.flag(c"pause") == Some(state == "yes"),
                ["set", "mute", "yes"] => p.flag(c"mute") == Some(true),
                ["set", "volume", "25"] => p.number(c"volume") == Some(25.),
                ["set", "speed", "1.5"] => p.number(c"speed") == Some(1.5),
                _ => true,
            };
            if !valid {
                return Err(format!("No se aplicó {cmd:?}").into());
            }
        }
        p.command(&["stop"])?;
        if !reuse {
            drop(player.take());
        }
        let memory = np_core::metrics::sample();
        if let Some(kib) = memory.private_kib {
            private.push(kib);
        }
        println!("cycle={i} {memory:?}");
    }
    drop(player);
    println!("released {:?}", np_core::metrics::sample());
    if private.len() >= 30 {
        let end = private.len();
        let growth = private[end - 1] as i64 - private[9] as i64;
        let rising = private[end - 20..]
            .as_chunks::<5>()
            .0
            .iter()
            .map(|w| w.iter().sum::<u64>() / 5)
            .collect::<Vec<_>>()
            .windows(2)
            .all(|w| w[1] > w[0]);
        println!("private_growth_kib={growth} rising={rising}");
        if rising && growth > 10240 {
            return Err("Crecimiento sostenido de memoria privada superior a 10 MiB".into());
        }
    }
    Ok(())
}
#[cfg(not(feature = "mpv"))]
fn main() {}
