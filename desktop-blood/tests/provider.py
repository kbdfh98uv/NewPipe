"""Offline subset of Invidious for repeatable CLI/desktop checks."""
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import sys
from urllib.parse import urlsplit, parse_qs


class Provider(SimpleHTTPRequestHandler):
    def do_GET(self):
        u = urlsplit(self.path)
        args = parse_qs(u.query)
        path = u.path
        if path in ("/thumb.jpg", "/sample.mp4", "/short.mp4", "/sound.m4a", "/smaller.mp4", "/test.vtt"):
            return super().do_GET()
        row = dict(videoId="vt_test", author="VoltTube Lab", authorId="UCdemo",
                   title="Prueba de vídeo local", lengthSeconds=10,
                   videoThumbnails=[dict(url="/thumb.jpg", width=320)],
                   publishedText="Hace 2 días")
        if path == "/api/v1/search":
            if args.get("q") == ["error"]:
                self.send_error(503)
                return
            page = int(args["page"][0])
            value = [row, dict(row, videoId="second", title="Segunda prueba")] if page == 1 else []
        elif path == "/api/v1/channels/UCdemo":
            value = dict(author="VoltTube Lab", latestVideos=[row], description="Canal de prueba")
        elif path == "/api/v1/playlists/PLdemo":
            value = dict(title="Lista local", videos=[row])
        elif path.startswith("/api/v1/videos/"):
            value = dict(row, videoId=path.split("/")[-1],
                         description="Vídeo de prueba generado localmente con FFmpeg.",
                         formatStreams=[dict(type="video/mp4", qualityLabel="180p", url="/sample.mp4")])
            if path.endswith("/vt_test"):
                value["formatStreams"].append(dict(type="video/mp4", height=144, url="/smaller.mp4"))
                value["captions"] = [dict(label="Español", url="/test.vtt")]
            if path.endswith("/retry"):
                value["formatStreams"] = [dict(type="video/mp4", height=480, url="/missing.mp4"),
                                          dict(type="video/mp4", height=360, url="/short.mp4")]
            if path.endswith("/pair"):
                value["formatStreams"] = []
                value["adaptiveFormats"] = [dict(type="video/mp4", height=180, url="/short.mp4"),
                                            dict(type="audio/mp4", url="/sound.m4a")]
        elif path == "/api/v1/comments/vt_test":
            value = dict(comments=[dict(author="Ana", content="Comentario de prueba", likeCount=3)])
        else:
            self.send_error(404)
            return
        data = json.dumps(value, ensure_ascii=False).encode()
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)


if __name__ == "__main__":
    httpd = ThreadingHTTPServer(("127.0.0.1", 0), Provider)
    Path(sys.argv[1]).write_text(f"http://127.0.0.1:{httpd.server_port}")
    httpd.serve_forever()
