// Writes remedyui/data/content.json from the shipped TypeScript, which stays the source of truth.
// Run from the repository root: npx vite-node remedyui/tools/export-data.ts
import { mkdirSync, writeFileSync } from 'node:fs'
import { lessons } from '../../src/course'
import { coachText } from '../../src/lessons'
import { teachingSongs } from '../../src/songbook'
mkdirSync('remedyui/data', { recursive: true })
writeFileSync('remedyui/data/content.json', JSON.stringify({ lessons, songs: teachingSongs, coachText }))
