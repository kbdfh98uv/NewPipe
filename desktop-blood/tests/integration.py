"""End-to-end tests: no internet, user data, pre-existing DB or media required."""
import json
import os
from pathlib import Path
import sqlite3
import subprocess as sp
import sys
import tempfile
import time
import zipfile

ROOT = Path(__file__).resolve().parents[1]
BIN = str(ROOT / "npb")
FIXTURES = ROOT.parent / "desktop-rs/tests/fixtures"


def wait_for(predicate, timeout=8):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if result := predicate():
            return result
        time.sleep(.08)
    raise AssertionError(f"Timed out waiting for {predicate}")


def run(env, *args, fail=False):
    p = sp.run([BIN, *args], capture_output=True, text=True, timeout=25, env=env)
    assert p.returncode == (1 if fail else 0), (args, p.returncode, p.stderr)
    return p.stderr if fail else p.stdout


def rows(env, *args):
    return json.loads(run(env, *args))["videos"]


def migration_matrix(env):
    schemas = ROOT.parent / "app/schemas/org.schabi.newpipe.database.AppDatabase"
    for version in range(2, 10):
        schema = json.loads((schemas / f"{version}.json").read_text())["database"]
        src = f"v{version}.db"
        with sqlite3.connect(src) as db:
            for table in schema["entities"]:
                name = table["tableName"]
                db.execute(table["createSql"].replace("${TABLE_NAME}", name))
                for index in table.get("indices", []):
                    db.execute(index["createSql"].replace("${TABLE_NAME}", name))
            for sql in schema["setupQueries"]:
                db.execute(sql)
            db.execute(f"PRAGMA user_version={version}")
            columns = "service_id,name,url" + (",notification_mode" if version >= 5 else "")
            values = (0, f"Room {version}", "https://www.youtube.com/channel/UCdemo")
            if version >= 5:
                values += (0,)
            placeholders = ",".join("?" for _ in values)
            db.execute(f"INSERT INTO subscriptions({columns}) VALUES({placeholders})", values)
            db.execute("INSERT INTO streams(service_id,title,url,stream_type,duration,uploader) "
                       "VALUES(0,'VoltTube','https://www.youtube.com/watch?v=vt_test','VIDEO_STREAM',10,'Demo')")
            db.execute("INSERT INTO stream_history(stream_id,access_date,repeat_count) VALUES(1,123,1)")
        with zipfile.ZipFile(f"v{version}.zip", "w", zipfile.ZIP_DEFLATED) as archive:
            archive.write(src, "newpipe.db")
        run(env, "import-backup", f"v{version}.zip")
        assert rows(env, "subscriptions")[0]["title"] == f"Room {version}"
        assert rows(env, "history")[0]["id"] == "vt_test"
        with sqlite3.connect(env["NP_DB"]) as db:
            assert db.execute("pragma user_version").fetchone() == (9,)
            assert not db.execute("pragma foreign_key_check").fetchall()
    print("OK · migrations from all eight Android Room schemas (2–9)", flush=True)


