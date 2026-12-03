// tools/talk/web-voice.mjs PLAYWRIGHT_DIR OUT - records a real voice
// message as the web's Talk records it in Chrome: MediaRecorder on the
// microphone, audio/webm (what web notes were before the web moved to MP4
// first), here from Chrome's fake microphone (a tone, no person's voice). The phones' repackaging is tested on it
// (crates/talk/tests/voice.rs, and the Apple app's playback test).
//
//   node tools/talk/web-voice.mjs ../hearth/web/node_modules/playwright core/crates/talk/tests/web-voice.webm
import { writeFileSync } from 'node:fs'
import { resolve } from 'node:path'

const [pw, out] = process.argv.slice(2)
const { chromium } = await import(resolve(pw, 'index.mjs'))
const browser = await chromium.launch({
  channel: 'chrome',
  args: ['--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', '--autoplay-policy=no-user-gesture-required'],
})
const page = await browser.newPage()
// A secure context (the microphone needs one): a page of our own at an
// https address answered here, never fetched from anywhere.
await page.route('https://voice.test/**', (r) => r.fulfill({ contentType: 'text/html', body: '<!doctype html><title>voice</title>' }))
await page.goto('https://voice.test/')
const b64 = await page.evaluate(async () => {
  const stream = await navigator.mediaDevices.getUserMedia({ audio: true })
  const type = 'audio/webm'
  if (!MediaRecorder.isTypeSupported(type)) throw new Error('no WebM recording here')
  const rec = new MediaRecorder(stream, { mimeType: type })
  const chunks = []
  rec.ondataavailable = (e) => chunks.push(e.data)
  const done = new Promise((r) => (rec.onstop = r))
  rec.start()
  await new Promise((r) => setTimeout(r, 2500))
  rec.stop()
  await done
  stream.getTracks().forEach((t) => t.stop())
  const buf = new Uint8Array(await new Blob(chunks, { type }).arrayBuffer())
  let s = ''
  for (let i = 0; i < buf.length; i += 0x8000) s += String.fromCharCode(...buf.subarray(i, i + 0x8000))
  return btoa(s)
})
await browser.close()
const bytes = Buffer.from(b64, 'base64')
writeFileSync(out, bytes)
console.log(`wrote ${out}: ${bytes.length} bytes of audio/webm from Chrome's MediaRecorder`)
