fn fetch(s: &np_core::Settings, cmd: &str, arg: &str) -> Result<serde_json::Value, String> {
    if let Ok(base) = std::env::var("NP_INSTANCE") {
        return np_extractor::fetch(&base, cmd, arg);
    }
    let base = np_extractor::route(s, cmd, "");
    if cmd == "info" && s.instance.trim().is_empty() && !s.direct_experimental {
        return np_extractor::automatic_video(&base, arg);
    }
    np_extractor::fetch(&base, cmd, arg)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    np_core::portable()?;
    let mut args = std::env::args().skip(1);
    let cmd = args.next().unwrap_or_default();
    let arg = args.collect::<Vec<_>>().join(" ");
    if cmd == "--help" || cmd == "-h" {
        println!(
            "np-cli search[:PÁGINA] TEXTO | info ID | channel ID | playlist ID | comments ID | play URL_O_ID | import-backup ZIP | export-backup ZIP"
        );
        return Ok(());
    }
    if arg.trim().is_empty() {
        return Err("np-cli search TEXTO | info VIDEO_ID | channel UC_ID | play URL_O_ID | import-backup ZIP | export-backup ZIP".into());
    }
    if cmd == "play" {
        #[cfg(not(feature = "mpv"))]
        return Err("Compilar con --features mpv".into());
        #[cfg(feature = "mpv")]
        {
            let s = np_core::Settings::load(std::path::Path::new("settings.json"))?;
            s.configure_allocator();
            let tracks = if arg.starts_with("https://") || arg.starts_with("http://") {
                vec![np_core::Track {
                    mime: "application/direct".into(),
                    url: arg.into(),
                    height: 0,
                    fps: 0,
                    bitrate: 0,
                    label: String::new(),
                    role: Default::default(),
                }]
            } else {
                serde_json::from_value::<np_core::StreamInfo>(fetch(&s, "info", &arg)?)?.tracks
            };
            return Ok(np_player::Player::open(&s, &tracks, None)?.wait()?);
        }
    }
    if cmd == "import-backup" || cmd == "export-backup" {
        let db = std::path::Path::new("newpipe.db");
        if cmd == "import-backup" {
            np_db::import(arg.as_ref(), db)?
        } else {
            np_db::export(db, arg.as_ref())?
        }
        return Ok(());
    }
    let s = np_core::Settings::load("settings.json".as_ref())?;
    let result = fetch(&s, &cmd, &arg)?;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
