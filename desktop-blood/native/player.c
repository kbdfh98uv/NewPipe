// SPDX-License-Identifier: GPL-3.0-or-later
// One libmpv API 2 context. Blood chooses tracks, controls and checkpoint policy.
#include <mpv/client.h>
#include <stdint.h>
#include <stdio.h>
#include <locale.h>
#include <dlfcn.h>

// libmpv pulls in FFmpeg and the output drivers. Browsing, library operations
// and CLI queries work without them. Keep the module mapped after first use:
// video output drivers may have started threads with thread-local destructors.
struct mpv_api {
    __typeof__(&mpv_client_api_version) client_api_version;
    __typeof__(&mpv_create) create;
    __typeof__(&mpv_terminate_destroy) terminate_destroy;
    __typeof__(&mpv_set_option) set_option;
    __typeof__(&mpv_set_option_string) set_option_string;
    __typeof__(&mpv_initialize) initialize;
    __typeof__(&mpv_command_async) command_async;
    __typeof__(&mpv_get_property) get_property;
    __typeof__(&mpv_wait_event) wait_event;
};
static struct mpv_api api;

static int load_mpv(void) {
    if (api.create) return 1;
    void *module = dlopen("libmpv.so.2", RTLD_NOW | RTLD_LOCAL);
    if (!module) return 0;
    struct mpv_api found;
#define LOAD(name) do { \
    found.name = (__typeof__(found.name)) dlsym(module, "mpv_" #name); \
    if (!found.name) goto unavailable; \
} while (0)
    LOAD(client_api_version);
    LOAD(create);
    LOAD(terminate_destroy);
    LOAD(set_option);
    LOAD(set_option_string);
    LOAD(initialize);
    LOAD(command_async);
    LOAD(get_property);
    LOAD(wait_event);
#undef LOAD
    if ((found.client_api_version() >> 16) != 2) goto unavailable;
    api = found;
    return 1;
unavailable:
    dlclose(module);
    return 0;
}

int vt_player_available(void) { return load_mpv(); }


static mpv_handle *player;

void vt_player_stop(void) {
    if (player) api.terminate_destroy(player);
    player = NULL;
}

int vt_player_start(const char *url, const char *companion, const char *format,
                    uint64_t wid, uint64_t ms, int audio, int headless, int nano, int single_thread) {
    vt_player_stop();
    if (!load_mpv()) return 0;
    setlocale(LC_NUMERIC, "C"); // GTK may have set a decimal comma
    player = api.create();
    if (!player) return 0;
#define OPT(k, v) if (api.set_option_string(player, k, v) < 0) goto fail
    OPT("config", "no");
    OPT("load-scripts", "no");
    OPT("terminal", "no");
    OPT("ytdl", *format ? "yes" : "no");
    if (*format) { OPT("ytdl-format", format); }
    OPT("network-timeout", "12");
    OPT("tls-verify", "yes");
    OPT("demuxer-max-bytes", nano ? "2MiB" : "6MiB");
    OPT("demuxer-max-back-bytes", nano ? "128KiB" : "1MiB");
    OPT("vd-lavc-threads", single_thread ? "1" : "2");
    if (headless) {
        OPT("vo", "null");
        OPT("ao", "null");
    } else if (wid) {
        int64_t id = (int64_t)wid;
        if (api.set_option(player, "wid", MPV_FORMAT_INT64, &id) < 0) goto fail;
        OPT("vo", "x11");
    } else {
        OPT("input-default-bindings", "yes");
        OPT("input-vo-keyboard", "yes");
        OPT("osc", "yes");
    }
    if (audio) { OPT("vid", "no"); }
    if (*companion) {
        // A URL can contain the platform path separator. Supply a single
        // typed array entry, never a delimited CLI option string.
        mpv_node entry = { .u.string = (char *)companion, .format = MPV_FORMAT_STRING };
        mpv_node_list items = { .num = 1, .values = &entry };
        mpv_node array = { .u.list = &items, .format = MPV_FORMAT_NODE_ARRAY };
        if (api.set_option(player, "audio-files", MPV_FORMAT_NODE, &array) < 0) goto fail;
    }
    if (ms) {
        char seconds[40];
        snprintf(seconds, sizeof seconds, "%.3f", ms / 1000.0);
        OPT("start", seconds);
    }
    if (api.initialize(player) < 0) goto fail;
    const char *args[] = {"loadfile", url, "replace", NULL};
    if (api.command_async(player, 0, args) >= 0) return 1;
fail:
    vt_player_stop();
    return 0;
}

// 1 = started, 2 = EOF, 3 = user quit, -1 = load/decode failed
int vt_player_poll(int wait_ms) {
    if (!player) return 0;
    for (;;) {
        mpv_event *e = api.wait_event(player, wait_ms / 1000.0);
        wait_ms = 0;
        if (e->event_id == MPV_EVENT_NONE) return 0;
        if (e->event_id == MPV_EVENT_FILE_LOADED) return 1;
        if (e->event_id == MPV_EVENT_SHUTDOWN) return 3;
        if (e->event_id == MPV_EVENT_COMMAND_REPLY && e->reply_userdata == 0 && e->error < 0) return -1;
        if (e->event_id == MPV_EVENT_END_FILE) {
            mpv_event_end_file *end = e->data;
            if (end->reason == MPV_END_FILE_REASON_REDIRECT) continue;
            if (end->reason == MPV_END_FILE_REASON_ERROR) return -1;
            return end->reason == MPV_END_FILE_REASON_EOF ? 2 : 3;
        }
    }
}

uint64_t vt_time(int duration) {
    double seconds = 0;
    if (player && api.get_property(player, duration ? "duration" : "time-pos",
            MPV_FORMAT_DOUBLE, &seconds) == 0 && seconds > 0 && seconds < 1e10)
        return (uint64_t)(seconds * 1000);
    return 0;
}

void vt_control(const char *command, const char *arg, const char *mode) {
    const char *args[] = {command, arg, *mode ? mode : NULL, NULL};
    if (player) api.command_async(player, 1, args);
}
