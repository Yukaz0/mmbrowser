#!/usr/bin/env python3
"""fixture_server.py - Local HTTP fixture server for mmbrowser acceptance & memory tests.

Provides:
- /: Simple root page
- /long.html: Tall page for scroll and resume tests (height 4000px)
- /long2.html: Second tall page for multi-tab tests
- /t1.html, /t2.html, /t3.html, /blocked.js: Adblock test fixtures
- /busy.html: Main-thread spin page (7.6 close-during-suspend lab)
- /perms.html: getUserMedia/getDisplayMedia/geolocation/Notification buttons (9.1)
- /source.html: inline script + unique marker for the 9.13 view-source lab
- /data.html: sets a cookie and localStorage (9.8 clear-data lab)
- /download/<name>: Attachment download endpoint with Content-Disposition
- /slow/<name>: 20MB attachment streamed slowly (~6s) for cancel/retry labs (9.2)

Usage: fixture_server.py [PORT] [--tls CERT KEY]   (--tls serves HTTPS, 9.7 lab)
"""
import http.server
import socket
import ssl
import sys
import time

LONG_HTML = """<!doctype html>
<html>
<head>
<meta charset="utf-8">
<title>Long Test Page</title>
<style>
  body { margin: 0; background: #222; color: #eee; font-family: system-ui; }
  .section { height: 800px; padding: 20px; border-bottom: 1px solid #444; }
</style>
</head>
<body>
  <div class="section" id="s1"><h1>Section 1 - Top</h1><p>Start of content</p></div>
  <div class="section" id="s2"><h1>Section 2</h1><p>Scroll target ~1500px</p></div>
  <div class="section" id="s3"><h1>Section 3</h1><p>Mid content</p></div>
  <div class="section" id="s4"><h1>Section 4</h1><p>Deep content</p></div>
  <div class="section" id="s5"><h1>Section 5 - Bottom</h1><p>End of content</p></div>
</body>
</html>
""".encode("utf-8")

LONG2_HTML = """<!doctype html>
<html>
<head>
<meta charset="utf-8">
<title>Long Test Page 2</title>
<style>
  body { margin: 0; background: #1a1a1a; color: #ddd; font-family: system-ui; }
  .section { height: 800px; padding: 20px; border-bottom: 1px solid #333; }
</style>
</head>
<body>
  <div class="section"><h1>Long Page 2 - Section 1</h1></div>
  <div class="section"><h1>Long Page 2 - Section 2</h1></div>
  <div class="section"><h1>Long Page 2 - Section 3</h1></div>
  <div class="section"><h1>Long Page 2 - Section 4</h1></div>
</body>
</html>
""".encode("utf-8")

ROOT_HTML = b"<!doctype html><html><head><title>Root</title></head><body><h1>mmbrowser fixture root</h1></body></html>"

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
    return PAGE.replace("@@NAME@@", name).replace("@@EXTRA@@", extra).encode("utf-8")

PAGES = {
    "/t1.html": make("one", ""),
    "/t2.html": make("two", ""),
    "/t3.html": make("three", EXTRA3),
}

# 9.13: --lab-view-source asserts the script is shown as text and never runs in the source tab.
SOURCE_HTML = b"""<!doctype html><meta charset=utf-8><title>src fixture</title>
<script>document.title='pwned'</script>
<p>MMB-SRC-MARKER-7f3a91</p>
"""

# 9.14: --lab-reader. The page script rewrites document.title; nav text must not reach the reader.
READER_HTML = b"""<!doctype html><meta charset=utf-8><title>reader fixture</title>
<script>document.title='pwned'</script>
<nav><ul><li>MMB-NAV-JUNK-22b8</li></ul></nav>
<article><h1>Reader Fixture Article</h1>
<p>MMB-READER-MARKER-5c1d04 """ + b"lorem ipsum dolor sit amet " * 12 + b"""</p>
<p>Second paragraph <b>bold</b> text.</p>
<img src="http://127.0.0.1:1/x.png" onerror="document.title='pwned'">
</article>
"""

