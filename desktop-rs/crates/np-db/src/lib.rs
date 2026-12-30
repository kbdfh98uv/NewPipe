// SPDX-License-Identifier: GPL-3.0-or-later
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    time::Duration,
};
use tempfile::NamedTempFile;
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum List {
    Subscriptions,
    Groups,
    Playlists,
    History,
}
pub struct Db {
    connection: Connection,
    list_revision: u64,
}

const SQLITE_BUSY_TIMEOUT: Duration = Duration::from_secs(5);
const SUBSCRIPTION_ID: &str = "SELECT uid FROM subscriptions WHERE service_id=0 AND url=?1";

fn parent_dir(path: &Path) -> &Path {
    path.parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."))
}
fn validate_schema(c: &Connection) -> Result<()> {
    let id: String = c.query_row(
        "SELECT identity_hash FROM room_master_table WHERE id=42",
        [],
        |r| r.get(0),
    )?;
    let version: i32 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version != 9 || id != "7591e8039faa74d8c0517dc867af9d3e" {
        return Err("Se requiere Room v9".into());
    }
    for l in [
        List::Subscriptions,
        List::Groups,
        List::Playlists,
        List::History,
    ] {
        c.prepare(query(l))?;
    }
    Ok(())
}

// Full table, index and foreign-key validation is reserved for backup
// boundaries. It is intentionally not repeated on every normal launch.
fn validate_integrity(c: &Connection) -> Result<()> {
    if c.query_row("PRAGMA integrity_check(1)", [], |r| r.get::<_, String>(0))? != "ok"
        || c.prepare("PRAGMA foreign_key_check")?.exists([])?
    {
        return Err("Base dañada".into());
    }
    Ok(())
}
fn validate(c: &Connection) -> Result<()> {
    validate_schema(c)?;
    validate_integrity(c)
}
fn validate_open(c: &Connection) -> Result<()> {
    validate_schema(c)?;
    if c.query_row("PRAGMA quick_check(1)", [], |r| r.get::<_, String>(0))? != "ok" {
        return Err("Base dañada".into());
    }
    Ok(())
}
fn ensure_desktop_indexes(c: &Connection) -> Result<()> {
    c.execute_batch(
        "CREATE INDEX IF NOT EXISTS np_desktop_subscriptions_order ON subscriptions(service_id,name);
         CREATE INDEX IF NOT EXISTS np_desktop_playlists_order ON playlists(display_index);
         CREATE INDEX IF NOT EXISTS np_desktop_history_order ON stream_history(access_date DESC,stream_id);",
    )?;
    Ok(())
}
fn query(l: List) -> &'static str {
    match l {
        List::Subscriptions => {
            "SELECT name,url FROM subscriptions WHERE service_id=0 ORDER BY name,uid LIMIT ?1 OFFSET ?2"
        }
        List::Groups => {
            "SELECT g.name,s.url FROM feed_group g LEFT JOIN feed_group_subscription_join j ON j.group_id=g.uid LEFT JOIN subscriptions s ON s.uid=j.subscription_id WHERE s.uid IS NULL OR s.service_id=0 ORDER BY g.sort_order,g.uid,s.uid LIMIT ?1 OFFSET ?2"
        }
        List::Playlists => {
            "SELECT p.name||' / '||coalesce(s.title,''),s.url FROM playlists p LEFT JOIN playlist_stream_join j ON j.playlist_id=p.uid LEFT JOIN streams s ON s.uid=j.stream_id WHERE s.uid IS NULL OR s.service_id=0 ORDER BY p.display_index,p.uid,j.join_index LIMIT ?1 OFFSET ?2"
        }
        List::History => {
            "SELECT s.title,s.url FROM stream_history h JOIN streams s ON s.uid=h.stream_id WHERE s.service_id=0 ORDER BY h.access_date DESC,s.uid LIMIT ?1 OFFSET ?2"
        }
    }
}
impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let new = !path.exists();
        let mut c = Connection::open(path)?;
        c.busy_timeout(SQLITE_BUSY_TIMEOUT)?;
        c.execute_batch("PRAGMA cache_size=-512;PRAGMA mmap_size=0;PRAGMA temp_store=FILE;PRAGMA foreign_keys=ON;PRAGMA trusted_schema=OFF;")?;
        // Create all Room tables and indices with a single durable commit.
        // On subsequent opens, validate against one consistent read snapshot.
        let t = c.transaction()?;
        if new {
            t.execute_batch(include_str!("v9.sql"))?;
        }
        validate_open(&t)?;
        ensure_desktop_indexes(&t)?;
        t.commit()?;
        // The integrity scan touches pages unrelated to the initial screen.
        // Release those pages now; normal queries can still use the full cache.
        c.execute_batch("PRAGMA shrink_memory")?;
        Ok(Self {
            connection: c,
            list_revision: 0,
        })
    }
    pub fn list(&self, l: List) -> Result<Vec<(String, String)>> {
        self.page(l, 0, i64::MAX as usize)
    }
    pub fn page(&self, l: List, offset: usize, limit: usize) -> Result<Vec<(String, String)>> {
        // Preserve the 500-entry history window while allowing SQLite to
        // stop at the requested page, without an outer query.
        let limit = if l == List::History {
            limit.min(500usize.saturating_sub(offset))
        } else {
            limit
        };
        if limit == 0 {
            return Ok(Vec::new());
        }
        Ok(self
            .connection
            .prepare_cached(query(l))?
            .query_map([i64::try_from(limit)?, i64::try_from(offset)?], |r| {
                Ok((
                    r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                ))
            })?
            .collect::<rusqlite::Result<_>>()?)
    }
    /// Build the feed request directly from the same ordered subscription page.
    /// The extra row only signals that some subscriptions were omitted.
    pub fn feed_ids(&self, limit: usize) -> Result<(String, bool)> {
        let mut stmt = self.connection.prepare_cached(query(List::Subscriptions))?;
        let mut rows = stmt.query([i64::try_from(limit.saturating_add(1))?, 0])?;
        let mut ids = String::new();
        for index in 0..=limit {
            let Some(row) = rows.next()? else { break };
            let url = row.get_ref(1)?.as_str_or_null()?.unwrap_or_default();
            if index == limit {
                return Ok((ids, true));
            }
            if index == 0 {
                // A YouTube channel ID has 24 bytes, plus a separator.
                ids.reserve(limit.min(32) * 25);
            } else {
                ids.push('\n');
            }
            ids.push_str(url.rsplit('/').next().unwrap_or_default());
        }
        Ok((ids, false))
    }
    /// Progress is not part of any visible list. A checkpoint should never
    /// invalidate sorted history and playlist pages on this connection.
    pub fn list_revision(&self) -> u64 {
        self.list_revision
    }

    /// A restore or a second client still invalidates all pages via data_version.
    pub fn revision(&self) -> Result<(u64, i64)> {
        let version = self
            .connection
            .prepare_cached("PRAGMA data_version")?
            .query_row([], |row| row.get(0))?;
        Ok((self.list_revision, version))
    }
    pub fn subscribed(&self, url: &str) -> Result<bool> {
        Ok(self
            .connection
            .prepare_cached(SUBSCRIPTION_ID)?
            .exists([url])?)
    }
    pub fn subscribe(&mut self, name: &str, url: &str, group: &str) -> Result<()> {
        let t = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let before = t.total_changes();
        let existing: Option<i64> = t
            .prepare_cached(SUBSCRIPTION_ID)?
            .query_row([url], |r| r.get(0))
            .optional()?;
        let id = match existing {
            Some(id) => id,
            None => {
                t.execute(
                    "INSERT INTO subscriptions(service_id,name,url,notification_mode)
                     VALUES(0,?1,?2,0)",
                    (name, url),
                )?;
                t.last_insert_rowid()
            }
        };
        if !group.is_empty() {
            t.execute("INSERT INTO feed_group(name,icon_id,sort_order) SELECT ?1,0,0 WHERE NOT EXISTS(SELECT 1 FROM feed_group WHERE name=?1)",[group])?;
            t.execute(
                "INSERT OR IGNORE INTO feed_group_subscription_join
                 SELECT uid,?2 FROM feed_group WHERE name=?1",
                (group, id),
            )?;
        }
        t.commit()?;
        let after = self.connection.total_changes();
        if before != after {
            self.list_revision = after;
        }
        Ok(())
    }
    pub fn record(&mut self, title: &str, url: &str, playlist: Option<&str>) -> Result<()> {
        // INSERT OR IGNORE on an AUTOINCREMENT table still advances
        // sqlite_sequence on replays. Reserve the writer before the lookup.
        let t = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let existing: Option<i64> = t
            .prepare_cached("SELECT uid FROM streams WHERE service_id=0 AND url=?1")?
            .query_row([url], |r| r.get(0))
            .optional()?;
        let id = match existing {
            Some(id) => id,
            None => {
                t.prepare_cached(
                    "INSERT INTO streams(service_id,url,title,stream_type,duration,uploader)
                     VALUES(0,?1,?2,'VIDEO_STREAM',-1,'')",
                )?
                .execute((url, title))?;
                t.last_insert_rowid()
            }
        };
        if let Some(name) = playlist {
            t.execute("INSERT INTO playlists(name,is_thumbnail_permanent,thumbnail_stream_id,display_index) SELECT ?1,0,?2,0 WHERE NOT EXISTS(SELECT 1 FROM playlists WHERE name=?1)",(name,id))?;
            t.execute("INSERT INTO playlist_stream_join SELECT uid,?2,(SELECT coalesce(max(join_index)+1,0) FROM playlist_stream_join WHERE playlist_id=p.uid) FROM playlists p WHERE name=?1 LIMIT 1",(name,id))?;
        } else {
            t.prepare_cached("INSERT INTO stream_history VALUES(?1,CAST(strftime('%s','now') AS INTEGER)*1000,1) ON CONFLICT(stream_id,access_date) DO UPDATE SET repeat_count=repeat_count+1")?.execute([id])?;
        }
        t.commit()?;
        self.list_revision = self.connection.total_changes();
        Ok(())
    }
}
fn backup_connection(c: &Connection) -> Result<()> {
    c.busy_timeout(SQLITE_BUSY_TIMEOUT)?;
    c.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA cache_size=-512; PRAGMA mmap_size=0; PRAGMA temp_store=FILE;")?;
    Ok(())
}

