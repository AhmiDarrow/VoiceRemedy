// Pictures the shipped web app (the specification for the RemedyUI port) in every state that
// PARITY.md lists, at a desktop and a phone size, with headless Edge.
//
//   node capture-old.mjs <built dist folder> <out folder> [playwright-core folder]
//
// playwright-core is not a dependency of this repo: install it in a throwaway folder and pass
// that folder. The microphone is a stub (an oscillator the script tunes), the browser is muted,
// and nothing is sent anywhere: the page is served from 127.0.0.1 by this script.
import { createServer } from 'node:http'
import { readFile, mkdir } from 'node:fs/promises'
import { createRequire } from 'node:module'
import path from 'node:path'

const [dist, out, pw = '.'] = process.argv.slice(2)
if (!dist || !out) { console.error('usage: node capture-old.mjs <dist> <out> [playwright-core folder]'); process.exit(2) }
const { chromium } = createRequire(path.join(path.resolve(pw), 'package.json'))('playwright-core')
await mkdir(out, { recursive: true })

const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.wav': 'audio/wav', '.svg': 'image/svg+xml', '.png': 'image/png', '.json': 'application/json', '.webmanifest': 'application/manifest+json', '.woff2': 'font/woff2' }
const server = createServer(async (req, res) => {
  const url = decodeURIComponent(new URL(req.url, 'http://x').pathname)
  const file = path.join(dist, url === '/' ? 'index.html' : url)
  try { const body = await readFile(file); res.writeHead(200, { 'content-type': types[path.extname(file)] ?? 'application/octet-stream' }); res.end(body) }
  catch { res.writeHead(404); res.end() }
})
await new Promise(r => server.listen(0, '127.0.0.1', r))
const origin = `http://127.0.0.1:${server.address().port}`

// The microphone: an oscillator at window.__vr.hz, silent while __vr.on is false. A mode makes
// the "singer" land on a verdict: great, low, high, octave, steady, coverage or silent.
const stub = () => {
  const vr = window.__vr = { hz: 440, on: true, deny: false, delay: 0, failStore: false, mode: '', target: 60, turns: 0 }
  const real = Storage.prototype.setItem
  Storage.prototype.setItem = function (k, v) { if (vr.failStore) throw new DOMException('full', 'QuotaExceededError'); return real.call(this, k, v) }
  const hz = cents => 440 * 2 ** ((vr.target - 69 + cents / 100) / 12)
  let wasTurn = false
  setInterval(() => {
    const turn = (document.querySelector('.teacher-caption')?.textContent ?? '').startsWith('Your turn')
    if (turn && !wasTurn) vr.turns++
    wasTurn = turn
    const m = vr.mode
    if (!m) return
    vr.on = m !== 'silent' && !(m === 'coverage' && vr.turns > 1)
    vr.hz = hz({ great: 0, low: -80, high: 80, octave: -1200, steady: [-60, 0, 60][Math.floor(Date.now() / 100) % 3], coverage: 0, silent: 0 }[m])
  }, 20)
  navigator.mediaDevices.getUserMedia = async () => {
    if (vr.deny) throw new DOMException('declined', 'NotAllowedError')
    if (vr.delay) await new Promise(r => setTimeout(r, vr.delay))
    const ctx = new AudioContext(); await ctx.resume()
    const osc = ctx.createOscillator(), gain = ctx.createGain(), dest = ctx.createMediaStreamDestination()
    osc.connect(gain); gain.connect(dest); osc.start()
    setInterval(() => { osc.frequency.value = vr.hz; gain.gain.value = vr.on ? 0.3 : 0 }, 20)
    return dest.stream
  }
}

const sizes = [[900, 880], [390, 800]]
const browser = await chromium.launch({ channel: 'msedge', headless: true, args: ['--mute-audio', '--autoplay-policy=no-user-gesture-required'] })
const context = await browser.newContext({ viewport: { width: 900, height: 880 }, deviceScaleFactor: 1 })
await context.addInitScript(stub)
const page = await context.newPage()
const button = name => page.getByRole('button', { name, exact: true })
const set = values => page.evaluate(v => Object.assign(window.__vr, v), values)
const caption = () => page.locator('.teacher-caption').textContent()
const until = async (what, test, ms = 90000) => {
  const end = Date.now() + ms
  while (Date.now() < end) { if (await test()) return; await page.waitForTimeout(40) }
  throw new Error('never happened: ' + what)
}
const captionIs = (what, f) => until(what, async () => f(await caption()))
const prefs = { base: 60, voice: true, gentle: false, mode: 'echo', lessonId: 'match', locale: 'en' }

