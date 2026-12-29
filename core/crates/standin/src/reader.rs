//! The stand-in's Library and reader (Hearth's internal/reader as the
//! apps call it): a small EPUB and a small PDF in /Documents/Books, made
//! here from fixed text, the shelf with one book half read and on a
//! shelf, opening a file (which puts it on the shelf), chapters as clean
//! HTML, places saved, shelves made, renamed, removed and filled, a file
//! taken out of the Library.
//!
//! The EPUB's chapters and the clean HTML are made from the same text, as
//! Hearth's cleaning keeps a book's words as they are, so offsets in the
//! HTML's text find the same words in the book the apps draw.

use super::{Answer, json_answer};
use crate::files::{Node, Tree, problem};
use serde_json::{Value, json};
use tiny_http::Method;

/// Where the books are.
pub(crate) const EPUB_PATH: &str = "/Documents/Books/Harbour Lights.epub";
/// The PDF.
pub(crate) const PDF_PATH: &str = "/Documents/Books/Field Guide.pdf";
/// Their file ids.
pub(crate) const EPUB_ID: i64 = 60;
pub(crate) const PDF_ID: i64 = 61;

/// The book: its title, author, and chapters (a title and paragraphs).
pub(crate) const TITLE: &str = "Harbour Lights";
const AUTHOR: &str = "M. Ellery";

/// The chapters as (title, paragraphs, linear).
fn chapters() -> Vec<(&'static str, Vec<String>, bool)> {
    let quay = [
        "The town woke before the sun did. Fishing boats knocked against the quay, and the gulls argued over the night's last scraps.",
        "Nell walked the length of the harbour wall every morning. She counted the boats, the ropes, the lamps that had gone out in the night.",
        "Her grandfather had kept the lamps for forty years. He said a harbour was only as safe as its smallest light.",
        "That morning one lamp was still burning at the far end of the wall. Nobody had lit it, and nobody could say who had.",
        "She stood and watched it for a long time. The flame did not flicker, although the wind came hard off the water.",
        "By the time the bakery opened its shutters, half the town had heard about the lamp. By noon, everyone had an opinion.",
        "The ferryman said it was a reflection. The schoolteacher said it was a trick of the cold air. The baker said nothing at all, which was unusual for him.",
        "Nell went back at dusk with a notebook and a borrowed lantern. The lamp was still burning, steady and small.",
        "She wrote down the time, the weather and the colour of the flame. Then she sat on the wall and waited for something to change.",
        "Nothing did. The tide came in, the stars came out, and the lamp burned on as if it had always meant to.",
        // More of the evening, so the chapter runs past a phone's screen
        // and a place in its middle is somewhere the page has to scroll to.
        "Late in the evening the fishing boats came in one by one. Each crew slowed as it passed the end of the wall and looked up at the light.",
        "Old Tam from the net shed said his father had told him about a lamp like that. He could not remember whether the story ended well.",
        "The harbour master wrote a letter to the council. The council wrote back to say that the lamp was not on any of their lists.",
        "Children dared each other to run to the end of the wall and touch the post. None of them did, though several came close.",
        "When the rain started Nell pulled her coat over the notebook and stayed where she was. The flame did not mind the rain either.",
        "Her mother came at last with a second coat and a flask of tea. They sat together without saying much and watched the water.",
        "Near midnight a gull landed on the post beside the lamp, looked at the flame for a moment and flew off again towards the town.",
        "Nell decided she would come back every night until she knew who had lit it. She wrote that down too, and underlined it twice.",
        // Enough after the saved place for an iPad's taller page to scroll
        // it to the top as well.
        "The council sent a man with a ladder. He climbed up, looked into the lamp, climbed down again and said it was in good order.",
        "He would not say who had filled it. He folded his ladder, thanked them for the tea and drove back the way he had come.",
        "The week after, the baker began to leave a loaf by the post each evening. Each morning the loaf was gone and the paper folded.",
        "Nell kept the papers in her notebook, one to a page, with the date beside them and the hour the tide had turned.",
        "By the end of the month the whole town set its clocks by the lamp, and nobody spoke of putting it out.",
    ];
    let lamp = [
        "On the third night Nell brought her grandfather. He walked slowly now, but he still knew every stone of the wall.",
        "He looked at the lamp for a while and then he laughed. It was the first time she had heard him laugh since the winter.",
        "That lamp has not been lit in thirty years, he said. It marks the old channel, the one that silted up when you were small.",
        "Then who lit it, she asked. He shrugged and said that some lights simply remember what they are for.",
        "The next morning a fishing boat came home through the old channel, the one everyone said was closed. The water had cut it open again in the storm.",
        "Nell wrote it all down in her notebook. Years later, when she kept the lamps herself, she still read those pages every spring.",
    ];
    vec![
        (TITLE, vec![format!("{TITLE}, a story by {AUTHOR}.")], true),
        ("One: The Quay", quay.iter().map(|s| s.to_string()).collect(), true),
        ("A note on the harbour", vec!["The harbour in this story is imagined.".to_string()], false),
        ("Two: The Lamp", lamp.iter().map(|s| s.to_string()).collect(), true),
    ]
}

