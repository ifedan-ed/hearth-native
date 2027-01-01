# The native PDF: the engine in the core (plan, phase 1)

Maintainer, 2026-12-01: "Fully native everything. PDF editors all things and
synced with web." This is section 2 of native-everything.md made
concrete for the core. Phase 1 (this branch, pdf-core) is the engine in
the core and its interface; the reader and editor screens come after, one
builder per platform.

## 1. Which engine, which parts

The engine is Hearth's own PdfCraft fork (projects/hearth-pdfcraft). The
core builds it at the commit in `core/crates/pdf/ENGINE_REV`, which is
the commit Hearth's `pdf/ENGINE_REV` pins for the server's edits and the
web's text editor. Moving one moves the other (section 9).

`crates/pdf` (hearth-core-pdf) links only these engine crates:

| Crate | What the core uses it for |
| --- | --- |
| pdfcraft-cos | the object layer: opening, copy-on-write edits, incremental saving |
| pdfcraft-model | the page tree |
| pdfcraft-annot | comments: reading them, `add_annotation` |
| pdfcraft-forms | fields: reading them, `set_value`, appearances |
| pdfcraft-organize | extract the requested page for that display copy |
| pdfcraft-render | the text layer (`filtered_text`: what the web's find and the server's `comment_add` read), the page geometry (`inspect`) and the save check (`check_pages`) |

Not linked: `pdfcraft-engine` (its session, undo history, JavaScript,
XFA, OCR, signing, export, compare), `pdfcraft-automation` (the server's
tool table), `ui-egui` and every UI crate. The engine crate alone, with
everything it pulls in, is 26.3 MB as a release library (x86-64, `opt-level
"s"`, LTO, stripped): over the core's 25 MB budget by itself, and it needs
aws-lc's C build for the phones. The original five crates, before the
display copy, measured 7.8 MB in the same build on 2026-12-02. Section 7
has the core's own figure.

The engine's crates are path dependencies on `.engine/pdfcraft` (not
committed). `ci/pdf-engine.sh unpack` writes it from the engine's git
folder (the checkout beside this repository's main checkout, or
`PDF_ENGINE_CHECKOUT`); the test machine gets it with the worktree. GitHub cannot
reach Forgejo, so `tools/export/public-mirror.sh` publishes the engine's
files at the pin as the tag `pdf-engine/<commit>` of the public copy
(fixed identity and date: the same commit every time; never moved; the
same forbidden-word, size and gitleaks checks; less
`engine-private-paths.txt`: its working notes, docs, tests, lock file).
`.github/actions/pdf-engine` checks it out in every job that builds the
core.

The engine's workspace replaces some crates.io packages (`[patch.crates-io]`:
hayro from craft-libs, its vendored lopdf and vello); a patch does not
reach a workspace that depends on it, so `core/Cargo.toml` repeats the
ones these crates use. `ci/pdf-engine.sh check` (the core lane, where
the engine's lock file is) holds those lines equal to the engine's, and
every package of crates/pdf's graph at the engine's locked version,
except those the rest of the core pinned first at newer patch releases
(`core/crates/pdf/engine-lock-shared.txt`: build tools, ICU data, url;
none writes PDF bytes).

## 2. Opening

The app opens the core's copy of the file: `Hearth::open(path)` (the copy
when current, fetched otherwise; offline, an older copy marked stale),
then `PdfDocument::open(local, password)`. The core reads the bytes once,
parses the object layer and inspects the pages' geometry; a password
error asks for the password and opens again. A stale copy opens and can
be edited; its save is sent like any other and Hearth answers with a
conflict if the file moved on (section 5).

## 3. Who draws, who edits

The platform draws the pages: PDFKit on Apple, `PdfRenderer` on Android,
faster on the device than a Rust rasteriser and with the platform's own
zoom, tiling and accessibility. The core gives each page's size as shown
(`page_sizes`, points after `/Rotate`), so both agree on geometry; the
screens' builders add the test that the platform's page sizes and text
positions agree with the core's on the corpus, page by page.

