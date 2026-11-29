// Writes tests/fixtures/hum.mp3: C4, E4 and G4 hummed for a second each, as a mono 16 kHz MP3.
//   node make-mp3.mjs <lamejs folder> <out file>
// lamejs is not a dependency of this repo: install it in a throwaway folder and pass it.
import { createRequire } from 'node:module'
import { readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'

const [lib, out] = process.argv.slice(2)
// The bundled build: the package's own entry leaves MPEGMode undefined under Node.
const bundle = createRequire(path.join(path.resolve(lib), 'package.json')).resolve('lamejs/lame.all.js')
const lamejs = new Function(readFileSync(bundle, 'utf8') + '; return lamejs')()
const rate = 16000
const pcm = []
for (const midi of [60, 64, 67]) {
  const hz = 440 * 2 ** ((midi - 69) / 12)
  for (let i = 0; i < rate; i++) pcm.push(Math.round(0.3 * 32767 * Math.sin(2 * Math.PI * hz * i / rate)))
  for (let i = 0; i < rate * 0.3; i++) pcm.push(0)
}
const encoder = new lamejs.Mp3Encoder(1, rate, 64)
const samples = Int16Array.from(pcm)
const parts = []
for (let i = 0; i < samples.length; i += 1152) parts.push(Buffer.from(encoder.encodeBuffer(samples.subarray(i, i + 1152))))
parts.push(Buffer.from(encoder.flush()))
writeFileSync(out, Buffer.concat(parts))
