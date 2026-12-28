#[cfg(feature = "mpv")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use np_core::{Settings, Track};
    let url = std::env::args().nth(1).ok_or("URL")?;
    let audio = std::env::args().nth(2);
    let mut settings = Settings::default();
    if std::env::var_os("NP_STRESS_NANO").is_some() {
        settings.preset("nano");
        settings.configure_allocator();
    }
    let mut db = np_db::Db::open("stress.db".as_ref())?;
    let mut player = None;
    for i in 1..=30 {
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
        if player.is_none() {
            let mut tracks = vec![Track {
                url: url.clone(),
                mime: if audio.is_some() {
                    "video/mp4"
                } else {
                    "application/direct"
                }
                .into(),
                height: if audio.is_some() { 360 } else { 0 },
                fps: 0,
                bitrate: 0,
                label: String::new(),
                role: Default::default(),
            }];
            if let Some(a) = &audio {
                tracks.push(Track {
                    url: a.clone(),
                    mime: "audio/mp4".into(),
                    height: 0,
                    fps: 0,
                    bitrate: 0,
                    label: String::new(),
                    role: Default::default(),
                });
            }
            player = Some(np_player::Player::open(&settings, &tracks, None)?);
        } else if let Some(p) = &player {
            p.command(&["loadfile", &url, "replace"])?;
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
        }
        p.command(&["stop"])?;
        if audio.is_some() {
            drop(player.take());
        }
        println!(
            "{i} {:?}",
            std::fs::read_to_string("/proc/self/status")?
                .lines()
                .find(|l| l.starts_with("VmRSS"))
        );
    }
    Ok(())
}
#[cfg(not(feature = "mpv"))]
fn main() {}