/// A chapter's body: the same markup in the book and in Hearth's clean
/// HTML (Hearth keeps a book's text as it is), each element on a line of
/// its own as books are written, so both have one text.
fn chapter_body(title: &str, paragraphs: &[String]) -> String {
    let mut b = format!("<h1>{}</h1>", esc(title));
    for p in paragraphs {
        b.push_str(&format!("\n<p>{}</p>", esc(p)));
    }
    b
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The EPUB file: a stored ZIP (mimetype first), EPUB 3 with a contents
/// page; the third chapter is a non-linear aside, as books have.
pub(crate) fn epub() -> Vec<u8> {
    let chs = chapters();
    let mut files: Vec<(String, Vec<u8>)> = vec![
        ("mimetype".into(), b"application/epub+zip".to_vec()),
        (
            "META-INF/container.xml".into(),
            br#"<?xml version="1.0" encoding="UTF-8"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#.to_vec(),
        ),
    ];
    let mut manifest =
        String::from(r#"<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>"#);
    let mut spine = String::new();
    let mut nav = String::new();
    for (i, (title, paras, linear)) in chs.iter().enumerate() {
        let name = format!("ch{i}.xhtml");
        manifest.push_str(&format!(r#"<item id="c{i}" href="{name}" media-type="application/xhtml+xml"/>"#));
        spine.push_str(&format!(r#"<itemref idref="c{i}"{}/>"#, if *linear { "" } else { r#" linear="no""# }));
        if *linear {
            nav.push_str(&format!(r#"<li><a href="{name}">{}</a></li>"#, esc(title)));
        }
        let doc = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml" lang="en"><head><title>{}</title></head><body>{}</body></html>"#,
            esc(title),
            chapter_body(title, paras)
        );
        files.push((format!("OEBPS/{name}"), doc.into_bytes()));
    }
    let opf = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">urn:uuid:7f1c2b9e-0d61-4a8e-9a49-hearthstandin</dc:identifier><dc:title>{TITLE}</dc:title><dc:creator>{AUTHOR}</dc:creator><dc:language>en</dc:language><meta property="dcterms:modified">2026-11-01T00:00:00Z</meta></metadata><manifest>{manifest}</manifest><spine>{spine}</spine></package>"#
    );
    files.push(("OEBPS/content.opf".into(), opf.into_bytes()));
    let navdoc = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>Contents</title></head><body><nav epub:type="toc"><ol>{nav}</ol></nav></body></html>"#
    );
    files.push(("OEBPS/nav.xhtml".into(), navdoc.into_bytes()));
    stored_zip(&files)
}

/// A ZIP of `files`, stored (no compression): what an EPUB reader needs,
/// written here so the stand-in carries no ZIP library.
fn stored_zip(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let offset = out.len() as u32;
        let crc = crc32(data);
        let head = |sig: u32, central_entry: bool| {
            let mut h = Vec::new();
            h.extend(sig.to_le_bytes());
            if central_entry {
                h.extend(20u16.to_le_bytes()); // made by
            }
            h.extend(20u16.to_le_bytes()); // version needed
            h.extend(0u16.to_le_bytes()); // flags
            h.extend(0u16.to_le_bytes()); // stored
            h.extend(0u16.to_le_bytes()); // time
            h.extend(0x5b61u16.to_le_bytes()); // date: 2025-11-01
            h.extend(crc.to_le_bytes());
            h.extend((data.len() as u32).to_le_bytes());
            h.extend((data.len() as u32).to_le_bytes());
            h.extend((name.len() as u16).to_le_bytes());
            h.extend(0u16.to_le_bytes()); // extra
            if central_entry {
                h.extend(0u16.to_le_bytes()); // comment
                h.extend(0u16.to_le_bytes()); // disk
                h.extend(0u16.to_le_bytes()); // internal attributes
                h.extend(0u32.to_le_bytes()); // external attributes
                h.extend(offset.to_le_bytes());
            }
            h.extend(name.as_bytes());
            h
        };
        out.extend(head(0x0403_4b50, false));
        out.extend(data);
        central.extend(head(0x0201_4b50, true));
    }
    let at = out.len() as u32;
    let size = central.len() as u32;
    out.extend(central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0u8; 4]); // disks
    out.extend((files.len() as u16).to_le_bytes());
    out.extend((files.len() as u16).to_le_bytes());
    out.extend(size.to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}

/// CRC-32 (the ZIP's), bit by bit: a test tool's files are small.
fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xffff_ffffu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

/// The PDF's pages, each a few lines of text.
const PDF_PAGES: [&[&str]; 2] = [
    &[
        "Field Guide to the Shore",
        "Low tide is the best time to walk the rocks.",
        "Look under weed for crabs, and in pools for small fish.",
        "Always put stones back the way you found them.",
    ],
    &[
        "Birds of the Harbour",
        "Gulls are loud and clever and will steal your lunch.",
        "Cormorants dry their wings on the posts after diving.",
        "Terns arrive in spring and leave before the storms.",
    ],
];

/// A small PDF of [`PDF_PAGES`] in Helvetica, with a true cross-reference
/// table (viewers read it as any other PDF).
pub(crate) fn pdf() -> Vec<u8> {
    let mut objects: Vec<String> = Vec::new();
    let n = PDF_PAGES.len();
    // 1 catalog, 2 pages, 3 font, then a page and its content per page.
    objects.push("<< /Type /Catalog /Pages 2 0 R >>".into());
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    objects.push(format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")));
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into());
    for (i, lines) in PDF_PAGES.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 420 595] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            5 + 2 * i
        ));
        let mut s = String::from("BT /F1 20 Tf 40 540 Td");
        for (k, l) in lines.iter().enumerate() {
            if k == 1 {
                s.push_str(" /F1 12 Tf 0 -36 Td");
            } else if k > 1 {
                s.push_str(" 0 -20 Td");
            }
            s.push_str(&format!(" ({}) Tj", l.replace('\\', "\\\\").replace('(', "\\(").replace(')', "\\)")));
        }
        s.push_str(" ET");
        objects.push(format!("<< /Length {} >>\nstream\n{s}\nendstream", s.len()));
    }
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).into_bytes());
    }
    let xref = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).into_bytes());
    for o in offsets {
        out.extend(format!("{o:010} 00000 n \n").into_bytes());
    }
    out.extend(
        format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objects.len() + 1).into_bytes(),
    );
    out
}

