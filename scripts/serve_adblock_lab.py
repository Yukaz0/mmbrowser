#!/usr/bin/env python3
"""serve_adblock_lab.py - local test server for the --lab-adblock lab.

Serves three nearly identical pages from in-memory strings. Each page
loads <script src="blocked.js"> (the deterministic filter rule targets
exactly this URL on 127.0.0.1) plus real ad-network script tags on the
third page. blocked.js sets window.__loaded = 'loaded' when it runs.

Usage: serve_adblock_lab.py [port]   (default 8099)
"""
import http.server
import sys

PORT = int(sys.argv[1]) if len(sys.argv) > 1 else 8099

PAGE = """<!doctype html><meta charset=utf-8><title>lab @@NAME@@</title>
<script>
window.onerror = function(m){ window.__pageError = String(m); };
</script>
<script src="/blocked.js"></script>
@@EXTRA@@
<p>lab page @@NAME@@</p>
"""

EXTRA3 = """
<script src="https://pagead2.googlesyndication.com/pagead/js/adsbygoogle.js"></script>
<script src="https://securepubads.g.doubleclick.net/tag/js/gpt.js"></script>
"""


def make(name: str, extra: str) -> bytes:
    return PAGE.replace("@@NAME@@", name).replace("@@EXTRA@@", extra).encode()


PAGES = {
    "/t1.html": make("one", ""),
    "/t2.html": make("two", ""),
    "/t3.html": make("three", EXTRA3),
}

BLOCKED_JS = b"window.__loaded = 'loaded';\n"


class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/blocked.js":
            body, ctype = BLOCKED_JS, "application/javascript"
        elif self.path in PAGES:
            body, ctype = PAGES[self.path], "text/html; charset=utf-8"
        else:
            self.send_error(404)
            return
        self.send_response(200)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, format, *args):  # noqa: A002 - stdlib signature
        sys.stderr.write("%s - %s\n" % (self.address_string(), format % args))


if __name__ == "__main__":
    http.server.HTTPServer(("127.0.0.1", PORT), H).serve_forever()