// Step the snapshot without sleeping on successful page copies. Only actual
// lock contention backs off, bounded by the existing SQLite timeout.
fn copy_snapshot(src: &Connection, dst: &mut Connection) -> Result<()> {
    use rusqlite::backup::{Backup, StepResult};
    let backup = Backup::new(src, dst)?;
    let mut last_progress = std::time::Instant::now();
    loop {
        match backup.step(128)? {
            StepResult::Done => return Ok(()),
            StepResult::More => last_progress = std::time::Instant::now(),
            StepResult::Busy | StepResult::Locked
                if last_progress.elapsed() < SQLITE_BUSY_TIMEOUT =>
            {
                std::thread::sleep(Duration::from_millis(25));
            }
            _ => return Err("La base de datos está ocupada. Volvé a intentarlo.".into()),
        }
    }
}

pub fn import(zip: &Path, path: &Path) -> Result<()> {
    if path.exists() && zip.canonicalize()? == path.canonicalize()? {
        return Err("Destino idéntico al archivo".into());
    }
    let mut archive = zip::ZipArchive::new(File::open(zip)?).map_err(|_| BackupError::Corrupt)?;
    let entry = archive
        .by_name("newpipe.db")
        .map_err(|_| BackupError::Corrupt)?;
    let mut tmp = NamedTempFile::new_in(parent_dir(path))?;
    let limit = 512 << 20;
    if entry.size() > limit || io::copy(&mut entry.take(limit + 1), &mut tmp)? > limit {
        return Err("DB >512 MiB".into());
    }
    drop(archive);
    let mut src = Connection::open(tmp.path()).map_err(|_| BackupError::Corrupt)?;
    backup_connection(&src).map_err(|_| BackupError::Corrupt)?;
    migrate(&mut src)?;
    // Build the desktop indexes on the disposable database. A schema
    // conflict must fail before the destination is opened or replaced.
    let t = src.transaction()?;
    ensure_desktop_indexes(&t)?;
    t.commit()?;
    let mut dst = Connection::open(path)?;
    backup_connection(&dst)?;
    copy_snapshot(&src, &mut dst)
}
pub fn export(path: &Path, out: &Path) -> Result<()> {
    // Avoid copying and compressing an entire database for an existing path.
    // persist_noclobber below still guards against concurrent creation.
    if out.try_exists()? {
        return Err(io::Error::from(io::ErrorKind::AlreadyExists).into());
    }
    let snapshot = NamedTempFile::new()?;
    {
        let src = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        backup_connection(&src)?;
        validate(&src).map_err(|_| BackupError::Corrupt)?;
        let mut dst = Connection::open(snapshot.path())?;
        backup_connection(&dst)?;
        copy_snapshot(&src, &mut dst)?;
    }

    // Build the archive beside its destination, then publish it in one rename.
    // A failed write never leaves a partial backup at the user-visible path.
    let mut archive = NamedTempFile::new_in(parent_dir(out))?;
    {
        let mut writer = zip::ZipWriter::new(archive.as_file_mut());
        writer.start_file("newpipe.db", zip::write::SimpleFileOptions::default())?;
        io::copy(&mut File::open(snapshot.path())?, &mut writer)?;
        writer.finish()?;
    }
    archive.as_file().sync_all()?;
    archive
        .persist_noclobber(out)
        .map_err(|error| error.error)?;
    Ok(())
}