/// A file on the shelf.
#[derive(Clone)]
struct Item {
    path: String,
    kind: &'static str,
    title: String,
    author: String,
    percent: f64,
    position: Value,
    opened_at: &'static str,
    read_at: String,
    shelves: Vec<i64>,
}

/// The Library's state.
pub(crate) struct Library {
    /// Latest opened first.
    items: Vec<Item>,
    shelves: Vec<(i64, String)>,
    next_shelf: i64,
}

impl Default for Library {
    fn default() -> Self {
        Self::fixed()
    }
}

impl Library {
    /// The Library every run starts from: the book half way through its
    /// first chapter and on the shelf "Stories", the PDF opened once.
    pub(crate) fn fixed() -> Library {
        let book = Item {
            path: EPUB_PATH.into(),
            kind: "epub",
            title: TITLE.into(),
            author: AUTHOR.into(),
            percent: 0.0,
            position: Value::Null,
            opened_at: "2026-11-20T09:00:00Z",
            read_at: "2026-11-27T21:00:00Z".into(),
            shelves: vec![1],
        };
        let guide = Item {
            path: PDF_PATH.into(),
            kind: "pdf",
            title: "Field Guide".into(),
            author: String::new(),
            percent: 0.0,
            position: Value::Null,
            opened_at: "2026-11-18T09:00:00Z",
            read_at: "0001-01-01T00:00:00Z".into(),
            shelves: Vec::new(),
        };
        let mut l = Library { items: vec![book, guide], shelves: vec![(1, "Stories".into())], next_shelf: 2 };
        // Where the book was left: the fifth paragraph of chapter one.
        let text = chapter_text(1);
        let offset = text.find("She stood").map(|b| text[..b].encode_utf16().count()).unwrap_or(0);
        let at = offset as f64 / text.encode_utf16().count() as f64;
        l.items[0].position = json!({"chapter": 1, "at": at, "offset": offset});
        l.items[0].percent = percent(1, at);
        l
    }