Android 15's default renderer skips stamps, ink and text boxes. Its
public text and highlight flags still skip stamps and ink. The opening
inspection already lists the pages with comments. When Android needs
a bitmap of one of those pages, the engine copies that page alone and
draws the visible comments into the copy. The app unlinks its temporary
file before writing any bytes and gives the open descriptor to
`PdfRenderer`. Thumbnails and full pages use the same bitmap cache.
Form widgets stay interactive in the real document. Saving and signing
use that document and never the temporary copy.

The engine does everything that reads or changes the file: text with
glyph boxes, selection (glyph under a point, word, copy text), search,
comments, forms, and saving. Places on a page cross the interface in view
space (points, top-left origin, y down, after `/Rotate`), the space the
engine's text layer and the server's tools use; the app scales by the
drawn page's size.

Later phases, same rule: signatures (drawn or typed marks are the
engine's Fill & Sign marks, written as on the web; PAdES signing stays on
Hearth, which holds the keys, the timestamp authority and the record of
docs/signing-legal.md: `signing-sign`), text edits (the web's in-place
editor is the engine's `pdf/text` crate built to WebAssembly and the
server's `edit_block`; the app either links that crate, after a size
check, or sends the edit to `pdf-edit` online: section 10), shapes and
the eraser (more `comment_add` kinds and `erase_ink`).

## 4. The same edits as the web

Hearth's PDF edits on the server are steps of the engine's automation
tools (`internal/pdfops` builds them; `hearth-pdf run` runs them):
`doc_open`, the edit, `doc_save` with `full: false`. Each call of the core
is that step, made from the same arguments through the same code:

| Core (crates/pdf) | Server step (Hearth) |
| --- | --- |
| `add_markup(page, Highlight or Underline, quads, style, contents, author)` | `comment_add` type `highlight` / `underline` with `quads` |
| `add_ink(page, strokes, style, contents, author)` | `comment_add` type `ink` with `strokes` |
| `add_note(page, at, text, color, author)` | `pdf-edit` op `note` → `comment_add` type `note` |
| `fill(values)` | `FillForm` → `form_fill` (the Copilot's fill, the step before signing) |
| `add_shape(page, Rectangle, Oval, Line or Arrow, style, contents, author)` | `comment_add` type `rectangle` / `oval` / `line` / `arrow` |
| `add_text_box(page, rect, text, font_size, style, author)` | `comment_add` type `textbox` |
| `delete_comment(page, index)` (the eraser, after `comment_at`) | `comment_delete` |
| `save` / `save_to` | `doc_save` with `full: false` |

The core converts view space with the engine's `PageInfo::view_to_user`
(in `f32`, as the tools do), starts from the engine's default style for
the shape and changes only what the call names, stamps the date from the
clock and a fresh `/NM`, and saves as the engine's session saves
(`/ModDate`, `drop_unlinked`, password fields cleared, the result read
back). `author` is the account's username, as the server signs comments.

`core/pdf-parity` proves it: a workspace of its own that builds the engine
whole, runs each edit both ways on the generated corpus with one pinned
clock, and compares the files byte for byte (the only bytes allowed to
differ are each comment's `/NM`: 36 characters the engine itself draws at
random, so two server runs differ there too). Cases: a highlight of found
text with a colour, an underline on a turned page with an opacity, ink
with a colour and width, a note as the web places it, a form filled
(text, check box, radio, combo), two edits in one save and a second save
on top.

Refused, with the document left as it was (every edit works on a copy):
an XFA form (`XfaForm`); a signed PDF until the person agrees that its
signatures may break (`Signed`, then `agree_signatures_may_break`, as the
web asks); the file's own permissions (`NotPermitted`); a form with
scripts beyond Acrobat's AF functions (`NeedsScripts`: the engine runs
those with a JavaScript engine the apps do not carry, so filling here
could differ from the web); a value of the wrong kind or an option the
field lacks (`BadValue`, all values or none).

