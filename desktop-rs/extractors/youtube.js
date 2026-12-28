// SPDX-License-Identifier: GPL-3.0-or-later
globalThis.apiVersion = 1;
function payload(cmd, arg) {
    const context = {client: {
        clientName: "WEB", clientVersion: "2.20250620.01.00", hl: "es"
    }};
    switch (cmd) {
        case "search": return JSON.stringify({context, query: arg});
        // The WEB client returns no direct links. VISIONOS does (from yt-dlp).
        case "info": return JSON.stringify({
            context: {client: {
                clientName: "VISIONOS", clientVersion: "1.02",
                deviceMake: "Apple", deviceModel: "RealityDevice17,1",
                userAgent: "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15",
                osName: "visionOS", osVersion: "26.5.23O471", hl: "es"
            }},
            videoId: arg,
            playbackContext: {
                contentPlaybackContext: {html5Preference: "HTML5_PREF_WANTS"}
            },
            contentCheckOk: true, racyCheckOk: true
        });
        case "channel": return JSON.stringify({context, browseId: arg, params: "EgZ2aWRlb3PyBgQKAjoA"});
    }
    throw Error("Unknown command");
}
function mapResponse(cmd, json) { return json; }