    /// The book's place's first words (24 characters of its chapter's
    /// text from the place's offset), what an open at its place shows
    /// first: the web reader's timing looks for them (web.rs). Empty when
    /// the book has no place.
    pub(crate) fn place_words(&self) -> String {
        let Some(it) = self.items.iter().find(|it| it.path == EPUB_PATH) else { return String::new() };
        let (Some(chapter), Some(offset)) = (it.position["chapter"].as_u64(), it.position["offset"].as_u64()) else {
            return String::new();
        };
        if chapter as usize >= chapters().len() {
            return String::new();
        }
        // Offsets are UTF-16 units, as the web's.
        let units: Vec<u16> = chapter_text(chapter as usize).encode_utf16().skip(offset as usize).take(24).collect();
        String::from_utf16_lossy(&units)
    }

    /// The Library's routes; None when the request is not one of them.
    pub(crate) fn route(&mut self, m: &Method, path: &str, tree: &Tree, body: &Value) -> Option<Answer> {
        // One's reading settings as the web reader reads them (GET
        // /me/reader): Hearth's defaults for someone who never changed
        // them (internal/reader settings), read aloud not set up.
        if *m == Method::Get && path == "/api/v1/me/reader" {
            return Some(json_answer(
                200,
                &json!({"model": "instance", "voice": "", "speed": 1.0, "theme": "auto", "fontSize": 18,
                        "width": "normal", "face": "original", "lineHeight": 1.65, "margins": "normal",
                        "flow": "scroll", "translateTo": "es", "speech": false, "defaultModel": "", "defaultVoice": ""}),
            ));
        }
        let p = path.strip_prefix("/api/v1/reader/")?;
        let parts: Vec<&str> = p.split('/').collect();
        let answer = match (m, parts.as_slice()) {
            (Method::Get, ["library"]) => {
                let items: Vec<Value> = self.items.iter().filter_map(|it| self.item_json(tree, it)).collect();
                json_answer(200, &json!({"items": items}))
            }
            (Method::Get, ["library", "shelves"]) => json_answer(200, &json!({"shelves": self.shelves_json()})),
            (Method::Post, ["library", "shelves"]) => {
                let name = body["name"].as_str().unwrap_or("").trim().to_string();
                if name.is_empty() {
                    return Some(problem(422, "invalid", "A name"));
                }
                let id = self.next_shelf;
                self.next_shelf += 1;
                self.shelves.push((id, name.clone()));
                json_answer(200, &json!({"id": id, "name": name, "files": 0}))
            }
            (Method::Put, ["library", "shelves", n]) => {
                let Some(s) = self.shelves.iter_mut().find(|s| s.0.to_string() == *n) else {
                    return Some(problem(404, "not_found", "No such shelf"));
                };
                s.1 = body["name"].as_str().unwrap_or("").trim().to_string();
                json_answer(204, &Value::Null)
            }
            (Method::Delete, ["library", "shelves", n]) => {
                let id: i64 = n.parse().unwrap_or(-1);
                self.shelves.retain(|s| s.0 != id);
                for it in &mut self.items {
                    it.shelves.retain(|&s| s != id);
                }
                json_answer(204, &Value::Null)
            }
            (Method::Put | Method::Delete, ["library", "shelves", n, "files", id]) => {
                let (n, id): (i64, i64) = (n.parse().unwrap_or(-1), id.parse().unwrap_or(-1));
                let Some(path) = tree.nodes.iter().find(|(_, node)| node.id == id).map(|(p, _)| p.clone()) else {
                    return Some(problem(404, "not_found", "No such file"));
                };
                if let Some(it) = self.items.iter_mut().find(|it| it.path == path) {
                    it.shelves.retain(|&s| s != n);
                    if *m == Method::Put {
                        it.shelves.push(n);
                    }
                }
                json_answer(204, &Value::Null)
            }
            (Method::Post, [id, "open"]) => {
                let Some((path, node)) = by_id(tree, id) else {
                    return Some(problem(404, "not_found", "No such file"));
                };
                self.open(&path, &node, tree)
            }
            (Method::Delete, [id]) => {
                let Some((path, _)) = by_id(tree, id) else { return Some(problem(404, "not_found", "No such file")) };
                self.items.retain(|it| it.path != path);
                json_answer(204, &Value::Null)
            }
            (Method::Get, [id, "chapters", n]) => {
                if by_id(tree, id).map(|(p, _)| p).as_deref() != Some(EPUB_PATH) {
                    return Some(problem(415, "not_epub", "Not an EPUB"));
                }
                let chs = chapters();
                let Some((title, paras, _)) = n.parse::<usize>().ok().and_then(|i| chs.get(i)) else {
                    return Some(problem(404, "not_found", "No such chapter"));
                };
                json_answer(200, &json!({"index": n.parse::<i64>().unwrap_or(0), "html": chapter_body(title, paras)}))
            }
            (Method::Put, [id, "progress"]) => {
                let Some((path, _)) = by_id(tree, id) else { return Some(problem(404, "not_found", "No such file")) };
                let Some(it) = self.items.iter_mut().find(|it| it.path == path) else {
                    return Some(problem(404, "not_found", "Not in the Library"));
                };
                it.position = body["position"].clone();
                it.percent = body["percent"].as_f64().unwrap_or(0.0);
                it.read_at = "2026-11-28T12:00:00Z".into();
                json_answer(200, &json!({"position": it.position, "percent": it.percent, "openedAt": it.opened_at}))
            }
            _ => return None,
        };
        Some(answer)
    }

