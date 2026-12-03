// tools/crypt/web-vectors.mjs PKG OUT - writes Talk test vectors made by
// the web's own crypto (Hearth's WebAssembly build, as Talk's worker uses
// it: web/src/screens/talk/worker.ts, filecrypt.ts, callcrypt.ts), for
// the core's cross tests (crates/talk/tests/web.rs). Made-up people
// (Ada, user 7; Ben, user 9), a made-up room (42) and made-up words:
// never real data. Run after tools/crypt/build-web.sh:
//
//   node tools/crypt/web-vectors.mjs .work/webcrypt/pkg core/crates/talk/tests/web-vectors.json
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { createHash } from 'node:crypto'

const [pkg, out] = process.argv.slice(2)
const w = await import(join(process.cwd(), pkg, 'hearth_crypt_wasm.js'))
w.initSync({ module: readFileSync(join(pkg, 'hearth_crypt_wasm_bg.wasm')) })

const rnd = (n) => crypto.getRandomValues(new Uint8Array(n))
const b64 = (b) => Buffer.from(b).toString('base64')
const hex = (b) => Buffer.from(b).toString('hex')
const enc = new TextEncoder()
const ED = 5 + 1216 // where a public bundle's Ed25519 key starts

// Two people, each with Talk keys made as the worker's setup does.
function person(user) {
  const unlock = rnd(32)
  const ring = new w.WasmTalk(user)
  const made = JSON.parse(ring.createIdentity(unlock, user, 1))
  return { user, unlock, ring, public: Buffer.from(made.public, 'base64'), sealed: made.sealed, fingerprint: made.fingerprint }
}
const ada = person(7)
const ben = person(9)
for (const p of [ada, ben]) for (const q of [ada, ben]) if (p !== q) p.ring.addSigner(q.user, 1, q.public.subarray(ED))

// Room 42, generation 1, made by Ada and wrapped for both (the worker's
// generate).
const ROOM = 42
const g = JSON.parse(ada.ring.newGeneration(ROOM, 1))
const wraps = Object.fromEntries([ada, ben].map((p) => [p.user, b64(ada.ring.wrapFor(p.public, ROOM, 1))]))

// Messages Ada seals (the worker's seal and callSeal), each with what a
// reader must find in it.
const messages = []
const seal = (kind, ref, payload) => {
  const client = rnd(16)
  const body = ada.ring.seal(kind, ROOM, 1, ref, client, enc.encode(JSON.stringify(payload)))
  messages.push({ seq: messages.length + 1, kind, ref, client: hex(client), body: b64(body), payload })
}
seal(1, 0, { v: 1, text: 'Shall we meet on Thursday?' })
seal(1, 0, { v: 1, text: 'Thursday works.', reply: { seq: 1, from: 'Ada', text: 'Shall we meet on Thursday?' } })
seal(4, 1, { v: 1, emoji: '👍', on: true })
seal(2, 2, { v: 1, text: 'Thursday works, after noon.' })
seal(5, 0, { v: 1, notice: 'call', video: true, key: b64(rnd(32)) })
seal(1, 0, { v: 1, voice: { id: 13, key: b64(rnd(32)), mime: 'audio/webm', dur: 7, wave: b64(rnd(48)) } })
seal(3, 1, { v: 1 })

// A passkey's wrap of Ada's unlock key (the worker's addPrfWrap).
const credentialId = rnd(16)
const credHash = createHash('sha256').update(credentialId).digest()
const prf = rnd(32)
const prfWrap = w.talkPrfWrap(prf, ada.unlock, ada.user, credHash)

// A file sealed into the chat (filecrypt.ts's sealFile: 64 KiB chunks).
const fileKey = rnd(32)
const header = w.streamHeader(16, rnd(16))
const plain = Uint8Array.from({ length: 150_000 }, (_, i) => (i * 7) % 251)
const s = new w.WasmStream(fileKey, header)
const parts = [header]
const n = Math.ceil(plain.length / 65536)
for (let i = 0; i < n; i++) parts.push(s.sealChunk(i, i === n - 1, plain.subarray(i * 65536, (i + 1) * 65536)))

const vectors = {
  note: 'Made by tools/crypt/web-vectors.mjs with Hearth\'s WebAssembly crypto; made-up people and words.',
  hearthRev: (() => { try { return readFileSync(join(pkg, 'HEARTH_REV'), 'utf8').trim() } catch { return '' } })(),
  room: ROOM,
  people: [ada, ben].map((p) => ({ user: p.user, unlock: b64(p.unlock), public: b64(p.public), sealed: p.sealed, fingerprint: p.fingerprint })),
  generation: { gen: 1, creator: ada.user, creatorPgen: 1, commitment: g.commitment, signature: g.signature, wraps, key: g.key },
  messages,
  prf: { user: ada.user, credentialId: Buffer.from(credentialId).toString('base64url'), output: b64(prf), wrap: b64(prfWrap), input: hex(w.talkPrfInput()) },
  file: { key: b64(fileKey), plainLen: plain.length, sealed: b64(Buffer.concat(parts.map((p) => Buffer.from(p)))) },
}
writeFileSync(out, JSON.stringify(vectors, null, 1) + '\n')
console.log(`wrote ${out}: ${messages.length} messages, a PRF wrap, a ${plain.length}-byte file`)
