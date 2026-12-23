#!/usr/bin/env node
// Generates ui/src/engine/fixtures/manifest.json from docs/spec/interface/18-config-manifest.md.
// FROZEN with the TypeScript mock (ADR-0028): the committed fixture matches the spec of 2026-11-14 and
// is not regenerated. Running this against today's spec would change the frozen mock. The Rust
// engine generates its own config schema; this script is deleted with the mock.
// The spec table is the single declaration of every setting (REQ-CFG-001); the UI form and
// the mock ConfigAuthority are generated from it. Run: node scripts/gen-manifest.mjs
import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = join(fileURLToPath(new URL('.', import.meta.url)), '..')
const md = readFileSync(join(ROOT, 'docs/spec/interface/18-config-manifest.md'), 'utf8').split('\n')

const ITEMS = {
  shield: ['rapid', 'day'],
  venue: ['ibkr', 'tastytrade', 'schwab', 'tradier'],
  instrument: ['SPX', 'SPY', 'ES', 'NQ', 'QQQ', 'IWM'],
  structure: ['credit_spread', 'debit_spread', 'iron_condor', 'straddle', 'strangle'],
  lane: ['spx_oss_2m', 'es_5pt_scalper'],
  'oss-scanner': ['spx_oss_call_2m', 'spx_oss_put_2m'],
  'und-scanner': ['es_5pt_move_call', 'spy_5pt_move_put'],
  'alert-lane': ['critical', 'trade', 'info'],
}

const cells = (row) => row.trim().replace(/^\||\|$/g, '').split('|').map((c) => c.trim())
const SECTION_SLUG = (s) => s.toLowerCase().replace(/&/g, 'and').replace(/[^a-z0-9]+/g, '_').replace(/^_|_$/g, '')

function parseDefault(text, idx, type) {
  let t = text
  if (t.includes(' / ')) t = t.split(' / ')[idx] ?? t.split(' / ')[0]
  t = t.replace(/\(.*?\)/g, '').trim()
  if (type === 'bool') return /^(true|on|yes)\b/i.test(t)
  if (['int', 'pct', 'px', 'money', 'minutes', 'seconds'].includes(type)) {
    const n = Number(t.replace(/,/g, '').split(/\s/)[0])
    return Number.isFinite(n) ? n : t
  }
  return t
}

function parseBounds(text) {
  const m = text.replace(/,/g, '').match(/^(-?[\d.]+)\s*[–-]\s*(-?[\d.]+)/)
  return m ? { min: Number(m[1]), max: Number(m[2]) } : {}
}

const fields = []
let section = null
let inTable = false
for (const line of md) {
  if (line.startsWith('## ') && !line.startsWith('## Manifest')) { section = line.slice(3).trim(); inTable = false; continue }
  if (line.startsWith('| Field id')) { inTable = true; continue }
  if (!inTable || !line.startsWith('|') || line.startsWith('|---')) { if (!line.startsWith('|')) inTable = false; continue }
  const [rawId, type, def, bounds, activation, req] = cells(line)
  const id = rawId.replace(/`/g, '')
  const tmpl = id.match(/\{(\w+)\}/)?.[1]
  let key = tmpl
  if (tmpl === 'scanner') key = id.startsWith('oss.') ? 'oss-scanner' : 'und-scanner'
  if (tmpl === 'lane' && id.startsWith('alerts.')) key = 'alert-lane'
  const items = key ? ITEMS[key] : [null]
  if (key && !items) continue // e.g. {event}: rendered as a single routing matrix
  items.forEach((item, i) => {
    const concrete = item ? id.replace(`{${tmpl}}`, item) : id
    let d = parseDefault(def, key === 'shield' || key === 'alert-lane' ? i : 0, type.split(' ')[0])
    if (key === 'venue' && concrete.endsWith('.ack_timeout_ms')) d = item === 'ibkr' ? 3000 : 5000
    if (concrete === 'venue.ibkr.enabled' || concrete === 'venue.tastytrade.enabled') d = true
    if (key === 'structure') d = ['credit_spread', 'debit_spread', 'iron_condor'].includes(item) // REQ-SPR-001
    fields.push({
      id: concrete, template: id, item, section, sectionKey: SECTION_SLUG(section),
      type: type.split(' ')[0], typeText: type, default: d, defaultText: def, boundsText: bounds,
      ...parseBounds(bounds), activation, req,
    })
  })
}

const out = join(ROOT, 'ui/src/engine/fixtures/manifest.json')
writeFileSync(out, JSON.stringify({ generatedFrom: 'docs/spec/18-config-manifest.md', fields }, null, 1) + '\n')
console.log(`manifest: ${fields.length} concrete fields in ${new Set(fields.map((f) => f.section)).size} sections → ${out}`)