    /// Opens a file: its reader state, and the file put on the shelf.
    fn open(&mut self, path: &str, node: &Node, tree: &Tree) -> Answer {
        let kind = match path.rsplit('.').next().map(str::to_ascii_lowercase).as_deref() {
            Some("epub") if path == EPUB_PATH => "epub",
            Some("pdf") => "pdf",
            _ => return problem(415, "not_readable", "The reader opens EPUB books and PDFs"),
        };
        if !self.items.iter().any(|it| it.path == path) {
            let title = path.rsplit('/').next().unwrap_or("").rsplit_once('.').map_or("", |(t, _)| t).to_string();
            self.items.insert(
                0,
                Item {
                    path: path.into(),
                    kind,
                    title,
                    author: String::new(),
                    percent: 0.0,
                    position: Value::Null,
                    opened_at: "2026-11-28T12:00:00Z",
                    read_at: "0001-01-01T00:00:00Z".into(),
                    shelves: Vec::new(),
                },
            );
        }
        let it = self.items.iter().find(|it| it.path == path).cloned().expect("just put on the shelf");
        let position = if it.position.is_null() { json!({}) } else { it.position.clone() };
        let mut opened = json!({
            "file": tree.item(path, node), "kind": kind, "title": it.title, "author": it.author,
            "progress": {"position": position, "percent": it.percent, "openedAt": it.opened_at},
            "marks": [], "bookmarks": []
        });
        if kind == "epub" {
            let chs = chapters();
            opened["language"] = json!("en");
            opened["chapters"] = Value::Array(
                chs.iter()
                    .enumerate()
                    .map(|(i, (t, _, linear))| json!({"title": t, "weight": weight(i), "linear": linear}))
                    .collect(),
            );
            opened["toc"] = Value::Array(
                chs.iter()
                    .enumerate()
                    .filter(|(_, c)| c.2)
                    .map(|(i, (t, _, _))| json!({"title": t, "chapter": i}))
                    .collect(),
            );
        }
        json_answer(200, &opened)
    }

    fn item_json(&self, tree: &Tree, it: &Item) -> Option<Value> {
        let node = tree.nodes.get(&it.path)?;
        let mut file = tree.item(&it.path, node);
        // Hearth's FileNode: a file's own fields, no list's extras.
        if let Some(o) = file.as_object_mut() {
            for k in ["favourite", "tags", "comments", "preview", "shared"] {
                o.remove(k);
            }
        }
        Some(json!({
            "file": file, "kind": it.kind, "title": it.title, "author": it.author, "percent": it.percent,
            "openedAt": it.opened_at, "readAt": it.read_at, "marks": 0, "shelves": it.shelves
        }))
    }

    fn shelves_json(&self) -> Vec<Value> {
        self.shelves
            .iter()
            .map(|(id, name)| {
                let files = self.items.iter().filter(|it| it.shelves.contains(id)).count();
                json!({"id": id, "name": name, "files": files})
            })
            .collect()
    }
}

/// A chapter's text (what Hearth's clean HTML reads as).
fn chapter_text(i: usize) -> String {
    let chs = chapters();
    let (title, paras, _) = &chs[i];
    paras.iter().fold(title.to_string(), |t, p| format!("{t}\n{p}"))
}

/// A chapter's weight: its size in the book, as Hearth weighs chapters.
fn weight(i: usize) -> i64 {
    chapter_text(i).len() as i64
}

/// How far through the book a place is (the web's sum).
fn percent(chapter: usize, at: f64) -> f64 {
    let total: i64 = (0..chapters().len()).map(weight).sum();
    let before: i64 = (0..chapter).map(weight).sum();
    (before as f64 + weight(chapter) as f64 * at) / total as f64 * 100.0
}

fn by_id(tree: &Tree, id: &str) -> Option<(String, Node)> {
    let id: i64 = id.parse().ok()?;
    tree.nodes.iter().find(|(_, n)| n.id == id).map(|(p, n)| (p.clone(), n.clone()))
}
