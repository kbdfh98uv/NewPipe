// SPDX-License-Identifier: GPL-3.0-or-later
// Connection and statement belong to the UI/CLI thread. No Blood pointers
// survive a call. Only static SQL is executed, all data uses bind_text.
#include <sqlite3.h>
#include <stdint.h>
#include <string.h>
#include <limits.h>
#include <stdio.h>
#include <fcntl.h>
#include <unistd.h>

static _Thread_local sqlite3 *db;
static _Thread_local sqlite3_stmt *stmt;
static _Thread_local sqlite3 *staging;
static _Thread_local unsigned char *snapshot;
static _Thread_local size_t snapshot_size;

void vt_finish(void) {
    sqlite3_finalize(stmt);
    stmt = NULL;
}

void vt_close(void) {
    vt_finish();
    sqlite3_close(staging);
    staging = NULL;
    sqlite3_free(snapshot);
    snapshot = NULL;
    sqlite3_close(db);
    db = NULL;
}

static void configure(sqlite3 *conn) {
    sqlite3_db_config(conn, SQLITE_DBCONFIG_DEFENSIVE, 1, NULL);
    sqlite3_db_config(conn, SQLITE_DBCONFIG_TRUSTED_SCHEMA, 0, NULL);
    sqlite3_limit(conn, SQLITE_LIMIT_LENGTH, 8 << 20);
    sqlite3_busy_timeout(conn, 3000);
}

int vt_open(const char *path) {
    vt_close();
    if (sqlite3_open_v2(path, &db, SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE |
                        SQLITE_OPEN_NOFOLLOW, NULL) != SQLITE_OK) {
        vt_close();
        return 0;
    }
    configure(db);
    return 1;
}

int vt_script(const char *sql) {
    sqlite3 *target = staging ? staging : db;
    return target && sqlite3_exec(target, sql, NULL, NULL, NULL) == SQLITE_OK;
}

int vt_prepare(const char *sql) {
    vt_finish();
    sqlite3 *src = staging ? staging : db;
    return src && sqlite3_prepare_v2(src, sql, -1, &stmt, NULL) == SQLITE_OK && stmt;
}

int vt_bind(int index, const char *value, size_t len) {
    return stmt && len <= INT_MAX &&
           sqlite3_bind_text(stmt, index, value ? value : "", (int)len, SQLITE_TRANSIENT) == SQLITE_OK;
}

int vt_step(void) {
    int rc = stmt ? sqlite3_step(stmt) : SQLITE_ERROR;
    return rc == SQLITE_ROW ? 1 : rc == SQLITE_DONE ? 0 : -1;
}

size_t vt_column(int index, char *dest, size_t cap) {
    const unsigned char *value = sqlite3_column_text(stmt, index);
    if (!value) return 0;
    size_t n = sqlite3_column_bytes(stmt, index);
    if (n > cap) n = cap;
    memcpy(dest, value, n);
    return n;
}

// The backup API includes committed WAL frames. Never overwrite a live
// database with a raw file copy, even after validating the archive.
static int transfer(sqlite3 *dest, sqlite3 *src) {
    sqlite3_backup *b = sqlite3_backup_init(dest, "main", src, "main");
    if (!b) return 0;
    int rc = sqlite3_backup_step(b, -1);
    return sqlite3_backup_finish(b) == SQLITE_OK && rc == SQLITE_DONE;
}

int vt_stage(const unsigned char *bytes, size_t n) {
    if (!db || n < 100 || memcmp(bytes, "SQLite format 3", 16) || n > (64u << 20) || staging) return 0;
    if (sqlite3_open(":memory:", &staging) != SQLITE_OK) return 0;
    configure(staging);
    unsigned char *copy = sqlite3_malloc64(n);
    if (!copy) return 0;
    memcpy(copy, bytes, n);
    // A backup entry contains a complete SQLite image, without a WAL sidecar.
    copy[18] = copy[19] = 1;
    if (sqlite3_deserialize(staging, "main", copy, n, n,
            SQLITE_DESERIALIZE_FREEONCLOSE | SQLITE_DESERIALIZE_RESIZEABLE) != SQLITE_OK)
        return 0;
    sqlite3_int64 limit = 64 << 20;
    return sqlite3_file_control(staging, "main", SQLITE_FCNTL_SIZE_LIMIT, &limit) == SQLITE_OK;
}

void vt_unstage(void) {
    sqlite3_close(staging);
    staging = NULL;
}

int vt_restore(void) {
    return staging && db && transfer(db, staging);
}

size_t vt_snapshot(void) {
    sqlite3_int64 size = 0;
    sqlite3 *tmp = NULL;
    sqlite3_free(snapshot);
    snapshot = NULL;
    snapshot_size = 0;
    if (db && sqlite3_open(":memory:", &tmp) == SQLITE_OK && transfer(tmp, db)) {
        snapshot = sqlite3_serialize(tmp, "main", &size, 0);
    }
    sqlite3_close(tmp);
    if (!snapshot || size < 100 || size > (64 << 20)) return 0;
    // The copy is a standalone database with no journal sidecars.
    snapshot[18] = snapshot[19] = 1;
    snapshot_size = size;
    return size;
}

void vt_copy_snapshot(unsigned char *buf, size_t n) {
    if (snapshot && n == snapshot_size) memcpy(buf, snapshot, n);
    sqlite3_free(snapshot);
    snapshot = NULL;
}

int vt_create_file(const char *path, const unsigned char *buf, size_t n) {
    int fd = open(path, O_CREAT | O_WRONLY | O_EXCL, 0600);
    if (fd < 0) return 0;
    while (n) {
        ssize_t written = write(fd, buf, n);
        if (written <= 0) break;
        buf += written;
        n -= written;
    }
    int ok = !n && fsync(fd) == 0;
    if (close(fd) != 0 || !ok) {
        unlink(path);
        return 0;
    }
    return 1;
}
