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
            let tracks = if arg.starts_with("https://") || arg.starts_with("http://") {
                vec![np_core::Track {
                    mime: "application/direct".into(),
                    url: arg,
                    height: 0,
                    bitrate: 0,
                }]
            } else {
                serde_json::from_value::<np_core::StreamInfo>(
                    np_extractor::Pool::new()?
                        .submit("info".into(), arg)?
                        .recv()??,
                )?
                .tracks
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
    let result = np_extractor::Pool::new()?.submit(cmd, arg)?.recv()??;
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