The web's own comments are a different writer: the PDF workspace draws
highlights, ink and text boxes with pdf.js's editors and saves the file
pdf.js writes (`pdf-save`, PUT `/pdf/{id}/content?etag=`), while its
notes, stamps, fields and text edits are engine steps (`pdf-edit`). So a
highlight made in the app is the server's highlight, not pdf.js's; both
are standard `/Highlight` annotations each side reads (section 10).

Undo and redo (2026-12-04): each change keeps the document's object
layer as it was before (`history.rs`), so undo and redo step through the
edits in memory until a save, which clears them (a saved edit is undone
by Hearth's versions, as on the web). The screens draw from a copy the
core writes after each change (`write_shown`: the saved bytes while
nothing changed, else the document as it would be saved), so the
platform's renderer shows exactly what will be saved.

## 5. Saving back to Hearth

`PdfDocument::save_to(local)` writes the edits as an incremental update
into the core's copy (to a file beside it, renamed over it, so it is
never half written), then the app calls `Hearth::save_edit(path, local)`:
the files crate keeps the copy at the version the edit started from and
queues an upload that replaces only that version (the edit's base etag).
If the file changed on Hearth meanwhile, the upload is the transfers'
conflict (the person's choice, never an overwrite). Offline, it waits in
the queue like any upload and goes when Hearth answers. The web then
opens the same bytes.

## 6. Comments Hearth keeps outside the file

The reader's highlights and notes (`/reader/{id}/marks`: `reader-marks`,
`reader-mark-add`, `reader-mark-change`, `reader-mark-delete`) are kept
by Hearth, not in the PDF. A mark on a PDF is anchored as
`{"page": n, "rects": [[x0, y0, x1, y1], ...]}`: page from 1, boxes as
fractions of the page shown, top-left origin, one per line, rounded to
1/10000 (web/src/screens/reader/Pdf.tsx). `PdfDocument::mark_rects` gives
a selection in exactly that form, with its quote from `text_of`; the
reader's screens (native-everything.md section 3) keep the marks in the
store and send them as the files crate sends its changes (applied at
once, queued offline, sent in order), with the four operations added to
`core/api/operations.txt`. The PDF workspace's comments live in the file
(section 5), so the two never mix.

## 7. Size

The core's budget is 25 MB per architecture with every part (plan 2.4),
measured on the Android arm64 release library in the core lane
(`size.txt`). Before: 5,822,528 bytes (5.6 MiB). With crates/pdf
(the test machine's core lane, 2026-12-02): 15,888,872 bytes (15.2 MiB), so the
PDF engine costs 10.1 MB of the 25 MB, more than the x86-64 probe's
7.8 MB. Left for every later part (Talk's crypto, the reader): 9.1 MB.
Where the 10 MB goes is the first thing to measure before the next part
lands (the text layer pulls in the page interpreter, hayro, with its
font and image decoders; the engine's Inter and Dancing Script faces are
about 1 MB).

## 8. Speed

The plan's budgets are the app's; the core's share of each is a test
(`crates/pdf/tests/budgets.rs`, optimised build, `--profile budget`, in
the core lane), on a generated 500-page file, medians of five runs:

| Budget | The core's share | Build server (4 CPUs) | Dell (core lane) |
| --- | --- | --- | --- |
| First page drawn 200 ms from the cache | open the copy and know every page's size: 100 ms | 23 ms | 14 ms |
| Page turn 16 ms | a page's text layer read for the first time: 16 ms | 2.5 ms | 2.2 ms |
| Search over 500 pages, hits listed as found | first hit 100 ms, and well before the end; the whole search 1.5 s | 8 ms; 407 ms | 13 ms; 354 ms |

Search reads pages on up to eight threads, each with its own reader of
the file, and hands each page's hits out in page order as soon as the
pages before it are done; the listener can stop it at any hit. The
apps measure the whole budget (drawing included) on the devices.

## 9. Moving the engine

A change to the engine is a commit in projects/hearth-pdfcraft (its
AGENTS.md). Hearth pins it in `pdf/ENGINE_REV`; the core takes the same
commit into `core/crates/pdf/ENGINE_REV` in a commit of its own, runs
`ci/pdf-engine.sh unpack`, brings the patches and the lock file to the
engine's (`ci/pdf-engine.sh check`), and runs the core lane (parity and
budgets included); the mirror publishes the new `pdf-engine/` tag.

## 10. Decisions (2026-12-03) and what remains

- Done 2026-12-04 (build 16, item 4): the PDF screens on Android
  (PdfRenderer) and iPhone, iPad and Mac (PDFKit), reading (pages,
  thumbnails, the outline with places, search with hits as found, page
  jump), annotating (pen, highlighter, text box, shapes, eraser, undo),
  forms (text, check box, radio, choice; previous and next) and signing:
  marks saved on Hearth (`signing-marks`, `signing-mark-add`,
  `signing-mark-png`), certificates (`signing-certificates`) and
  `signing-sign` after the edits' conditional upload (the core waits for
  it; a conflict is the transfers' `changed`, never an overwrite), then
  the signed file fetched again. Forms with scripts offer Hearth's PDF
  page. The agreement tests: PdfAgreementTest (Android, the ink
  PdfRenderer draws against the engine's line boxes, and Android 15's
  own text where present) and PdfAgreementTests (Apple, PageSpace and
  PDFKit's characters against the engine's).

- The mirror: lopdf's default `chrono-clock` is dropped in the engine
  (projects/hearth-pdfcraft branch lopdf-no-clock, 46e48c9b: nothing reads
  a date in the machine's zone through lopdf; the engine asks chrono for
  its clock itself), which takes `iana-time-zone` and its per-platform crates out
  of the core's lock file and the library. It reaches the core with
  Hearth's pin (section 9: Hearth's PDF checks, then both pins move
  together). Until then the mirror's model-name check skips that one
  crate name in Cargo.lock files only (tools/export/public-allow.txt,
  applied by public-scan.py and tested by public-mirror.test.sh); the
  exception goes when the pin moves.
- The web's highlights and ink become engine steps (`pdf-edit`
  `comment_add`), so a comment is the same bytes wherever it is made: one
  engine path. After the app's PDF screen works, and the web must not get
  slower (its PDF specs' timings before and after).
- Text edits in the app: the engine's text crate (Hearth's `pdf/text`,
  the in-place editor the web runs as WebAssembly, with the block
  guard's checks) and the engine's line and block rewrite (pdfcraft-edit)
  fit: linked into the core in a probe on the test machine (2026-12-03), the
  Android arm64 library was 16,284,680 bytes against 15,888,872 without
  them (+0.4 MB; budget 25 MB), and the open and search budgets held
  (13 ms, first hit 6 ms, whole search 340 ms). So text edits work
  offline in the app, through the same code as the web's editor and the
  server's `edit_block`; they land with the editing screens.
- Forms with scripts stay refused in the app, with an "Open on the web"
  action on the refusal (the PDF screen opens the file's web page), never
  a dead end.
- craft-libs: Hearth's own copy is projects/craft-libs on Forgejo
  (private), made 2026-12-03 from the core's cargo copy of the pinned
  commit 0a6e42b8 (branch main and tag engine-pin there), never pulled
  from or sent to the original. The engine and the core still name the
  original's address in their manifests: GitHub's builds cannot reach
  Forgejo, so moving the address needs a public build copy of it (as the
  engine's pdf-engine/ tag), an engine commit and the core's patches
  together. Not done yet.