def cli(env):
    assert json.loads(run(env, "search", "a & b"))[0]["id"] == "vt_test"
    assert json.loads(run(env, "search:2", "xyz")) == []
    assert "503" in run(env, "search", "error", fail=True)
    assert run(env, "prueba").startswith("vt_test\t0:10\t")
    assert json.loads(run(env, "info", "https://youtu.be/vt_test"))["tracks"][0]["height"] == 180
    assert rows(env, "channel", "UCdemo")[0]["title"] == "Prueba de vídeo local"
    assert rows(env, "playlist", "PLdemo")[0]["id"] == "vt_test"
    assert json.loads(run(env, "comments", "vt_test"))["comments"][0]["likes"] == 3
    run(env, "subscribe", "UCdemo", "VoltTube Lab", "Canales")
    assert rows(env, "group", "Canales")[0]["channel_id"] == "UCdemo"
    assert rows(env, "feed")[0]["id"] == "vt_test"
    run(env, "save", "vt_test", "Favoritos")
    assert rows(env, "list", "Favoritos")[0]["id"] == "vt_test"
    assert not rows(env, "history")
    run(env, "play", "vt_test")
    assert rows(env, "history")[0]["progress_ms"] == 0
    run(env, "export-backup", "saved.zip")
    with zipfile.ZipFile("saved.zip") as archive:
        assert archive.namelist() == ["newpipe.db"]
        Path("copy.db").write_bytes(archive.read("newpipe.db"))
    with sqlite3.connect("copy.db") as db:
        assert db.execute("pragma user_version").fetchone() == (9,)
        assert db.execute("pragma integrity_check").fetchone() == ("ok",)
        assert db.execute("select count(*) from stream_history").fetchone() == (1,)
    run(env, "export-backup", "saved.zip", fail=True)
    run(env, "unsubscribe", "UCdemo")
    run(env, "import-backup", "saved.zip")
    assert rows(env, "subscriptions")[0]["channel_id"] == "UCdemo"
    Path("corrupt.zip").write_bytes(b"not a ZIP")
    run(env, "import-backup", "corrupt.zip", fail=True)
    assert rows(env, "subscriptions")[0]["channel_id"] == "UCdemo"
    run(env, "play", "retry")
    assert rows(env, "history")[0]["id"] == "retry"
    assert "/missing.mp4 HTTP" in Path("requests.log").read_text()
    run(env, "play", "pair")
    assert "/sound.m4a HTTP" in Path("requests.log").read_text()
    run(dict(env, NP_AUDIO_ONLY="1"), "play", "pair")
    run(env, "import-backup", str(FIXTURES / "room9.zip"))
    assert not rows(env, "subscriptions")
    print("OK · CLI, HTTP, libmpv, SQLite and backup round-trip", flush=True)


