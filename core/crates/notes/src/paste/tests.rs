//! Paste's tests (with the feature `standin`, as the workspace's tests
//! run): the stand-in's Markdown reader against the vectors of Hearth's
//! note syntax (tests/syntax-vectors, copied from Hearth's
//! docs/notes-syntax/vectors: the cases the web editor's own tests hold
//! its schema to), the gate, pasted HTML, Hearth's answers put into
//! lines, and fitting a paste into a line.

use super::sink::Sink;
use super::{Clip, answered, html, into_line, into_title, lines_of, local_lines, markdown, may_need_reading, standin};
use crate::blocks::{Kind, flatten};
use crate::doc::Node;
use crate::lines::{Line, Run};
use std::path::Path;

/// A document written short, to compare and to read in a failure:
/// `heading{level=1}("Title")`, marks before a text as `{bold}`,
/// `{link=https://x}`.
fn show(n: &Node) -> String {
    if let Some(t) = &n.text {
        let marks: String = n
            .marks
            .iter()
            .map(|m| match m.attrs.get("href") {
                Some(h) => format!("{{link={h}}}"),
                None => format!("{{{}}}", m.kind),
            })
            .collect();
        return format!("{marks}{t:?}");
    }
    let attrs: Vec<String> = n
        .attrs
        .iter()
        .filter(|(k, v)| !(matches!(k.as_str(), "colspan" | "rowspan") && v.as_u64() == Some(1)))
        .map(|(k, v)| format!("{k}={}", v.as_str().map_or_else(|| v.to_string(), str::to_string)))
        .collect();
    let mut s = n.kind.clone();
    if !attrs.is_empty() {
        s.push_str(&format!("{{{}}}", attrs.join(",")));
    }
    if !n.content.is_empty() {
        s.push_str(&format!("({})", n.content.iter().map(show).collect::<Vec<_>>().join(" ")));
    }
    s
}

/// The document's blocks, short.
fn shown(doc: &Node) -> String {
    doc.content.iter().map(show).collect::<Vec<_>>().join(" ")
}

/// Markdown text pasted, as the document it makes.
fn md(text: &str) -> String {
    let sink = markdown::read(text, Sink::default());
    let doc = sink.doc();
    assert!(flatten(&doc).iter().all(|b| b.kind != Kind::Opaque), "a paste the editors cannot edit: {}", shown(&doc));
    shown(&doc)
}

/// HTML pasted, as the document it makes.
fn htm(source: &str) -> String {
    let doc = html::read(source, Sink::default()).doc();
    assert!(flatten(&doc).iter().all(|b| b.kind != Kind::Opaque), "a paste the editors cannot edit: {}", shown(&doc));
    shown(&doc)
}

