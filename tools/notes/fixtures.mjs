// tools/notes/fixtures.mjs - the Notes core's compatibility fixtures, made
// by the libraries Hearth's web editor runs (Yjs, @tiptap/y-tiptap,
// perfect-freehand), at the versions in tools/notes/package.json, which
// are the web's own (Hearth's web/package.json).
//
//   tools/notes/fixtures.sh            # writes core/crates/notes/tests/fixtures
//   tools/notes/fixtures.sh --check    # reads the core's own states back
//
// What it writes, per syntax vector of Hearth's docs/notes-syntax:
//   yjs/<name>.bin  the co-editing state the web makes from the vector's
//                   document (prosemirrorJSONToYDoc's conversion, field
//                   "default", client id 1),
//                   which the core must read back to the same document;
//   freehand.json   perfect-freehand's outlines for a set of strokes, which
//                   the core's port must match point for point.
// --check reads core/crates/notes/tests/fixtures/core-yjs/*.bin (states the
// core wrote: seeded from a document, and edited by the core's
// reconciler) with y-tiptap and compares them with the .json beside each,
// so a state the core sends is one the web reads as meant.
//
// The schema is the web editor's (web/src/screens/notes/extensions.ts):
// the same extensions and the same node names and attributes, without the
// views, which the co-editing state never sees.
import fs from 'node:fs'
import path from 'node:path'
import { Node, getSchema } from '@tiptap/core'
import StarterKit from '@tiptap/starter-kit'
import { TaskItem, TaskList } from '@tiptap/extension-list'
import { TableKit } from '@tiptap/extension-table'
import Highlight from '@tiptap/extension-highlight'
import { Node as PMNode } from '@tiptap/pm/model'
import { prosemirrorToYXmlFragment, yDocToProsemirrorJSON } from '@tiptap/y-tiptap'
import * as Y from 'yjs'
import { getStroke } from 'perfect-freehand'

const [vectors, out, mode] = process.argv.slice(2)
if (!vectors || !out) {
  console.error('usage: node fixtures.mjs VECTORS_DIR FIXTURES_DIR [--check]')
  process.exit(2)
}

// Notes' own blocks: atoms with the attributes the web gives them.
const atom = (name, attrs, group = 'block') => Node.create({
  name, group, atom: true, inline: group === 'inline',
  addAttributes: () => Object.fromEntries(attrs.map((a) => [a, { default: a === 'source' ? '' : null }])),
})
const schema = getSchema([
  StarterKit.configure({ undoRedo: false, link: { openOnClick: false, autolink: true, HTMLAttributes: { rel: 'noopener noreferrer', target: null }, isAllowedUri: () => true } }),
  TaskList,
  TaskItem.configure({ nested: true }),
  TableKit.configure({ table: { resizable: false } }),
  Highlight,
  atom('image', ['src', 'alt', 'title']),
  atom('attachment', ['src', 'name']),
  atom('ink', ['src']),
  atom('sketch', ['src']),
  Node.create({ name: 'markdown', group: 'block', content: 'text*', marks: '', code: true, defining: true }),
  atom('markdownInline', ['source'], 'inline'),
])

// clean drops what the editor adds and no file holds (the web's own
// syntax.test.ts does the same): attributes at their defaults, a link's
// rel and target, and marks in a fixed order.
function clean(n) {
  const o = { type: n.type }
  if (n.text !== undefined) o.text = n.text
  if (n.attrs) {
    const a = {}
    // Sorted by name: the order of attributes means nothing.
    for (const [k, v] of Object.entries(n.attrs).sort(([x], [y]) => x.localeCompare(y))) if (v !== null && v !== undefined && v !== '') a[k] = v
    if (Object.keys(a).length) o.attrs = a
  }
  if (n.marks?.length) {
    o.marks = n.marks.map((m) => (m.type === 'link' ? { type: 'link', attrs: { href: m.attrs?.href } } : { type: m.type }))
      .sort((a, b) => a.type.localeCompare(b.type))
  }
  if (n.content?.length) o.content = n.content.map(clean)
  return o
}

const same = (a, b) => JSON.stringify(clean(a)) === JSON.stringify(clean(b))