def desktop(env):
    from gui_pixels import check_home, seek_bar_y
    # Run under xvfb-run, with a dedicated display and a fixed GTK theme.
    env = dict(env, NP_DB="gui.db", NP_HEADLESS="0", GTK_THEME="Adwaita", GDK_BACKEND="x11")
    def x(*args):
        return sp.run(["xdotool", *args], capture_output=True, text=True, timeout=4).stdout.strip()

    log = Path("requests.log")
    previous_thumbs = log.read_text().count("/thumb.jpg ")
    before = log.read_text().count("/sample.mp4 ")
    p = sp.Popen([BIN, "gui"], env=env, stderr=sp.PIPE, text=True)
    try:
        window = wait_for(lambda: x("search", "--onlyvisible", "--name", "^VoltTube$"))
        x("windowfocus", window)
        x("windowsize", window, "1110", "730")
        time.sleep(.4)
        check_home()
        x("key", "ctrl+k")
        x("type", "prueba")
        x("key", "Return")
        wait_for(lambda: log.read_text().count("/thumb.jpg ") > previous_thumbs)
        maps = Path(f"/proc/{p.pid}/maps")
        assert "libmpv.so" not in maps.read_text(), "Player loaded while browsing"
        def click(xpos, ypos):
            x("mousemove", "--window", window, str(xpos), str(ypos), "click", "1")

        time.sleep(.3)
        # The grid must play on the first click. No extra trip through the detail view.
        click(222, 188)
        wait_for(lambda: log.read_text().count("/sample.mp4 ") > before)
        wait_for(lambda: rows(env, "history"))
        assert "libmpv.so" in maps.read_text(), "No libmpv in the active player"
        x("windowsize", window, "800", "540")
        time.sleep(.3)
        geometry = x("getwindowgeometry", window)
        assert "800x540" in geometry, geometry
        x("windowsize", window, "1110", "730")
        time.sleep(.4)
        x("key", "space")
        time.sleep(.25)
        seek_y = seek_bar_y()
        click(380, seek_y)  # Halfway along the actual seek bar.
        time.sleep(.4)
        x("key", "o")
        time.sleep(.25)
        click(210, seek_y + 20)  # Last quality in the picker uses a different file.
        x("key", "End")
        x("key", "Return")
        wait_for(lambda: "/smaller.mp4 " in log.read_text())
        time.sleep(.6)
        x("key", "c")
        wait_for(lambda: "/test.vtt " in log.read_text())
        x("key", "o")
        time.sleep(.35)
        comments = log.read_text().count("/api/v1/comments/vt_test")
        click(925, 110)  # Subtitle status is visible above the player.
        wait_for(lambda: log.read_text().count("/api/v1/comments/vt_test") > comments)
        click(807, 84)
        time.sleep(.3)
        # The mini player reuses the live video and restores the old geometry.
        click(688, seek_bar_y() + 62)
        wait_for(lambda: "480x320" in x("getwindowgeometry", window))
        time.sleep(.2)
        x("key", "Escape")
        wait_for(lambda: "1110x730" in x("getwindowgeometry", window))
        assert log.read_text().count("/sample.mp4 ") == before + 1
        # Back goes to the search, preserving playback in the background.
        searches = log.read_text().count("q=prueba")
        x("key", "Escape")
        wait_for(lambda: log.read_text().count("q=prueba") > searches)
        time.sleep(.4)
        x("key", "ctrl+q")
        assert p.wait(timeout=8) == 0, p.stderr.read()
        result = rows(env, "history")[0]
        assert result["id"] == "vt_test" and 4000 <= result["progress_ms"] <= 6000, result
        with sqlite3.connect("gui.db") as db:
            assert db.execute("select sum(repeat_count) from stream_history").fetchone() == (1,)
        errors = p.stderr.read()
        assert "CRITICAL" not in errors and "blood failure" not in errors, errors
        print("OK · GTK posters, lazy player, 800x540, seek, quality, subtitles, comments, mini player and saved position")
    finally:
        if p.poll() is None:
            p.terminate()
            p.wait(timeout=5)


def test():
    for extra, output in [(["-t", "10", "-c:v", "mpeg4", "-movflags", "+faststart"], "sample.mp4"),
                          (["-frames:v", "1"], "thumb.jpg")]:
        sp.run(["ffmpeg", "-v", "error", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=24",
                *extra, output], check=True, timeout=15)
    sp.run(["ffmpeg", "-v", "error", "-i", "sample.mp4", "-t", "1", "-c", "copy",
            "-movflags", "+faststart", "short.mp4"], check=True, timeout=10)
    sp.run(["ffmpeg", "-v", "error", "-f", "lavfi", "-i", "anullsrc", "-t", "1",
            "-c:a", "aac", "sound.m4a"], check=True, timeout=10)
    sp.run(["ffmpeg", "-v", "error", "-i", "sample.mp4", "-vf", "scale=256:144",
            "-c:v", "mpeg4", "-movflags", "+faststart", "smaller.mp4"], check=True, timeout=15)
    Path("test.vtt").write_text("WEBVTT\n\n00:00:00.000 --> 00:00:09.900\nVoltTube\n\n")
    with open("requests.log", "w") as log:
        provider = sp.Popen([sys.executable, str(ROOT / "tests/provider.py"), "url"], stderr=log)
        try:
            wait_for(lambda: Path("url").exists() and Path("url").stat().st_size)
            env = dict(os.environ, NP_INSTANCE=Path("url").read_text(), NP_HEADLESS="1",
                       NP_DB="cli.db", NP_HEIGHT="480", NP_AUDIO_ONLY="0")
            cli(env)
            migration_matrix(env)
            if "--gui" in sys.argv:
                desktop(env)
        finally:
            provider.terminate()
            provider.wait(timeout=5)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        previous = os.getcwd()
        try:
            os.chdir(tmp)
            test()
        finally:
            os.chdir(previous)