# 9.14: no <article>/<main> and too little text -> "no article" notice.
NOARTICLE_HTML = b"""<!doctype html><meta charset=utf-8><title>no article</title>
<p>short</p>
"""

# 9.15: --lab-dark. Light page (no color-scheme, white default background).
LIGHT_HTML = b"""<!doctype html><meta charset=utf-8><title>light page</title>
<p>light page</p>
"""

BLOCKED_JS = b"window.__loaded = 'loaded';\n"

# 7.6: blocks the renderer main thread so evaluate_javascript() cannot resolve
# until the 2 s capture timeout; the lab closes the tab inside that window.
BUSY_HTML = b"""<!doctype html><meta charset=utf-8><title>busy lab</title>
<script>const t0 = Date.now(); while (Date.now() - t0 < 8000) {}</script>
<p>busy page</p>
"""


# 9.1 site permissions: lab-perms drives these functions via run_javascript.
PERMS_HTML = b"""<!doctype html><meta charset=utf-8><title>ready</title>
<button onclick="runCam()">cam</button> <button onclick="runAV()">cam+mic</button>
<button onclick="runScreen()">screen</button> <button onclick="runGeo()">geo</button>
<button onclick="runNotif()">notif</button> <button onclick="showNotif()">show</button>
<script>
window.__log=[];function t(x){window.__log.push(x);document.title=x;console.log(x)}
function run(tag,p){t(tag+':pending');p.then(function(){t(tag+':ok')},function(e){t(tag+':err:'+e.name)})}
function runCam(){run('cam',navigator.mediaDevices.getUserMedia({video:true}))}
function runAV(){run('av',navigator.mediaDevices.getUserMedia({audio:true,video:true}))}
function runScreen(){run('scr',navigator.mediaDevices.getDisplayMedia({video:true}))}
function runGeo(){t('geo:pending');navigator.geolocation.getCurrentPosition(function(){t('geo:ok')},function(e){t('geo:err:'+e.code)})}
function runNotif(){t('notif:pending');Notification.requestPermission().then(function(r){t('notif:'+r)})}
function showNotif(){new Notification('mmb',{body:'hello'});t('shown')}
</script>
"""


DATA_HTML = b"""<!doctype html><meta charset=utf-8><title>data</title>
<script>localStorage.setItem('mmb','1');document.cookie='mmb=1; path=/; max-age=3600';</script>
<p>data page</p>
"""


# 10.12/10.13: --lab-scheme-guard. Links and helpers a hostile page would use; the lab clicks them.
SCHEME_HTML = b"""<!doctype html><meta charset=utf-8><title>scheme</title>
<a id=a_file target=_blank href="file:///etc/passwd">file blank</a>
<a id=a_mail href="mailto:x@y.test">mail</a>
<a id=a_attach href="mailto:x@y.test?attach=/etc/passwd">attach</a>
<a id=a_tel href="TEL:+15550100">tel</a>
<script>
function openFile(){ window.open('file:///etc/passwd'); }
function gotoData(){ location = 'data:text/html,<title>pwned</title>'; }
function gotoFile(){ location = 'file:///etc/hostname'; }
var got = [];
onmessage = function(e){ got.push(e.origin); e.source.postMessage('done', '*'); };
function login(blank){
  var u = 'http://localhost:' + location.port + '/popup.html', size = 'width=480,height=600';
  if (blank) { window.open('', 'login', size).location = u; } else { window.open(u, 'login', size); }
}
function mailLater(ms){ setTimeout(function(){ location = 'mailto:x@y.test'; }, ms); }
</script>
"""


# A sign-in window: tells the page that opened it, and closes itself when that page answers.
POPUP_HTML = b"""<!doctype html><meta charset=utf-8><title>popup</title>
<script>
onmessage = function(){ close(); };
setTimeout(function(){ opener.postMessage('token', '*'); }, 1500);
</script>
"""