#[test]
fn export_never_overwrites_an_existing_backup() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let database = dir.path().join("newpipe.db");
    let backup = dir.path().join("existing.zip");

    let _db = Db::open(&database)?;
    std::fs::write(&backup, b"keep this file")?;

    assert!(export(&database, &backup).is_err());
    assert_eq!(std::fs::read(&backup)?, b"keep this file");
    Ok(())
}

#[test]
fn failed_index_setup_preserves_the_live_library() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("source.db");
    let backup = dir.path().join("backup.zip");
    let target = dir.path().join("target.db");
    {
        let c = Connection::open(&source)?;
        c.execute_batch(include_str!("v9.sql"))?;
        c.execute_batch("CREATE TABLE np_desktop_history_order(id INTEGER PRIMARY KEY)")?;
    }
    export(&source, &backup)?;
    let mut db = Db::open(&target)?;
    db.subscribe("Keep", "keep", "")?;
    assert!(import(&backup, &target).is_err());
    assert!(db.subscribed("keep")?);
    Ok(())
}

#[test]
fn relative_database_path_uses_current_directory() {
    assert_eq!(parent_dir(Path::new("newpipe.db")), Path::new("."));
    assert_eq!(parent_dir(Path::new("data/newpipe.db")), Path::new("data"));
}