if (mode === '--check') {
  const dir = path.join(out, 'core-yjs')
  let bad = 0, n = 0
  for (const f of fs.readdirSync(dir).filter((f) => f.endsWith('.bin')).sort()) {
    const want = JSON.parse(fs.readFileSync(path.join(dir, f.replace(/\.bin$/, '.json')), 'utf8'))
    const doc = new Y.Doc()
    Y.applyUpdate(doc, fs.readFileSync(path.join(dir, f)))
    const got = yDocToProsemirrorJSON(doc, 'default')
    // The editor must accept it as a document of its schema, too.
    PMNode.fromJSON(schema, got).check()
    n++
    if (!same(got, want)) {
      bad++
      console.error(`DIFFERS: ${f}\n  web read: ${JSON.stringify(clean(got))}\n  core meant: ${JSON.stringify(clean(want))}`)
    }
  }
  console.log(`core states read by the web: ${n - bad} of ${n} as meant`)
  process.exit(bad || n === 0 ? 1 : 0)
}

fs.mkdirSync(path.join(out, 'yjs'), { recursive: true })
let count = 0
for (const f of fs.readdirSync(vectors).filter((f) => f.endsWith('.json')).sort()) {
  const json = JSON.parse(fs.readFileSync(path.join(vectors, f), 'utf8'))
  PMNode.fromJSON(schema, json).check()
  // prosemirrorJSONToYDoc's own conversion, on a document with a fixed
  // client id so the fixtures are the same bytes on every run.
  const ydoc = new Y.Doc()
  ydoc.clientID = 1
  prosemirrorToYXmlFragment(PMNode.fromJSON(schema, json), ydoc.getXmlFragment('default'))
  fs.writeFileSync(path.join(out, 'yjs', f.replace(/\.json$/, '.bin')), Y.encodeStateAsUpdate(ydoc))
  fs.copyFileSync(path.join(vectors, f), path.join(out, 'yjs', f))
  count++
}

// Strokes for the outline port: a pen with pressure, a finger (no
// pressure: 0.5 throughout, simulated), a highlighter, a dot, a fast
// zig-zag, a two-point dash, each finished and one still being drawn.
// The options are the web's (ink.ts, outlinePoints(), as live since
// notes-ink-2): copied here, so a change on the web shows as a failing
// fixture until the port follows.
function outlinePoints(s, simulate, live) {
  const common = { smoothing: 0.62, streamline: 0.5, last: !live }
  if (s.hl) return getStroke(s.p, { ...common, size: s.s, thinning: 0, streamline: 0.6, simulatePressure: false })
  if (simulate) {
    const thinning = 0.2
    return getStroke(s.p, {
      ...common, size: s.s * 0.92, thinning, simulatePressure: true,
      start: { taper: s.s * 3, easing: (t) => t * (2 - t) },
      end: { taper: live ? 0 : s.s * 5, easing: (t) => t * (2 - t) },
    })
  }
  const thinning = 0.65
  return getStroke(s.p, {
    ...common, size: (s.s * 1.2) / (1 + thinning), thinning, simulatePressure: false,
    start: { taper: s.s * 1.5 },
    end: { taper: live ? 0 : s.s * 2.5 },
  })
}
const line = (n, f) => Array.from({ length: n }, (_, i) => f(i))
const strokes = [
  { s: 3, hl: false, p: line(40, (i) => [10 + i * 5, 50 + Math.sin(i / 4) * 20, 0.3 + (i % 10) / 20]) },
  { s: 1.5, hl: false, p: line(25, (i) => [100 + i * 3, 30 + i * 2, 0.5]) },
  { s: 18, hl: true, p: line(30, (i) => [20 + i * 8, 120, 0.5]) },
  { s: 5, hl: false, p: [[50, 50, 0.5]] },
  { s: 5, hl: false, p: [[50, 50, 0.7]] },
  { s: 3, hl: false, p: line(20, (i) => [200 + (i % 2) * 30, 10 + i * 6, 0.7]) },
  { s: 3, hl: false, p: [[10, 10, 0.5], [60, 40, 0.5]] },
  { s: 5, hl: false, p: line(60, (i) => [i * 4, 100 + Math.cos(i / 6) * 30, 0.5]) },
]
const freehand = []
for (const st of strokes) {
  const simulate = st.p.every((p) => p[2] === 0.5)
  for (const live of [false, true]) freehand.push({ ...st, simulate, live, outline: outlinePoints(st, simulate, live) })
}
fs.writeFileSync(path.join(out, 'freehand.json'), JSON.stringify(freehand))
console.log(`wrote ${count} states and ${freehand.length} outlines`)
