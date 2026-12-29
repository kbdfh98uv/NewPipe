// SPDX-License-Identifier: GPL-3.0-or-later
//! Deterministic, offline exercise of the actual UI, with no display or user library.
use super::*;
use serde_json::json;

pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    let start = std::time::Instant::now();
    let old = std::env::current_dir()?;
    let scratch = tempfile::tempdir()?;
    std::env::set_current_dir(scratch.path())?;
    let result = exercise();
    std::env::set_current_dir(old)?;
    result?;
    println!("90 frames: {} ms", start.elapsed().as_millis());
    Ok(())
}

fn exercise() -> Result<(), Box<dyn std::error::Error>> {
    let report = std::env::var_os("NP_METRICS").is_some();
    let snap = |stage: &str| {
        if report {
            println!("{stage} {:?}", np_core::metrics::sample());
        }
    };
    snap("startup");
    let ctx = Context::default();
    browse::theme(&ctx);
    snap("fonts");
    let db = Db::open(Path::new(":memory:"))?;
    snap("sqlite");
    let mut settings = Settings::default();
    if let Ok(profile) = std::env::var("NP_BENCH_PROFILE") {
        settings.preset(&profile);
    }
    let mut app = App::new(&ctx, settings, db, None)?;
    snap("workers");
    let videos=(0..36).map(|i|json!({"videoRenderer":{
        "videoId":format!("local{i}"),"title":{"simpleText":format!("Viaje por los Andes · Capítulo {i}")},
        "ownerText":{"simpleText":"Montaña"},"lengthText":{"simpleText":"12:30"}
    }})).collect::<Vec<_>>();
    let responses=(0..20).map(|i|json!({"author":format!("Canal{i}"),"content":"Una excursión 😍 por el valle y la laguna. 4:11","likeCount":i})).collect::<Vec<_>>();
    app.comments = watch::Discussion::from_fixture(&json!({"comments":responses}))?;
    for frame in 0..90 {
        if frame % 15 == 3 {
            let payload =
                np_extractor::script("payload", Path::new("youtube.js"), "search", "viajes")?;
            app.q = payload["query"].as_str().unwrap_or_default().into();
            app.items = np_extractor::videos(&json!(videos));
            app.next_result.take();
            app.generation = app.generation.wrapping_add(1);
            app.db
                .record("Viaje", "https://example.invalid/local", None)?;
            #[cfg(feature = "mpv")]
            {
                let item = np_extractor::info(
                    &json!({"videoDetails":{"videoId":"local"},"streamingData":{"adaptiveFormats":[
                        {"url":"https://example.invalid/v","mimeType":"video/mp4; avc1","height":360},
                        {"url":"https://example.invalid/a","mimeType":"audio/mp4","audioTrack":{"id":"es.or"}}
                    ]}}),
                )?;
                std::hint::black_box(np_player::select(&item.tracks, &app.s)?);
            }
        }
        let size = if frame % 2 == 0 {
            egui::vec2(1024., 600.)
        } else {
            egui::vec2(1366., 768.)
        };
        let raw = egui::RawInput {
            max_texture_side: Some(if app.s.nano() { 2048 } else { 8192 }),
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            app.header(ui, false);
            if frame % 15 < 10 {
                app.sidebar(ui);
                app.browse(ui);
            } else {
                app.comments.open = frame % 15 >= 12;
                app.watch(ui);
            }
        });
        if report && matches!(frame, 0 | 3 | 12 | 89) {
            let bytes: usize = ctx
                .tex_manager()
                .read()
                .allocated()
                .map(|(_, t)| t.bytes_used())
                .sum();
            println!(
                "frame={frame} egui_texture_bytes={bytes} {:?}",
                np_core::metrics::sample()
            );
        }
        out.textures_delta.clear();
        std::hint::black_box(ctx.tessellate(out.shapes, out.pixels_per_point));
    }
    Ok(())
}