/// The vectors where a paste differs from reading a page's file, on
/// purpose (markdown.rs says why), with what the paste makes.
const PASTE_DIFFERS: [(&str, &str); 23] = [
    // A line stays a line.
    ("text-soft-break", r#"paragraph("One line") paragraph("and the next.")"#),
    ("quote-lazy", r#"blockquote(paragraph("quoted") paragraph("lazy line"))"#),
    ("callout-note", r#"blockquote(paragraph("[!note] Title") paragraph("Body."))"#),
    ("callout-folded", r#"blockquote(paragraph("[!tip]- Folded") paragraph("Hidden."))"#),
    ("callout-github", r#"blockquote(paragraph("[!WARNING]") paragraph("Careful."))"#),
    // A picture is a link to it.
    ("image", r#"paragraph({link=pic.png}"alt")"#),
    ("image-title", r#"paragraph({link=pic.png}"alt")"#),
    ("image-inline", r#"paragraph("Text " {link=pic.png}"pic" " text.")"#),
    ("image-linked", r#"paragraph({link=https://example.org}"badge")"#),
    ("image-reference", r#"paragraph({link=pic.png}"alt")"#),
    // Reference links are links; a title goes.
    ("link-reference-collapsed", r#"paragraph({link=https://example.org}"ref")"#),
    ("link-reference-full", r#"paragraph({link=https://example.org}"text")"#),
    ("link-reference-shortcut", r#"paragraph({link=https://example.org}"ref")"#),
    ("link-reference-unused", ""),
    ("link-title", r#"paragraph({link=https://example.org}"text")"#),
    // Comments of other tools are words.
    ("comment-inline", r#"paragraph("Text %%hidden%% text.")"#),
    ("comment-block", r#"paragraph("%%") paragraph("hidden") paragraph("%%")"#),
    // A numbered list has no boxes.
    ("task-ordered", r#"orderedList{start=1}(listItem(paragraph("[ ] numbered to-do")))"#),
    // Raw HTML around Markdown: each piece as it is written.
    ("html-details", r#"markdown("<details>\n<summary>More</summary>") paragraph("Inside.") markdown("</details>")"#),
    // An escaped pipe in a page's name is not known to this reader.
    ("wiki-escaped-pipe", r#"paragraph({link=wiki:Page with \}"pipe")"#),
    // Nothing pasted is nothing (a file with nothing is one empty line).
    ("text-empty-file", ""),
    ("text-only-blank-lines", ""),
    (
        "footnote-long",
        r#"paragraph("A claim." markdownInline{source=[^n]}) markdown("[^n]: First line\n    second line.\n\n    Second paragraph.")"#,
    ),
];

#[test]
fn markdown_reads_as_the_syntax_vectors_say() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/syntax-vectors");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().to_str().and_then(|n| n.strip_suffix(".md")).map(str::to_string))
        .collect();
    names.sort();
    assert!(names.len() > 100, "the vectors are there: {}", names.len());
    let mut wrong = Vec::new();
    for name in &names {
        let text = std::fs::read_to_string(dir.join(format!("{name}.md"))).unwrap();
        let want = match PASTE_DIFFERS.iter().find(|(n, _)| n == name) {
            Some((_, doc)) => doc.to_string(),
            None => {
                let json = std::fs::read_to_string(dir.join(format!("{name}.json"))).unwrap();
                shown(&serde_json::from_str::<Node>(&json).unwrap().normalized())
            }
        };
        let got = md(&text);
        if got != want {
            wrong.push(format!("{name}\n  want {want}\n  got  {got}"));
        }
    }
    assert!(wrong.is_empty(), "{} of {} vectors read otherwise:\n{}", wrong.len(), names.len(), wrong.join("\n"));
    for (name, _) in PASTE_DIFFERS {
        assert!(names.iter().any(|n| n == name), "{name} is not a vector");
    }
}

/// The paste inventory's snippets: what the stand-in's reader makes of each.
#[test]
fn the_inventory_snippets() {
    let cases = [
        (
            "# Title\n\n## Section\n\n###### Small",
            r#"heading{level=1}("Title") heading{level=2}("Section") heading{level=6}("Small")"#,
        ),
        (
            "**bold** *italic* ~~gone~~ `code`",
            r#"paragraph({bold}"bold" " " {italic}"italic" " " {strike}"gone" " " {code}"code")"#,
        ),
        ("***both*** and ==lit==", r#"paragraph({bold}{italic}"both" " and " {highlight}"lit")"#),
        (
            "- one\n- two\n  - inner\n    - deepest\n- three",
            r#"bulletList(listItem(paragraph("one")) listItem(paragraph("two") bulletList(listItem(paragraph("inner") bulletList(listItem(paragraph("deepest")))))) listItem(paragraph("three")))"#,
        ),
        (
            "1. first\n2. second\n   - mixed\n3. third",
            r#"orderedList{start=1}(listItem(paragraph("first")) listItem(paragraph("second") bulletList(listItem(paragraph("mixed")))) listItem(paragraph("third")))"#,
        ),
        (
            "- [ ] to do\n- [x] done\n  - [ ] under it",
            r#"taskList(taskItem{checked=false}(paragraph("to do")) taskItem{checked=true}(paragraph("done") taskList(taskItem{checked=false}(paragraph("under it")))))"#,
        ),
        (
            "[Hearth](https://example.org/a) and https://example.org/b.",
            r#"paragraph({link=https://example.org/a}"Hearth" " and " {link=https://example.org/b}"https://example.org/b" ".")"#,
        ),
        ("```rust\nfn main() {}\n```", r#"codeBlock{language=rust}("fn main() {}")"#),
        ("> quoted\n>\n> > deeper", r#"blockquote(paragraph("quoted") blockquote(paragraph("deeper")))"#),
        (
            "| a | b |\n| --- | --- |\n| 1 | **2** |",
            r#"table(tableRow(tableHeader(paragraph("a")) tableHeader(paragraph("b"))) tableRow(tableCell(paragraph("1")) tableCell(paragraph({bold}"2"))))"#,
        ),
        ("above\n\n---\n\nbelow", r#"paragraph("above") horizontalRule paragraph("below")"#),
        ("![a picture](https://example.org/p.png)", r#"paragraph({link=https://example.org/p.png}"a picture")"#),
        (
            "Inline $x^2$ here.\n\n$$\ny = mx\n$$",
            r#"paragraph("Inline " markdownInline{source=$x^2$} " here.") markdown("$$\ny = mx\n$$")"#,
        ),
        ("line one\nline two\n\nline three", r#"paragraph("line one") paragraph("line two") paragraph("line three")"#),
        ("plain text, 2 * 3 * 4 and snake_case_name", r#"paragraph("plain text, 2 * 3 * 4 and snake_case_name")"#),
        ("<u>under</u> and <mark>lit</mark>", r#"paragraph({underline}"under" " and " {highlight}"lit")"#),
        ("[[Page]] and [[Other|shown]]", r#"paragraph({link=wiki:Page}"Page" " and " {link=wiki:Other}"shown")"#),
    ];
    for (text, want) in cases {
        assert_eq!(md(text), want, "pasting {text:?}");
    }
}

/// What the flat list cannot hold is put in its nearest form.
#[test]
fn what_lists_cannot_hold() {
    // Code in an item ends the list; a numbered list goes on at its number.
    assert_eq!(
        md("1. Run:\n   ```sh\n   make\n   ```\n2. Wait\n3. Done"),
        r#"orderedList{start=1}(listItem(paragraph("Run:"))) codeBlock{language=sh}("make") orderedList{start=2}(listItem(paragraph("Wait")) listItem(paragraph("Done")))"#
    );
    // A quote in an item: its words are the item's.
    assert_eq!(md("- a\n\n  > said"), r#"bulletList(listItem(paragraph("a") paragraph("said")))"#);
    // A heading in an item is the item's line.
    assert_eq!(md("- # Big"), r#"bulletList(listItem(paragraph("Big")))"#);
    // A list written under a line of an item breaks inside the item.
    assert_eq!(md("- one\n  more"), r#"bulletList(listItem(paragraph("one" hardBreak "more")))"#);
}

#[test]
fn html_keeps_what_the_web_editor_keeps() {
    let cases = [
        (
            "<h1>Title</h1><p>Some <strong>bold</strong>, <em>italic</em>, <u>under</u>, <s>gone</s>, <code>code</code> and <mark>lit</mark>.</p>",
            r#"heading{level=1}("Title") paragraph("Some " {bold}"bold" ", " {italic}"italic" ", " {underline}"under" ", " {strike}"gone" ", " {code}"code" " and " {highlight}"lit" ".")"#,
        ),
        (
            "<p>A <a href=\"https://example.org/x\">link</a> and <a href=\"javascript:alert(1)\">not one</a></p>",
            r#"paragraph("A " {link=https://example.org/x}"link" " and not one")"#,
        ),
        (
            "<ul><li>one</li><li>two<ul><li>inner</li></ul></li></ul><ol start=\"3\"><li>three</li><li>four</li></ol>",
            r#"bulletList(listItem(paragraph("one")) listItem(paragraph("two") bulletList(listItem(paragraph("inner"))))) orderedList{start=3}(listItem(paragraph("three")) listItem(paragraph("four")))"#,
        ),
        // The web editor's own to-dos, and GitHub's.
        (
            "<ul data-type=\"taskList\"><li data-type=\"taskItem\" data-checked=\"true\"><label><input type=\"checkbox\" checked><span></span></label><div><p>done</p></div></li><li data-type=\"taskItem\" data-checked=\"false\"><div><p>open</p></div></li></ul>",
            r#"taskList(taskItem{checked=true}(paragraph("done")) taskItem{checked=false}(paragraph("open")))"#,
        ),
        (
            "<ul class=\"contains-task-list\"><li class=\"task-list-item\"><input type=\"checkbox\" disabled checked> done</li><li class=\"task-list-item\"><input type=\"checkbox\" disabled> open</li></ul>",
            r#"taskList(taskItem{checked=true}(paragraph("done")) taskItem{checked=false}(paragraph("open")))"#,
        ),
        (
            "<blockquote><p>quoted</p><p>twice</p></blockquote><hr><pre><code class=\"language-go\">func main() {\n\treturn\n}\n</code></pre>",
            r#"blockquote(paragraph("quoted") paragraph("twice")) horizontalRule codeBlock{language=go}("func main() {\n\treturn\n}")"#,
        ),
        (
            "<table><thead><tr><th>a</th><th>b</th></tr></thead><tbody><tr><td>1</td><td><p>two</p><p>lines</p></td></tr><tr><td colspan=\"2\">wide</td></tr></tbody></table>",
            r#"table(tableRow(tableHeader(paragraph("a")) tableHeader(paragraph("b"))) tableRow(tableCell(paragraph("1")) tableCell(paragraph("two" hardBreak "lines"))) tableRow(tableCell(paragraph("wide")) tableCell(paragraph)))"#,
        ),
        // What the web's cleaning removes: pictures, styles, scripts.
        (
            "<style>p{color:red}</style><p>kept<img src=\"https://example.org/p.png\" alt=\"gone\"><script>alert(1)</script></p>",
            r#"paragraph("kept")"#,
        ),
        // Marks by style, as a document app writes them; a wrapper that
        // says normal weight is not bold.
        (
            "<b style=\"font-weight:normal\"><p><span style=\"font-weight:700\">heavy</span> <span style=\"font-style:italic; text-decoration:underline line-through\">all</span> plain</p></b>",
            r#"paragraph({bold}"heavy" " " {italic}{strike}{underline}"all" " plain")"#,
        ),
        // Blanks between tags are not words; a break is a break.
        (
            "<div>\n  <p>one<br>two</p>\n  <p>  three   four  </p>\n</div>",
            r#"paragraph("one" hardBreak "two") paragraph("three four")"#,
        ),
        (
            "<p>caf&eacute; &amp; &lt;tags&gt; &#169; &#xA9;&nbsp;x</p>",
            r#"paragraph("caf&eacute; & <tags> © ©\u{a0}x")"#,
        ),
        // A heading's own bold goes.
        ("<h2><b>Bold</b> heading</h2>", r#"heading{level=2}("Bold heading")"#),
        // End tags left out.
        (
            "<ul><li>a<li>b</ul><p>x<p>y",
            r#"bulletList(listItem(paragraph("a")) listItem(paragraph("b"))) paragraph("x") paragraph("y")"#,
        ),
    ];
    for (source, want) in cases {
        assert_eq!(htm(source), want, "pasting {source:?}");
    }
}

/// A paste read as the apps read it, with the stand-in answering for
/// Hearth: asked when the gate says so, else (and when it finds nothing
/// to convert) read here.
fn read(text: &str, html: &str) -> Vec<Line> {
    let clip = Clip { text, html, plain: false };
    if may_need_reading(html, text) {
        let (kind, nodes) = standin::convert(html, text);
        if let Some(lines) = answered(kind, &nodes, &clip) {
            return lines;
        }
    }
    local_lines(&clip)
}

/// `text` pasted over `from..to` of `target`.
fn paste(target: &Line, from: u32, to: u32, text: &str) -> super::Pasted {
    into_line(target, from, to, read(text, ""), text)
}

/// Lines written short: kind, depth and quote where they are not body
/// text's, then the words (marks left out).
fn brief(lines: &[Line]) -> Vec<String> {
    lines
        .iter()
        .map(|l| {
            let words: String = l.runs.iter().map(|r| r.text.as_str()).collect();
            let mut s = format!("{:?}", l.kind);
            if l.depth > 0 {
                s.push_str(&format!(" d{}", l.depth));
            }
            if l.quote > 0 {
                s.push_str(&format!(" q{}", l.quote));
            }
            format!("{s}: {words}")
        })
        .collect()
}

#[test]
fn the_gate_asks_for_tables_and_markdown_only() {
    for text in [
        "# Title",
        "some **bold** words",
        "- item",
        "1. first",
        "a\tb\n1\t2",
        "• one\n• two",
        "> said",
        "| a | b |",
        "see [it](https://example.org)",
        "```\ncode\n```",
        "a `word` here",
    ] {
        assert!(may_need_reading("", text), "{text:?} is asked");
    }
    for text in
        ["Plain words, nothing more.", "snake_case_name and 2 * 3", "https://example.org/a_b", "one\ntwo", "a\tb", ""]
    {
        assert!(!may_need_reading("", text), "{text:?} is not asked");
    }
    // A table in the HTML is always asked; other formatted HTML never.
    assert!(may_need_reading("<p>x</p><TABLE><tr><td>1</td></tr></table>", "x"));
    assert!(!may_need_reading("<p><b>bold</b> **x**</p>", "bold **x**"));
    // HTML that only wraps text does not stand in the way.
    assert!(may_need_reading("<meta charset=\"utf-8\"><span># Title</span>", "# Title"));
}

#[test]
fn what_is_read_where() {
    // Formatted HTML is read here, as the web editor reads it itself.
    let rich = read("**not read**", "<p><b>bold</b></p>");
    assert_eq!(brief(&rich), ["Paragraph: bold"]);
    assert!(rich[0].runs[0].bold);
    // HTML that only wraps text: the text is read as Markdown.
    let raw = read("# Title\n\n- item", "<meta charset=\"utf-8\"><span># Title</span><br><span>- item</span>");
    assert_eq!(brief(&raw), ["Heading: Title", "Bullet d1: item"]);
    // Rows of cells with tabs between: a table.
    let rows = read("Name\tAge\nAda\t36", "");
    assert_eq!(brief(&rows), ["Table: "]);
    assert_eq!((rows[0].table.len(), rows[0].table[0].len(), rows[0].table[0][0].header), (2, 2, true));
    // Ordinary words: as they are, a line per line, empty lines too.
    assert_eq!(brief(&read("one\n\ntwo\n", "")), ["Paragraph: one", "Paragraph: ", "Paragraph: two"]);
    // Plain: the text as it is, whatever it holds.
    let plain = local_lines(&Clip { text: "# Title\n- item", html: "<h1>x</h1>", plain: true });
    assert_eq!(brief(&plain), ["Paragraph: # Title", "Paragraph: - item"]);
}

/// Hearth's blocks hold what a page's file can; the editors' lines hold
/// a little less, and nothing is lost on the way.
#[test]
fn hearths_blocks_become_lines() {
    let blocks: Vec<Node> = serde_json::from_str(
        r#"[{"type":"table","content":[{"type":"tableRow","content":[
              {"type":"tableHeader","content":[{"type":"paragraph","content":[{"type":"text","text":"Step"}]}]},
              {"type":"tableHeader","content":[{"type":"paragraph","content":[{"type":"text","text":"Notes"}]}]}]},
            {"type":"tableRow","content":[
              {"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"1"}]}]},
              {"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"first"}]},
                {"type":"bulletList","content":[{"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"a","marks":[{"type":"bold"}]}]}]},
                  {"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"b"}]}]}]}]}]}]},
           {"type":"orderedList","attrs":{"start":1},"content":[{"type":"listItem","content":[
              {"type":"paragraph","content":[{"type":"text","text":"Run"}]},
              {"type":"codeBlock","attrs":{"language":"sh"},"content":[{"type":"text","text":"make"}]}]},
             {"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"Wait"}]}]}]}]"#,
    )
    .unwrap();
    let lines = lines_of(&blocks);
    assert_eq!(brief(&lines), ["Table: ", "Ordered d1: Run", "Code: make", "Ordered d1: Wait"]);
    // A cell's paragraphs and items are its lines, marks kept.
    let cell: String = lines[0].table[1][1].runs.iter().map(|r| r.text.as_str()).collect();
    assert_eq!(cell, "first\u{2028}a\u{2028}b");
    assert!(lines[0].table[1][1].runs.iter().any(|r| r.bold && r.text == "a"));
    // Every line is one the editors can change.
    assert!(lines.iter().all(|l| l.kind != Kind::Opaque));
}

fn para(text: &str) -> Line {
    Line { level: 1, runs: vec![Run { text: text.into(), ..Default::default() }], ..Default::default() }
}

#[test]
fn one_line_joins_the_line_it_is_pasted_into() {
    let p = paste(&para("Hello world"), 6, 6, "**big** ");
    assert_eq!(brief(&p.lines), ["Paragraph: Hello big world"]);
    assert_eq!((p.caret_line, p.caret), (0, 10));
    assert!(p.lines[0].runs.iter().any(|r| r.bold && r.text == "big"));
    // Over a selection: it is replaced.
    let p = paste(&para("Hello world"), 6, 11, "there");
    assert_eq!(brief(&p.lines), ["Paragraph: Hello there"]);
    assert_eq!(p.caret, 11);
    // A heading pasted into words is its words; into an empty line, a heading.
    let p = paste(&para("ab"), 1, 1, "# X");
    assert_eq!(brief(&p.lines), ["Paragraph: aXb"]);
    let p = paste(&para(""), 0, 0, "# X");
    assert_eq!(brief(&p.lines), ["Heading: X"]);
    assert_eq!((p.caret_line, p.caret), (0, 1));
    // Offsets count UTF-16 units: the caret after a letter outside the
    // basic plane is two on.
    let p = paste(&para("a😀b"), 3, 3, "x");
    assert_eq!(brief(&p.lines), ["Paragraph: a😀xb"]);
    assert_eq!(p.caret, 4);
}

#[test]
fn several_lines_split_the_line() {
    let p = paste(&para("Hello world"), 6, 6, "one\n\n## Two\n\n- a\n- b\n\nend");
    assert_eq!(
        brief(&p.lines),
        ["Paragraph: Hello one", "Heading: Two", "Bullet d1: a", "Bullet d1: b", "Paragraph: endworld"]
    );
    assert_eq!((p.caret_line, p.caret), (4, 3));
    // A table last: the caret goes to the tail's line.
    let p = paste(&para("ab"), 1, 1, "| x |\n| - |\n| 1 |");
    assert_eq!(brief(&p.lines), ["Paragraph: a", "Table: ", "Paragraph: b"]);
    assert_eq!((p.caret_line, p.caret), (2, 0));
    // At the end of the page's words: a line to type in follows a table.
    let p = paste(&para(""), 0, 0, "| x |\n| - |\n| 1 |");
    assert_eq!(brief(&p.lines), ["Table: ", "Paragraph: "]);
    assert_eq!((p.caret_line, p.caret), (1, 0));
}

#[test]
fn a_paste_into_a_list_or_a_quote_stays_in_it() {
    let item = Line { kind: Kind::Bullet, depth: 2, carry: "{}".into(), checked: false, ..para("item ") };
    // Plain lines are items of the list.
    let p = paste(&item, 5, 5, "one\ntwo\nthree");
    assert_eq!(brief(&p.lines), ["Bullet d2: item one", "Bullet d2: two", "Bullet d2: three"]);
    assert_eq!((p.lines[0].carry.as_str(), p.lines[1].carry.as_str()), ("{}", ""));
    assert_eq!((p.caret_line, p.caret), (2, 5));
    // A list hangs at the item's level.
    let p = paste(&item, 5, 5, "- x\n  - y");
    assert_eq!(brief(&p.lines), ["Bullet d2: item ", "Bullet d2: x", "Bullet d3: y"]);
    // In a quote everything is quoted.
    let quoted = Line { quote: 1, ..para("said ") };
    let p = paste(&quoted, 5, 5, "more\n\n# Head");
    assert_eq!(brief(&p.lines), ["Paragraph q1: said more", "Heading q1: Head"]);
}

#[test]
fn code_takes_text_as_it_is() {
    let code = Line { kind: Kind::Code, ..para("ab") };
    let p = paste(&code, 1, 1, "# not a heading\n**x**");
    assert_eq!(brief(&p.lines), ["Code: a# not a heading\n**x**b"]);
    assert_eq!(p.caret, 22);
}

#[test]
fn a_paste_after_a_picture() {
    let picture = Line { kind: Kind::Image, src: "p.png".into(), ..Default::default() };
    let p = paste(&picture, 0, 0, "words");
    assert_eq!(brief(&p.lines), ["Image: ", "Paragraph: words"]);
    assert_eq!((p.caret_line, p.caret), (1, 5));
}

#[test]
fn a_paste_into_the_title() {
    // One line: into the title.
    let t = into_title("My note", 2, 2, read(" **new**", ""));
    assert_eq!((t.title.as_str(), t.in_title, t.caret), ("My new note", true, 6));
    assert!(t.lines.is_empty());
    // A whole note pasted into an empty title: its first line is the
    // title, the rest the page.
    let t = into_title("", 0, 0, read("# Trip\n\n- pack\n- book", ""));
    assert_eq!(t.title, "Trip");
    assert_eq!(brief(&t.lines), ["Bullet d1: pack", "Bullet d1: book"]);
    assert_eq!((t.in_title, t.caret_line, t.caret), (false, 1, 4));
    // A table first: the title stays.
    let t = into_title("T", 1, 1, read("| x |\n| - |\n| 1 |", ""));
    assert_eq!(t.title, "T");
    assert_eq!(brief(&t.lines), ["Table: ", "Paragraph: "]);
}
