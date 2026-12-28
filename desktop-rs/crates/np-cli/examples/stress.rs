#[cfg(feature = "mpv")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use np_core::{Settings, Track};
    let url = std::env::args().nth(1).ok_or("URL")?;
    let mut db = np_db::Db::open("stress.db".as_ref())?;
    let mut player = None;
    for i in 0..20 {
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
            player = Some(np_player::Player::open(
                &Settings::default(),
                &[Track {
                    url: url.clone(),
                    mime: "application/direct".into(),
                    height: 0,
                    bitrate: 0,
                    label: String::new(),
                    role: Default::default(),
                }],
                None,
            )?);
        } else if let Some(p) = &player {
            p.command(&["loadfile", &url, "replace"])?;
        }
        let p = player.as_ref().ok_or("player")?;
        std::thread::sleep(std::time::Duration::from_millis(700));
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
