#!/usr/bin/env python3
"""The live walk's two temporary accounts made ready, over Hearth's API.

    seed.py seed ENV_FILE     signs both accounts in (app sessions), puts
                              the walk's files into the first account's
                              /Walk and the second's share to the first,
                              and writes ENV_FILE: one NAME=value line per
                              value the flows read (maestro -e)
    seed.py sweep             removes what a walk left in both accounts
                              (files, notes, tasks, Copilot chats), so a
                              second walk starts as the first did

The accounts come from the environment, never from arguments:
HN_LIVE_ORIGIN, HN_LIVE_USER, HN_LIVE_PASSWORD (the account the app signs
in as) and HN_LIVE_USER_B, HN_LIVE_PASSWORD_B (the other person: shares
with the first, is shared with, is written to in Talk). Both are made for
the walk and deleted after it; never a real person's.

Only the standard library: it runs on the walk's workers as they are.
The files are made here (no fixtures in the repository): a text file, a
Markdown file, a picture, a drawing, a PDF of two pages, an EPUB of two
chapters, and Office's three kinds made by Hearth itself (office-new).
"""
import io
import json
import os
import random
import string
import struct
import sys
import urllib.error
import urllib.parse
import urllib.request
import zipfile
import zlib

ORIGIN = os.environ["HN_LIVE_ORIGIN"].rstrip("/")
API = ORIGIN + "/api/v1"


class Refused(Exception):
    """Hearth answered a call with an error status."""

    def __init__(self, status, body):
        super().__init__(f"{status}: {body[:300]}")
        self.status = status


def call(method, path, token=None, body=None, raw=None, query=None):
    """One API call; the answer's JSON (None for an empty answer)."""
    url = API + path
    if query:
        url += "?" + urllib.parse.urlencode(query)
    headers = {"X-Hearth-Client": "app", "X-Hearth-App": "walk/1"}
    data = None
    if body is not None:
        data = json.dumps(body).encode()
        headers["Content-Type"] = "application/json"
    if raw is not None:
        data = raw
        headers["Content-Type"] = "application/octet-stream"
    if token:
        headers["Authorization"] = "Bearer " + token
    req = urllib.request.Request(url, data=data, method=method, headers=headers)
    try:
        with urllib.request.urlopen(req, timeout=60) as r:
            text = r.read()
    except urllib.error.HTTPError as e:
        raise Refused(e.code, e.read().decode(errors="replace")) from None
    return json.loads(text) if text else None


def sign_in(user, password):
    """An app session for the account: its token and its user id."""
    boot = call("POST", "/auth/signin", body={"login": user, "password": password})
    return boot["token"], boot["user"]["id"], boot["user"]["displayName"]


# --- The files ---------------------------------------------------------------