/** A fresh start: storage cleared, then the given preferences and history. */
async function fresh(p = {}, history = [], query = '') {
  await page.goto(origin + '/')
  await page.evaluate(([p, h]) => { localStorage.clear(); localStorage.setItem('voiceremedy.preferences.v1', JSON.stringify(p)); localStorage.setItem('voiceremedy.sessions.v1', JSON.stringify(h)) }, [{ ...prefs, ...p }, history])
  await page.goto(origin + '/' + query)
  await page.waitForSelector('.coach-app')
}

/** One picture per size; `at` scrolls that element to the top first. */
async function shot(name, at, all = true) {
  for (const [width, height] of all ? sizes : sizes.slice(0, 1)) {
    await page.setViewportSize({ width, height })
    await page.waitForTimeout(120)
    if (at) await page.locator(at).first().evaluate(e => e.scrollIntoView({ block: 'start' }))
    else await page.evaluate(() => window.scrollTo(0, 0))
    await page.screenshot({ path: path.join(out, `vr-old-${name}-${width}.png`) })
  }
  await page.setViewportSize({ width: 900, height: 880 })
  console.log('shot', name)
}

// Ready, the three disclosures, and every language.
await fresh()
await shot('ready')
for (const [i, name] of ['options', 'how', 'about'].entries()) {
  await page.locator('details.coach-options summary').nth(i).click()
  await shot('open-' + name, `details.coach-options >> nth=${i}`)
  await page.locator('details.coach-options summary').nth(i).click()
}
for (const lang of ['en', 'es', 'fr', 'de', 'pt-BR', 'it', 'ru', 'pl', 'ja', 'ko', 'zh-CN']) {
  await fresh({ locale: lang }, [], '?lang=' + lang)
  await shot('lang-' + lang)
}

// Teaching with the voice, then a lesson with words through each practice phase.
await fresh({ lessonId: 'melody' })
await button('Start my lesson').click()
await page.waitForTimeout(300)
await shot('teaching-voice')
const phases = [['listen', c => c.startsWith('Listen to my note')], ['settle', c => c.startsWith('Get ready')], ['sing', c => c.startsWith('Your turn')], ['rest', c => c.startsWith('Take an easy')]]
for (const [width, height] of sizes) {
  await page.setViewportSize({ width, height })
  for (const [name, test] of phases) {
    await captionIs(name, test)
    await page.waitForTimeout(name === 'listen' ? 60 : 300)
    await page.screenshot({ path: path.join(out, `vr-old-practice-${name}-${width}.png`) })
  }
}
await page.setViewportSize({ width: 900, height: 880 })
await button('Pause session').click()
await shot('paused')

// Teaching without the voice, the microphone opening, and a preview.
await fresh({ voice: false, lessonId: 'melody' })
await button('Start my lesson').click()
await shot('teaching-silent')
await set({ delay: 4000 })
await button('I’m ready to sing').click()
await shot('practice-opening')
await button('Pause session').click()
await set({ delay: 0 })
await button('Hear the melody').click()
await shot('previewing')
await button('Stop melody').click()

// Feedback for each verdict, on the one-note lesson.
for (const mode of ['great', 'low', 'high', 'steady', 'coverage', 'octave', 'silent']) {
  const spoken = mode === 'great'
  await fresh({ voice: spoken })
  await set({ mode, target: 60, turns: 0 })
  await button('Start my lesson').click()
  if (!spoken) await button('I’m ready to sing').click()
  await until('feedback ' + mode, () => page.locator('.heard-note').count(), 120000)
  const name = mode === 'silent' ? 'no-signal' : mode
  if (spoken) { await shot('feedback-speaking'); await until('voice ends', async () => !(await button('Stop coach voice').count())) }
  await shot('feedback-' + name)
  if (mode === 'octave') { await button('Match my octave').click(); await page.waitForTimeout(300); await shot('placement-moved'); await button('Pause session').click() }
}

