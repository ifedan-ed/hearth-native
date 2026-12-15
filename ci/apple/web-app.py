#!/usr/bin/env python3
"""ci/apple/web-app.py ORIGIN DIR - Hearth's web app as ORIGIN serves it,
into DIR, for the stand-in's --web (core/crates/standin/src/web.rs): the
budgets time the web reader on the same simulator as the native one.

  - DIR/index.html: ORIGIN's page as anyone signed out gets it (Hearth
    writes its boot data into it; the stand-in swaps in demo's);
  - DIR/assets/: every built file the app can load. The page names the
    entry and its first chunks; each script and stylesheet names the
    chunks, styles, fonts, pictures and WebAssembly it loads, by their
    hashed names (Vite's "name-HASH.ext"). Those names are followed until
    no new one turns up, so the lazily loaded screens (the Library, the
    reader, the book view) come with the rest.

Only the files' bytes are fetched: nothing here is built, and the
timing that follows runs against the stand-in on this machine alone.

Fails (exit 1, saying which) when the page or any named file cannot be
fetched: a job never times an app with a piece missing. Prints the
entry's name, the files' count and size: the web build that was timed.
"""
import concurrent.futures
import os
import re
import sys
import urllib.request

origin, out = sys.argv[1].rstrip("/"), sys.argv[2]
os.makedirs(os.path.join(out, "assets"), exist_ok=True)

# A built file's name as Vite writes it: a name, a dash, a hash of eight
# or more letters, digits, "_" or "-", an extension. Plain names in the
# code ("debugger.mjs", a library's own file names) are no built files
# and are not followed.
BUILT = re.compile(rb"assets/([\w.~-]+-[\w-]{8,}\.[a-z0-9]+)\b")
# A chunk named relatively from inside another ("./Reader-AbCd1234.js").
RELATIVE = re.compile(rb"\./([\w.~-]+-[\w-]{8,}\.[a-z0-9]+)\b")


def fetch(path):
    req = urllib.request.Request(origin + path, headers={"User-Agent": "hearth-native-ci"})
    try:
        with urllib.request.urlopen(req, timeout=60) as r:
            return r.read()
    except OSError as e:
        # The address with the reason (urllib's own leaves the address out).
        sys.exit(f"web-app: {origin}{path}: {e}")


def names_in(data):
    return {m.decode() for m in BUILT.findall(data)} | {m.decode() for m in RELATIVE.findall(data)}


page = fetch("/")
if b'<script id="boot"' not in page:
    sys.exit(f"web-app: {origin}/ is not Hearth's page (no boot element)")
with open(os.path.join(out, "index.html"), "wb") as f:
    f.write(page)
entry = re.search(rb'<script type="module"[^>]*src="/assets/([^"]+)"', page)
if not entry:
    sys.exit(f"web-app: {origin}/ names no entry script")

have, todo = set(), names_in(page)
total = 0
with concurrent.futures.ThreadPoolExecutor(max_workers=12) as pool:
    while todo:
        batch = sorted(todo - have)
        have |= set(batch)
        todo = set()
        for name, data in zip(batch, pool.map(lambda n: fetch("/assets/" + n), batch)):
            with open(os.path.join(out, "assets", name), "wb") as f:
                f.write(data)
            total += len(data)
            if name.endswith((".js", ".mjs", ".css")):
                todo |= names_in(data)
print(f"web-app: {origin}: entry {entry.group(1).decode()}, {len(have)} files, {total / 1e6:.1f} MB")
