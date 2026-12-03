// tools/crypt/web-check.mjs PKG VECTORS - the other way round: opens, with
// the web's own crypto, what the core sealed (crates/talk/tests/
// core-vectors.json, written by the core's test with HN_WRITE_VECTORS=1):
// the core's identity, its generation's wrap, its messages, its PRF wrap
// and its sealed file must all open exactly as the web's worker opens
// them. Exits non-zero on any difference.
//
//   node tools/crypt/web-check.mjs .work/webcrypt/pkg core/crates/talk/tests/core-vectors.json
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import assert from 'node:assert/strict'

const [pkg, file] = process.argv.slice(2)
const w = await import(join(process.cwd(), pkg, 'hearth_crypt_wasm.js'))
w.initSync({ module: readFileSync(join(pkg, 'hearth_crypt_wasm_bg.wasm')) })
const v = JSON.parse(readFileSync(file, 'utf8'))
const b = (s) => Uint8Array.from(Buffer.from(s, 'base64'))
const ED = 5 + 1216

// Ben opens his identity with his unlock key (the worker's start).
const [ada, ben] = v.people
const ring = new w.WasmTalk(ben.user)
ring.openIdentity(b(ben.unlock), b(ben.sealed), b(ben.public), ben.user, 1)
ring.addSigner(ada.user, 1, b(ada.public).subarray(ED))
// Ada's generation, wrapped for Ben by the core, checked and opened.
const g = v.generation
const key = ring.openGeneration(b(g.wraps[ben.user]), v.room, g.gen, g.creator, g.creatorPgen, b(g.commitment), b(g.signature))
assert.equal(Buffer.from(key).toString('base64'), g.key)
// Every message the core sealed opens to its payload (the worker's open).
const bodies = v.messages.map((m) => b(m.body))
const all = Buffer.concat(bodies.map((x) => Buffer.from(x)))
const opened = JSON.parse(ring.openMany(all, Uint32Array.from(bodies, (x) => x.length)))
opened.forEach((o, i) => {
  assert.ok(!o.e, `message ${i} did not open: ${o.e}`)
  assert.equal(o.k, v.messages[i].kind)
  assert.equal(o.r, v.messages[i].ref)
  assert.deepEqual(o.p, v.messages[i].payload)
})
// The core's PRF wrap of Ada's unlock key opens with the passkey's output.
const unlock = w.talkPrfUnwrap(b(v.prf.output), b(v.prf.wrap), v.prf.user)
assert.equal(Buffer.from(unlock).toString('base64'), ada.unlock)
// The core's sealed file opens chunk by chunk (filecrypt.ts's openFile).
const sealed = b(v.file.sealed)
const h = JSON.parse(w.parseHeader(sealed))
const s = new w.WasmStream(b(v.file.key), sealed.subarray(0, h.headerLen))
const size = 1 << h.exp
const count = Math.max(1, Math.ceil(v.file.plainLen / size))
const out = []
for (let i = 0, at = h.headerLen; i < count; i++) {
  const len = Math.min(size, v.file.plainLen - i * size) + 16
  out.push(s.openChunk(i, i === count - 1, sealed.subarray(at, at + len)))
  at += len
}
const plain = Buffer.concat(out.map((x) => Buffer.from(x)))
assert.equal(plain.length, v.file.plainLen)
plain.forEach((x, i) => assert.equal(x, (i * 7) % 251))
console.log(`the web's crypto opened all of ${file}: ${v.messages.length} messages, the generation, the PRF wrap, the file`)