// The note finder's five states.
await fresh({ voice: false })
await button('Find my note and octave').click()
await shot('finder-ready', '.finder-card')
await set({ delay: 4000, mode: '', on: true, hz: 440 })
await button('Find my note').click()
await shot('finder-opening', '.finder-card')
await until('finder listening', () => page.locator('.finder-listening').count())
await set({ delay: 0 })
await shot('finder-listening', '.finder-card')
await until('finder done', () => page.locator('.finder-answer').count())
await shot('finder-done', '.finder-card')
await button('Use A4').click()
await shot('placement-hum')
await button('Find my note and octave').click()
await set({ on: false })
await button('Find my note').click()
await until('finder done', () => page.locator('.finder-answer').count())
await shot('finder-retry', '.finder-card')
await set({ on: true })
await page.locator('.coach-header button').click()
await button('Try the hum again').click()
await page.waitForTimeout(200)
await shot('finder-explaining', '.finder-card')
await button('Cancel note finder').click()

// The songbook: progress marks, a search, and nothing found.
const done = id => ({ id: 'seed-' + id, date: '2026-11-01T10:00:00.000Z', exercise: id, seconds: 30, samples: 60, accuracy: 80, offset: 0, steadiness: 10, low: 59, high: 61, base: 60, mode: 'echo', gentle: false, notes: [], coverage: 1, voicedSeconds: 5, participation: 1 })
await fresh({ voice: false }, [done('mary-1'), done('mary-2'), done('twinkle-whole')])
await button('Teach me a song').click()
await shot('songbook', 'section[aria-label="Songbook"]')
await page.getByRole('searchbox').fill('twin')
await shot('songbook-search', 'section[aria-label="Songbook"]')
await page.getByRole('searchbox').fill('zzzz')
await shot('songbook-empty', 'section[aria-label="Songbook"]')

// The importer: empty, a loaded file, the estimated notes, edits and errors.
const wav = (notes, rate = 16000) => {
  const samples = []
  for (const [midi, seconds] of notes) for (let i = 0; i < seconds * rate; i++) samples.push(midi ? 0.3 * Math.sin(2 * Math.PI * 440 * 2 ** ((midi - 69) / 12) * i / rate) : 0)
  const b = Buffer.alloc(44 + samples.length * 2)
  b.write('RIFF', 0); b.writeUInt32LE(36 + samples.length * 2, 4); b.write('WAVEfmt ', 8); b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22)
  b.writeUInt32LE(rate, 24); b.writeUInt32LE(rate * 2, 28); b.writeUInt16LE(2, 32); b.writeUInt16LE(16, 34); b.write('data', 36); b.writeUInt32LE(samples.length * 2, 40)
  samples.forEach((s, i) => b.writeInt16LE(Math.round(s * 32767), 44 + i * 2))
  return b
}
await fresh({ voice: false })
await button('Upload a song').click()
await shot('importer', '.song-import')
await page.locator('.song-file input').setInputFiles({ name: 'short.wav', mimeType: 'audio/wav', buffer: wav([[60, 0.5]]) })
await until('duration error', () => page.locator('.song-import .coach-error').count())
await shot('importer-error-duration', '.song-import')
await page.locator('.song-file input').setInputFiles({ name: 'My hum.wav', mimeType: 'audio/wav', buffer: wav([[60, 1], [0, 0.3], [64, 1], [0, 0.3], [67, 1], [0, 0.4]]) })
await until('loaded', () => button('Find the melody').count())
await shot('importer-loaded', '.song-import')
await button('Find the melody').click()
await until('notes', () => page.locator('.import-notes > div').count())
await shot('importer-notes', '.song-import')
await page.getByRole('combobox', { name: 'Pitch for note 1' }).selectOption('62')
await button('Remove note 2').click()
await button('Add a note').click()
await shot('importer-edited', '.song-import')
await page.locator('.song-import input[maxlength="500"]').fill('la')
await button('Teach me this melody').click()
await shot('importer-error', '.song-import')

// Microphone declined, and storage that cannot be written.
await fresh({ voice: false })
await set({ deny: true })
await button('Start my lesson').click()
await button('I’m ready to sing').click()
await until('mic error', () => page.locator('.coach-error').count())
await shot('mic-error')
await fresh({ voice: false })
await set({ failStore: true })
await button('A little higher').click()
await until('storage error', () => page.locator('.coach-error').count())
await shot('storage-error')

await browser.close()
server.close()
