// SPDX-License-Identifier: GPL-3.0-or-later
use rusqlite::Connection;
use std::{fs::File, io};
#[test]
fn all_room_snapshots() -> np_db::Result<()> {
    for v in 2..=9 {
        let d = tempfile::tempdir()?;
        let path = |p: &str| d.path().join(p);
        let json = std::fs::read(format!(
            "{}/../../../app/schemas/org.schabi.newpipe.database.AppDatabase/{v}.json",
            env!("CARGO_MANIFEST_DIR")
        ))?;
        let schema: serde_json::Value = serde_json::from_slice(&json)?;
        let db = &schema["database"];
        let c = Connection::open(path("src"))?;
        for t in db["entities"].as_array().unwrap() {
            for o in std::iter::once(t).chain(t["indices"].as_array().into_iter().flatten()) {
                c.execute_batch(
                    &o["createSql"]
                        .as_str()
                        .unwrap()
                        .replace("${TABLE_NAME}", t["tableName"].as_str().unwrap()),
                )?;
            }
        }
        for q in db["setupQueries"].as_array().unwrap() {
            c.execute_batch(q.as_str().unwrap())?;
        }
        c.pragma_update(None, "user_version", v)?;
        let sub = if v >= 5 { ",0" } else { "" };
        let pl = match v {
            2..=5 => ",NULL",
            6 => ",NULL,0",
            7 | 8 => ",0,1",
            _ => ",0,1,4",
        };
        let remote = if v == 9 { "4," } else { "" };
        c.execute_batch(&format!("INSERT INTO subscriptions VALUES(1,0,'channel','A','',5,'a'{sub});
INSERT INTO streams(uid,service_id,url,title,stream_type,duration,uploader) VALUES(1,0,'url','test','VIDEO_STREAM',45,'a');
INSERT INTO stream_history VALUES(1,1000,3);INSERT INTO stream_state VALUES(1,12345);
INSERT INTO playlists VALUES(1,'local'{pl});INSERT INTO playlist_stream_join VALUES(1,1,2);
INSERT INTO remote_playlists VALUES(1,0,'remote','link','','a',{remote}7);"))?;
        if v >= 3 {
            c.execute_batch("INSERT INTO feed_group VALUES(1,'group',1,8);INSERT INTO feed_group_subscription_join VALUES(1,1)")?
        }
        drop(c);
        let mut z = zip::ZipWriter::new(File::create(path("original"))?);
        z.start_file("newpipe.db", zip::write::SimpleFileOptions::default())?;
        io::copy(&mut File::open(path("src"))?, &mut z)?;
        z.finish()?;
        np_db::import(&path("original"), &path("first"))?;
        np_db::export(&path("first"), &path("out"))?;
        np_db::import(&path("out"), &path("last"))?;
        let c = Connection::open(path("last"))?;
        for (table, col, n) in [
            ("subscriptions", "subscriber_count", 5),
            ("remote_playlists", "stream_count", 7),
            ("stream_state", "progress_time", 12345),
            ("stream_history", "repeat_count", 3),
            ("playlist_stream_join", "join_index", 2),
            ("feed_group", "sort_order", 8),
        ] {
            if v == 2 && table == "feed_group" {
                continue;
            }
            assert_eq!(
                c.query_row(&format!("SELECT {col} FROM {table}"), [], |r| r
                    .get::<_, i32>(0))?,
                n
            )
        }
    }
    Ok(())
}
#[test]
fn future_version_preserves_destination() -> np_db::Result<()> {
    let d = tempfile::tempdir()?;
    let p = |x: &str| d.path().join(x);
    let c = Connection::open(p("db"))?;
    c.pragma_update(None, "user_version", 42)?;
    drop(c);
    let mut z = zip::ZipWriter::new(File::create(p("test"))?);
    z.start_file("newpipe.db", zip::write::SimpleFileOptions::default())?;
    io::copy(&mut File::open(p("db"))?, &mut z)?;
    z.finish()?;
    std::fs::write(p("dest"), b"keep")?;
    let e = np_db::import(&p("test"), &p("dest")).unwrap_err();
    assert!(matches!(
        e.downcast_ref(),
        Some(np_db::BackupError::Version(42))
    ));
    assert_eq!(std::fs::read(p("dest"))?, b"keep");
    Ok(())
}
