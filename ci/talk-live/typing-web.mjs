// ci/talk-live/typing-web.mjs - Hearth's own web page for the live check
// of "typing…" (LiveTyping on the emulator beside it): a second person
// signed in to a real Hearth in Chromium, driven over HTTP by the test,
// which reaches it through adb reverse.
//
//   HN_LIVE_ORIGIN, HN_LIVE_USER_B, HN_LIVE_PASSWORD_B, HN_WEB_PORT;
//   screenshots into HN_WEB_SHOTS. Prints nothing of the account.
//
//   /time                      this machine's clock (ms)
//   /open?room=N               opens the chat; its name
//   /type?text=...&every=150   types with real keys, {first, last} (ms)
//   /send                      Enter
//   /clear                     empties the field
//   /log                       each change of the header's line and of the
//                              list's typing rows since the last /log
//   /switch?typing=true|false  the person's own Typing setting
//   /shot?name=...
import { createServer } from 'node:http'
import { chromium } from 'playwright'

const need = (n) => process.env[n] || (console.error(`${n} is not set`), process.exit(2))
const origin = new URL(need('HN_LIVE_ORIGIN')).origin
const shots = need('HN_WEB_SHOTS')
const browser = await chromium.launch()
const context = await browser.newContext({ baseURL: origin, locale: 'en-US', viewport: { width: 1280, height: 860 } })
const page = await context.newPage()

const signin = await page.request.post('/api/v1/auth/signin', {
  headers: { Origin: origin }, data: { login: need('HN_LIVE_USER_B'), password: need('HN_LIVE_PASSWORD_B') },
})
if (!signin.ok()) {
  console.error(`sign-in answered ${signin.status()}`)
  process.exit(1)
}
const { csrf } = await signin.json()

// Watched in the page every 25 ms: what a person looking at it sees.
await page.addInitScript(() => {
  const w = window
  w.typingLog = []
  let was = ''
  setInterval(() => {
    const header = document.querySelector('.talk-room-sub')?.textContent ?? ''
    const rows = [...document.querySelectorAll('.talk-row-line.typing')].map((e) => e.textContent)
    const now = JSON.stringify([header, rows])
    if (now === was) return
    was = now
    w.typingLog.push({ t: Date.now(), header, rows })
  }, 25)
})
await page.goto('/talk')
await page.getByRole('button', { name: 'New', exact: true }).first().waitFor({ timeout: 60_000 })

const field = () => page.locator('textarea[aria-label="Message"]').first()
const steps = {
  time: async () => ({ t: Date.now() }),
  open: async (q) => {
    await page.goto(`/talk/r/${Number(q.get('room'))}`)
    await field().waitFor({ timeout: 30_000 })
    await field().click()
    return { name: await page.locator('.talk-room-title h1').innerText() }
  },
  type: async (q) => {
    const first = Date.now()
    await field().pressSequentially(q.get('text'), { delay: Number(q.get('every') ?? 150) })
    return { first, last: Date.now() }
  },
  send: async () => {
    await field().press('Enter')
    return { t: Date.now() }
  },
  clear: async () => {
    await field().fill('')
    return {}
  },
  log: async () => page.evaluate(() => window.typingLog.splice(0)),
  switch: async (q) => {
    const typing = q.get('typing') === 'true'
    const r = await page.request.put('/api/v1/talk/settings', {
      headers: { Origin: origin, 'X-CSRF-Token': csrf }, data: { online: true, lastSeen: true, typing, requireTwoFactor: false },
    })
    if (!r.ok()) throw new Error(`settings answered ${r.status()}`)
    return { typing }
  },
  shot: async (q) => {
    await page.screenshot({ path: `${shots}/web-${q.get('name').replace(/[^a-z0-9-]/gi, '')}.png` })
    return {}
  },
}

createServer(async (req, res) => {
  const u = new URL(req.url, 'http://web')
  try {
    const step = steps[u.pathname.slice(1)]
    if (!step) throw new Error('no such step')
    res.end(JSON.stringify(await step(u.searchParams)))
  } catch (e) {
    res.statusCode = 500
    res.end(JSON.stringify({ error: String(e.message ?? e).split('\n')[0] }))
  }
}).listen(Number(need('HN_WEB_PORT')), '127.0.0.1', () => console.log('the web page is ready'))
