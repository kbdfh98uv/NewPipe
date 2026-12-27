// SPDX-License-Identifier: GPL-3.0-or-later
globalThis.apiVersion = 1;
function payload(cmd, arg) {
    const context = {client: {
        clientName: "WEB", clientVersion: "2.20250620.01.00", hl: "es"
    }};
    switch (cmd) {
        case "search": return JSON.stringify({context, query: arg});
        case "info": return JSON.stringify({context, videoId: arg});
        case "channel": return JSON.stringify({context, browseId: arg, params: "EgZ2aWRlb3PyBgQKAjoA"});
    }
    throw Error("Unknown command");
}
function mapResponse(cmd, json) { return json; }