#[test]
fn roundtrip() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let p = dir.path().join("a");
    let q = dir.path().join("b");
    let z = dir.path().join("a.zip");
    let mut db = Db::open(&p)?;
    db.subscribe("Rust", "channel", "Group")?;
    db.record("One", "watch", Some("List"))?;
    db.record("One", "watch", None)?;
    export(&p, &z)?;
    import(&z, &q)?;
    assert!(import(&p, &q).is_err());
    let other = Db::open(&q)?;
    for l in [
        List::Subscriptions,
        List::Groups,
        List::Playlists,
        List::History,
    ] {
        assert_eq!(other.list(l)?.len(), 1)
    }
    Ok(())
}

#[test]
fn lists_only_youtube() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let db = Db::open(&dir.path().join("a"))?;
    db.connection.execute_batch(
        "INSERT INTO streams(uid,service_id,url,title,stream_type,duration,uploader) VALUES(1,0,'yt','a','VIDEO_STREAM',1,''),(2,1,'sc','b','AUDIO_STREAM',1,'');
         INSERT INTO stream_history VALUES(1,1,1),(2,2,1);
         INSERT INTO playlists VALUES(1,'mix',0,1,0);
         INSERT INTO playlist_stream_join VALUES(1,1,0),(1,2,1);
         INSERT INTO subscriptions(uid,service_id,url,name,notification_mode) VALUES(1,0,'yc','a',0),(2,1,'sc','b',0);
         INSERT INTO feed_group VALUES(1,'g',0,0);
         INSERT INTO feed_group_subscription_join VALUES(1,1),(1,2);",
    )?;
    for l in [List::Groups, List::Playlists, List::History] {
        assert_eq!(db.list(l)?.len(), 1)
    }
    Ok(())
}