class FixtureHandler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        path = self.path.split("?")[0]
        if path in ("/", "/index.html"):
            self.send_content(ROOT_HTML, "text/html; charset=utf-8")
        elif path == "/long.html":
            self.send_content(LONG_HTML, "text/html; charset=utf-8")
        elif path == "/long2.html":
            self.send_content(LONG2_HTML, "text/html; charset=utf-8")
        elif path == "/3p.html":
            # Third-party cookie probe (10.3): the localhost image sets cookie tp=1.
            self.send_content(
                b"<title>3p</title><script>document.write('<img src=\"http://localhost:'"
                b"+location.port+'/3p-set\">')</script>",
                "text/html; charset=utf-8",
            )
        elif path == "/3p-set":
            body = b"GIF89a\x01\x00\x01\x00\x00\x00\x00;"
            self.send_response(200)
            self.send_header("Set-Cookie", "tp=1; Path=/; Max-Age=3600")
            self.send_header("Content-Type", "image/gif")
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        elif path == "/echo-cookie":
            c = self.headers.get("Cookie", "").encode()
            self.send_content(b"<title>cookie[" + c + b"]</title>", "text/html; charset=utf-8")
        elif path == "/blocked.js":
            self.send_content(BLOCKED_JS, "application/javascript")
        elif path == "/perms.html":
            self.send_content(PERMS_HTML, "text/html; charset=utf-8")
        elif path == "/data.html":
            self.send_content(DATA_HTML, "text/html; charset=utf-8")
        elif path == "/source.html":
            self.send_content(SOURCE_HTML, "text/html; charset=utf-8")
        elif path == "/reader.html":
            self.send_content(READER_HTML, "text/html; charset=utf-8")
        elif path == "/noarticle.html":
            self.send_content(NOARTICLE_HTML, "text/html; charset=utf-8")
        elif path == "/light.html":
            self.send_content(LIGHT_HTML, "text/html; charset=utf-8")
        elif path == "/popup.html":
            self.send_content(POPUP_HTML, "text/html; charset=utf-8")
        elif path == "/scheme.html":
            self.send_content(SCHEME_HTML, "text/html; charset=utf-8")
        elif path == "/busy.html":
            self.send_content(BUSY_HTML, "text/html; charset=utf-8")
        elif path == "/iframe-js.html":
            port = self.server.server_port
            body = (
                f"<!doctype html><meta charset=utf-8><title>iframe-host</title>"
                f'<iframe src="http://localhost:{port}/"></iframe>'
                f"<script>document.title='js-ran'</script>"
            ).encode("utf-8")
            self.send_content(body, "text/html; charset=utf-8")
        elif path in PAGES:
            self.send_content(PAGES[path], "text/html; charset=utf-8")
        elif path.startswith("/download/"):
            fname = path[len("/download/"):]
            body = f"Download payload for {fname}\n".encode("utf-8")
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Disposition", f'attachment; filename="{fname}"')
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
        elif path.startswith("/slow/"):
            fname = path[len("/slow/"):]
            chunk, total = b"x" * 65536, 20 * 1024 * 1024
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Disposition", f'attachment; filename="{fname}"')
            self.send_header("Content-Length", str(total))
            self.end_headers()
            try:
                for _ in range(total // len(chunk)):
                    self.wfile.write(chunk)
                    time.sleep(0.02)
            except (BrokenPipeError, ConnectionResetError):
                pass  # client cancelled
        else:
            self.send_error(404, "Not Found")

    def send_content(self, body: bytes, ctype: str):
        self.send_response(200)
        self.send_header("Content-Type", ctype)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, format, *args):
        sys.stderr.write("%s - %s\n" % (self.address_string(), format % args))


def run_server(port: int, tls=None):
    server = http.server.ThreadingHTTPServer(("127.0.0.1", port), FixtureHandler)
    if tls:
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ctx.load_cert_chain(*tls)
        server.socket = ctx.wrap_socket(server.socket, server_side=True)
    actual_port = server.server_port
    print(f"READY port={actual_port}", flush=True)
    server.serve_forever()


if __name__ == "__main__":
    args = sys.argv[1:]
    tls = None
    if "--tls" in args:
        i = args.index("--tls")
        tls = (args[i + 1], args[i + 2])
        del args[i:i + 3]
    run_server(int(args[0]) if args else 8099, tls)