def png(width, height):
    """A picture: a diagonal gradient with a white square, as PNG."""
    rows = bytearray()
    for y in range(height):
        rows.append(0)
        for x in range(width):
            inside = width // 3 < x < 2 * width // 3 and height // 3 < y < 2 * height // 3
            rows += bytes((255, 255, 255) if inside else (40 + 200 * x // width, 90, 60 + 180 * y // height))

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    head = struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", head) + chunk(b"IDAT", zlib.compress(bytes(rows), 9)) + chunk(b"IEND", b"")


SVG = b"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 240 160" width="240" height="160">
  <rect width="240" height="160" fill="#f4f1ea"/>
  <circle cx="80" cy="80" r="48" fill="#0082c9"/>
  <rect x="130" y="40" width="80" height="80" rx="10" fill="#e9a23b"/>
  <text x="120" y="150" font-family="sans-serif" font-size="14" text-anchor="middle" fill="#222">Walk drawing</text>
</svg>
"""


def pdf(pages):
    """A PDF with one page per string, each drawn in Helvetica."""
    objects = []

    def add(body):
        objects.append(body)
        return len(objects)

    font = add(b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>")
    kids = []
    pages_id = len(objects) + 2 * len(pages) + 1
    for text in pages:
        stream = f"BT /F1 24 Tf 72 720 Td ({text}) Tj ET".encode()
        content = add(b"<< /Length %d >>\nstream\n" % len(stream) + stream + b"\nendstream")
        kids.append(add(b"<< /Type /Page /Parent %d 0 R /MediaBox [0 0 612 792] /Contents %d 0 R /Resources << /Font << /F1 %d 0 R >> >> >>" % (pages_id, content, font)))
    assert add(b"<< /Type /Pages /Kids [" + b" ".join(b"%d 0 R" % k for k in kids) + b"] /Count %d >>" % len(kids)) == pages_id
    catalog = add(b"<< /Type /Catalog /Pages %d 0 R >>" % pages_id)
    out = bytearray(b"%PDF-1.4\n")
    offsets = []
    for i, body in enumerate(objects, 1):
        offsets.append(len(out))
        out += b"%d 0 obj\n" % i + body + b"\nendobj\n"
    xref = len(out)
    out += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objects) + 1)
    for o in offsets:
        out += b"%010d 00000 n \n" % o
    out += b"trailer\n<< /Size %d /Root %d 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (len(objects) + 1, catalog, xref)
    return bytes(out)


def guide_pdf(chapters):
    """A PDF of one page per (title, words) chapter, with its contents (an
    outline of the titles) and, on the first page, a link to the last."""
    n = len(chapters)
    # Object numbers: font 1; per page its content and page; pages, the
    # link, the outline and its items, the catalog.
    font = 1
    content = [2 + 2 * i for i in range(n)]
    page = [3 + 2 * i for i in range(n)]
    pages = 2 + 2 * n
    link = pages + 1
    outline = link + 1
    items = [outline + 1 + i for i in range(n)]
    catalog = items[-1] + 1
    bodies = {font: b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>"}
    for i, (title, words) in enumerate(chapters):
        text = f"BT /F1 24 Tf 72 720 Td ({title}) Tj ET BT /F1 14 Tf 72 680 Td ({words}) Tj ET"
        if i == 0:
            text += f" BT /F1 14 Tf 72 620 Td (Go to {chapters[-1][0]}) Tj ET"
        stream = text.encode()
        bodies[content[i]] = b"<< /Length %d >>\nstream\n" % len(stream) + stream + b"\nendstream"
        annots = b" /Annots [%d 0 R]" % link if i == 0 else b""
        bodies[page[i]] = (b"<< /Type /Page /Parent %d 0 R /MediaBox [0 0 612 792] /Contents %d 0 R"
                           b" /Resources << /Font << /F1 %d 0 R >> >>%s >>" % (pages, content[i], font, annots))
    bodies[pages] = b"<< /Type /Pages /Kids [" + b" ".join(b"%d 0 R" % k for k in page) + b"] /Count %d >>" % n
    bodies[link] = b"<< /Type /Annot /Subtype /Link /Rect [66 610 320 640] /Border [0 0 0] /Dest [%d 0 R /Fit] >>" % page[-1]
    bodies[outline] = b"<< /Type /Outlines /First %d 0 R /Last %d 0 R /Count %d >>" % (items[0], items[-1], n)
    for i, (title, _) in enumerate(chapters):
        near = (b" /Prev %d 0 R" % items[i - 1] if i else b"") + (b" /Next %d 0 R" % items[i + 1] if i + 1 < n else b"")
        bodies[items[i]] = b"<< /Title (%s) /Parent %d 0 R%s /Dest [%d 0 R /Fit] >>" % (title.encode(), outline, near, page[i])
    bodies[catalog] = b"<< /Type /Catalog /Pages %d 0 R /Outlines %d 0 R /PageMode /UseOutlines >>" % (pages, outline)
    out = bytearray(b"%PDF-1.4\n")
    offsets = []
    for k in range(1, catalog + 1):
        offsets.append(len(out))
        out += b"%d 0 obj\n" % k + bodies[k] + b"\nendobj\n"
    xref = len(out)
    out += b"xref\n0 %d\n0000000000 65535 f \n" % (catalog + 1)
    for o in offsets:
        out += b"%010d 00000 n \n" % o
    out += b"trailer\n<< /Size %d /Root %d 0 R >>\nstartxref\n%d\n%%%%EOF\n" % (catalog + 1, catalog, xref)
    return bytes(out)


def epub(title, chapters):
    """An EPUB 3 of the chapters (title, paragraphs) given."""
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, "w") as z:
        z.writestr(zipfile.ZipInfo("mimetype"), "application/epub+zip", zipfile.ZIP_STORED)
        z.writestr("META-INF/container.xml", """<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>""")
        items = "".join(f'<item id="c{i}" href="c{i}.xhtml" media-type="application/xhtml+xml"/>' for i in range(len(chapters)))
        spine = "".join(f'<itemref idref="c{i}"/>' for i in range(len(chapters)))
        z.writestr("OEBPS/content.opf", f"""<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="id">urn:uuid:5b0c7c1e-walk-4a55-9d2a-000000000001</dc:identifier>
    <dc:title>{title}</dc:title><dc:language>en</dc:language><dc:creator>Walk Author</dc:creator>
    <meta property="dcterms:modified">2026-01-01T00:00:00Z</meta>
  </metadata>
  <manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>{items}</manifest>
  <spine>{spine}</spine>
</package>""")
        links = "".join(f'<li><a href="c{i}.xhtml">{name}</a></li>' for i, (name, _) in enumerate(chapters))
        z.writestr("OEBPS/nav.xhtml", f"""<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>{title}</title></head>
<body><nav epub:type="toc"><ol>{links}</ol></nav></body></html>""")
        for i, (name, paragraphs) in enumerate(chapters):
            body = "".join(f"<p>{p}</p>" for p in paragraphs)
            z.writestr(f"OEBPS/c{i}.xhtml", f"""<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>{name}</title></head><body><h1>{name}</h1>{body}</body></html>""")
    return buf.getvalue()


def upload(token, path, data):
    call("PUT", "/files/content", token, raw=data, query={"path": path, "overwrite": "true"})


def mkdir(token, path):
    try:
        call("POST", "/files/folder", token, body={"path": path})
    except Refused as e:
        if e.status != 409:
            raise


PARAGRAPH = "The lighthouse keeper counted the ships as they passed, one after another, until the fog came in from the sea."


def seed(env_file):
    a, a_id, a_name = sign_in(os.environ["HN_LIVE_USER"], os.environ["HN_LIVE_PASSWORD"])
    b, b_id, b_name = sign_in(os.environ["HN_LIVE_USER_B"], os.environ["HN_LIVE_PASSWORD_B"])

    mkdir(a, "/Walk")
    mkdir(a, "/Walk/Inner")
    mkdir(a, "/Walk/Target")
    upload(a, "/Walk/Readme.txt", b"The walk's text file.\nSecond line.\n")
    # Markdown as plain text, to copy from the viewer and paste into a note.
    upload(a, "/Walk/Table.txt", b"Pasted table\n\n| City | Nights |\n| --- | --- |\n| Lagos | 2 |\n| Accra | 3 |\n")
    upload(a, "/Walk/Outline.md", b"# Outline\n\n- first point\n- second point\n\n**Bold** and _italic_.\n")
    upload(a, "/Walk/Picture.png", png(480, 320))
    upload(a, "/Walk/Drawing.svg", SVG)
    upload(a, "/Walk/Paper.pdf", pdf(["Walk paper, page one", "Walk paper, page two"]))
    # A form locked against changes, to sign in its own field
    # (fixtures/make-locked-form.py made it from nothing).
    here = os.path.dirname(os.path.abspath(__file__))
    with open(os.path.join(here, "fixtures", "locked-form.pdf"), "rb") as f:
        upload(a, "/Walk/Locked form.pdf", f.read())
    # Contents and a link inside, for the PDF screen's Contents and Back.
    upload(a, "/Walk/Guide.pdf", guide_pdf([("Harbour", "Ships at dawn."), ("Market", "Fruit and fish."),
                                            ("Lighthouse", "The keeper's log.")]))
    upload(a, "/Walk/Story.epub", epub("Walk Story", [("The Harbour", [PARAGRAPH] * 30), ("The Fog", [PARAGRAPH] * 30)]))
    upload(a, "/Walk/Inner/Deep.txt", b"A file one folder down.\n")
    upload(a, "/Walk/Movable.txt", b"This file is moved by the walk.\n")
    upload(a, "/Walk/Renamable.txt", b"This file is renamed by the walk.\n")
    upload(a, "/Walk/Deletable.txt", b"This file is deleted by the walk.\n")
    # An audiobook in the Library (Hearth's reader plays them since
    # 2026-12-11; fixtures/tale.m4b, two seconds of a tone): opened in the
    # reader as the web would, so the Library lists it.
    with open(os.path.join(here, "fixtures", "tale.m4b"), "rb") as f:
        upload(a, "/Walk/Tale.m4b", f.read())
    tale = next(c for c in call("GET", "/files/list", a, query={"path": "/Walk"})["children"] if c["name"] == "Tale.m4b")
    call("POST", f"/reader/{tale['id']}/open", a, body={})
    for kind, name in (("document", "Report"), ("spreadsheet", "Budget"), ("presentation", "Slides")):
        try:
            call("POST", "/office/new", a, body={"folder": "/Walk", "kind": kind, "name": name})
        except Refused as e:
            if e.status != 409:
                raise

    # The other person's folder, shared with the first (With you).
    mkdir(b, "/From Beta")
    upload(b, "/From Beta/Hello.txt", b"Shared by the walk's second account.\n")
    try:
        call("POST", "/shares", b, body={"path": "/From Beta", "type": "user", "withId": a_id, "permissions": 1})
    except Refused as e:
        if e.status != 409:
            raise

    values = {
        "ORIGIN": ORIGIN,
        "HOST": ORIGIN.split("://", 1)[1],
        "USER_A": os.environ["HN_LIVE_USER"],
        "PASSWORD_A": os.environ["HN_LIVE_PASSWORD"],
        "NAME_A": a_name,
        "TOKEN_A": a,
        "ID_A": str(a_id),
        "USER_B": os.environ["HN_LIVE_USER_B"],
        "PASSWORD_B": os.environ["HN_LIVE_PASSWORD_B"],
        "NAME_B": b_name,
        "TOKEN_B": b,
        "ID_B": str(b_id),
        # A word of this run, in the messages the walk acts on: the direct
        # chat with the other account outlives a run (a pair keeps it), so
        # an earlier run's "Act on me" (or its quote) is in it too.
        "RUN": "".join(random.choice(string.ascii_lowercase) for _ in range(5)),
    }
    old = os.umask(0o077)
    try:
        with open(env_file, "w") as f:
            for k, v in values.items():
                f.write(f"{k}={v}\n")
    finally:
        os.umask(old)
    print(f"seeded: {len(call('GET', '/files/list', a, query={'path': '/Walk'})['children'])} items in /Walk")


def sweep():
    """Everything a walk made, removed from both accounts."""
    for user, password in ((os.environ["HN_LIVE_USER"], os.environ["HN_LIVE_PASSWORD"]),
                           (os.environ["HN_LIVE_USER_B"], os.environ["HN_LIVE_PASSWORD_B"])):
        t, me, _ = sign_in(user, password)
        # Every top-level item but the folders Hearth keeps (403
        # kept_folder): /Notebooks, which holds Notes' default folder (the
        # notes are swept below), and the Copilot's folder (2026-12-11).
        for item in call("GET", "/files/list", t, query={"path": "/"})["children"]:
            try:
                call("DELETE", "/files", t, query={"path": item["path"]})
            except Refused as e:
                if e.status != 403 or "kept_folder" not in str(e):
                    raise
        call("DELETE", "/trash", t)
        # Every notebook but Hearth's default one (it cannot be deleted:
        # 409 default_folder); in that one its other folders, and the
        # notes in its default folder.
        for book in call("GET", "/notes/notebooks", t)["notebooks"]:
            if not book.get("default"):
                call("DELETE", f"/notes/notebooks/{book['id']}", t)
                continue
            for section in book["sections"]:
                if not section.get("default"):
                    call("DELETE", f"/notes/sections/{section['id']}", t)
                    continue
                for page in call("GET", f"/notes/sections/{section['id']}/pages", t)["pages"]:
                    call("DELETE", f"/notes/pages/{page['id']}", t)
        for task in call("GET", "/tasks", t)["tasks"]:
            call("DELETE", f"/tasks/{task['list']}/{urllib.parse.quote(task['uri'], safe='')}", t)
        for chat in call("GET", "/copilot/chats", t)["chats"]:
            call("DELETE", f"/copilot/chats/{chat['id']}", t)
        # Talk: messages still waiting to be sent, a chat pinned to the
        # top (the flows find chats by their rows), and the groups (left;
        # the direct chat with the other account stays, there is one a pair).
        for room in call("GET", "/talk/rooms", t)["rooms"]:
            for later in call("GET", f"/talk/rooms/{room['id']}/scheduled", t).get("scheduled") or []:
                call("DELETE", f"/talk/rooms/{room['id']}/scheduled/{later['id']}", t)
            if room.get("favourite"):
                call("PUT", f"/talk/rooms/{room['id']}/favourite", t, body={"on": False})
            # Pinned messages (the flows count the ones they pin).
            for pin in call("GET", f"/talk/rooms/{room['id']}/pins", t).get("pins") or []:
                call("DELETE", f"/talk/rooms/{room['id']}/pins/{pin['seq']}", t)
            if room["kind"] == "group":
                call("DELETE", f"/talk/rooms/{room['id']}/members/{me}", t)
        print(f"swept {user}")


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "seed":
        seed(sys.argv[2])
    elif len(sys.argv) == 2 and sys.argv[1] == "sweep":
        sweep()
    else:
        sys.exit(__doc__)