#[derive(Debug)]
pub enum BackupError {
    Version(i32),
    Corrupt,
}
impl std::error::Error for BackupError {}
impl std::fmt::Display for BackupError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Corrupt => f.write_str("Respaldo corrupto o incompleto"),
            Self::Version(v) => write!(f, "Versión Room {v} no compatible"),
        }
    }
}
fn migrate(c: &mut Connection) -> Result<()> {
    let v: i32 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|_| BackupError::Corrupt)?;
    if !(2..=9).contains(&v) {
        return Err(BackupError::Version(v).into());
    }
    if v == 9 {
        validate(c).map_err(|_| BackupError::Corrupt)?;
        return Ok(());
    }
    c.execute_batch("PRAGMA trusted_schema=OFF;PRAGMA foreign_keys=OFF;")?;
    let t = c.transaction()?;
    for sql in include_str!("upgrade.sql")
        .split("-- STEP")
        .skip((v - 1) as usize)
    {
        t.execute_batch(sql)?;
    }
    t.execute_batch(include_str!("v9.sql"))?;
    validate(&t).map_err(|_| BackupError::Corrupt)?;
    t.commit()?;
    Ok(())
}
const FEED_CACHE: &str = "feed-cache.sqlite";

pub fn save_feed(value: &str) -> Result<()> {
    save_feed_at(Path::new(FEED_CACHE), value)
}

fn save_feed_at(path: &Path, value: &str) -> Result<()> {
    let mut c = Connection::open(path)?;
    c.execute_batch("PRAGMA cache_size=-256;PRAGMA trusted_schema=OFF")?;
    let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
    t.execute_batch("CREATE TABLE IF NOT EXISTS cached(id INTEGER PRIMARY KEY,data TEXT)")?;
    t.execute(
        "INSERT INTO cached VALUES(1,?1) ON CONFLICT(id) DO UPDATE
         SET data=excluded.data WHERE cached.data IS NOT excluded.data",
        [value],
    )?;
    t.commit()?;
    Ok(())
}

/// Parse the cached feed directly from SQLite's text buffer. The read lock
/// lasts for the callback, so defer network and UI work until it returns.
pub fn with_feed<T>(read: impl FnOnce(&str) -> Result<T>) -> Result<T> {
    with_feed_at(Path::new(FEED_CACHE), read)
}

fn with_feed_at<T>(path: &Path, read: impl FnOnce(&str) -> Result<T>) -> Result<T> {
    let c = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    c.execute_batch("PRAGMA cache_size=-256;PRAGMA trusted_schema=OFF")?;
    c.query_row_and_then("SELECT data FROM cached WHERE id=1", [], |row| {
        read(row.get_ref(0)?.as_str()?)
    })
}

pub fn load_feed() -> Result<String> {
    with_feed(|data| Ok(data.to_owned()))
}
impl Db {
    pub fn progress(&self, url: &str, ms: Option<i64>) -> Result<i64> {
        if let Some(n) = ms {
            let written=self.connection.prepare_cached("INSERT INTO stream_state(stream_id,progress_time) SELECT uid,?2 FROM streams WHERE service_id=0 AND url=?1 ON CONFLICT(stream_id) DO UPDATE SET progress_time=excluded.progress_time")?.execute((url,n))?;
            return Ok(if written == 0 { 0 } else { n });
        }
        // (service_id, url) is unique and stream_id is the primary key.
        Ok(self
            .connection
            .prepare_cached(
                "SELECT progress_time FROM stream_state
                 WHERE stream_id=(SELECT uid FROM streams WHERE service_id=0 AND url=?1)",
            )?
            .query_row([url], |r| r.get(0))
            .optional()?
            .unwrap_or_default())
    }
}
#[test]
fn bounded_subscription_pages() -> Result<()> {
    let mut db = Db::open(":memory:".as_ref())?;
    for i in 0..40 {
        db.subscribe("same", &format!("channel{i}"), "")?;
    }
    let first = db.page(List::Subscriptions, 0, 32)?;
    let last = db.page(List::Subscriptions, 32, 32)?;
    assert_eq!((first.len(), last.len()), (32, 8));
    assert_eq!([first, last].concat(), db.list(List::Subscriptions)?);
    Ok(())
}

#[test]
fn feed_ids_keep_page_order_null_urls_and_exact_limits() -> Result<()> {
    let db = Db::open(Path::new(":memory:"))?;
    assert_eq!(db.feed_ids(0)?, (String::new(), false));
    db.connection.execute_batch(
        "INSERT INTO subscriptions(service_id,url,name,notification_mode) VALUES
         (0,'https://www.youtube.com/channel/z','B',0),
         (1,'skip','A',0),
         (0,NULL,'A',0),
         (0,'https://www.youtube.com/channel/a','B',0),
         (0,'bare','C',0),
         (0,'trailing/','D',0)",
    )?;
    assert_eq!(db.feed_ids(0)?, (String::new(), true));
    assert_eq!(db.feed_ids(3)?, ("\nz\na".into(), true));
    assert_eq!(db.feed_ids(5)?, ("\nz\na\nbare\n".into(), false));
    assert_eq!(db.feed_ids(8)?, db.feed_ids(5)?);
    Ok(())
}

#[test]
fn duplicate_subscriptions_and_replays_keep_existing_ids() -> Result<()> {
    let mut db = Db::open(Path::new(":memory:"))?;
    db.subscribe("Rust", "channel", "Group")?;
    db.record("One", "watch", None)?;
    let revision = db.list_revision();
    db.progress("watch", Some(123))?;
    let changes = db.connection.total_changes();
    db.subscribe("Changed", "channel", "Group")?;
    assert_eq!(db.connection.total_changes(), changes);
    assert_eq!(db.list_revision(), revision);
    db.subscribe("Changed", "channel", "Other")?;
    assert_eq!(db.list(List::Groups)?.len(), 2);
    assert_ne!(db.list_revision(), revision);
    db.record("Other title", "watch", None)?;
    assert_eq!(db.progress("watch", None)?, 123);
    let plays: i64 =
        db.connection
            .query_row("SELECT sum(repeat_count) FROM stream_history", [], |r| {
                r.get(0)
            })?;
    assert_eq!(plays, 2);
    for table in ["streams", "subscriptions"] {
        let sequence: i64 = db.connection.query_row(
            "SELECT seq FROM sqlite_sequence WHERE name=?1",
            [table],
            |r| r.get(0),
        )?;
        assert_eq!(sequence, 1, "{table}");
    }
    Ok(())
}

#[test]
fn feed_cache_skips_unchanged_data_and_releases_the_reader_on_error() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("cache.db");
    save_feed_at(&path, "[1]")?;
    let observer = Connection::open(&path)?;
    let version = || observer.query_row("PRAGMA data_version", [], |r| r.get::<_, i64>(0));
    let before = version()?;
    save_feed_at(&path, "[1]")?;
    assert_eq!(version()?, before);
    assert!(with_feed_at(&path, |_| Err::<(), _>("stop".into())).is_err());
    save_feed_at(&path, "[2]")?;
    assert_ne!(version()?, before);
    let parsed = with_feed_at(&path, |s| Ok(serde_json::from_str::<[i64; 1]>(s)?))?;
    assert_eq!(parsed, [2]);
    Ok(())
}

#[test]
fn pages_see_both_connections_and_progress_reads_back() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("test.db");
    let mut first = Db::open(&file)?;
    let mut other = Db::open(&file)?;
    let initial = first.revision()?;
    assert_eq!(first.progress("test", Some(123))?, 0);
    first.record("Video", "test", None)?;
    assert_ne!(first.revision()?, initial);
    assert_eq!(first.progress("test", Some(123))?, 123);
    assert_eq!(first.progress("test", None)?, 123);
    let before = first.revision()?;
    other.subscribe("x", "y", "")?;
    assert_ne!(first.revision()?, before);
    Ok(())
}
