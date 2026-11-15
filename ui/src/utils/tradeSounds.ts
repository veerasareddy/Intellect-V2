/**
 * Trade sound notifications — Web Audio API based.
 * No external audio files needed; all chimes are synthesized programmatically.
 *
 * A shared library of quality chime presets (SOUND_PRESETS). Each trade event
 * category (orders / fills / sells / rejections) independently:
 *   - can be toggled on/off       → 'intellect_sound_prefs'
 *   - picks any preset from lib    → 'intellect_sound_choice'
 *
 * Public:
 *   tradeSounds.submitted() / buyFilled() / sellFilled() / rejected()
 *   tradeSounds.testCategory(cat)   — preview the category's chosen preset
 *   tradeSounds.testPreset(id)      — preview any preset by id
 */

type OscType = OscillatorType

// ── Categories & on/off prefs ────────────────────────────────────────

export type SoundCategory = 'orders' | 'fills' | 'sells' | 'rejections'

const STORAGE_KEY = 'intellect_sound_prefs'

const DEFAULT_PREFS: Record<SoundCategory, boolean> = {
  orders: true,
  fills: true,
  sells: true,
  rejections: true,
}

export function getSoundPrefs(): Record<SoundCategory, boolean> {
  try {
    const raw = localStorage.getItem(STORAGE_KEY)
    if (raw) return { ...DEFAULT_PREFS, ...JSON.parse(raw) }
  } catch {}
  return { ...DEFAULT_PREFS }
}

export function setSoundPrefs(prefs: Record<SoundCategory, boolean>): void {
  try { localStorage.setItem(STORAGE_KEY, JSON.stringify(prefs)) } catch {}
}

// ── Per-category preset choice ───────────────────────────────────────

const CHOICE_KEY = 'intellect_sound_choice'

const DEFAULT_CHOICE: Record<SoundCategory, string> = {
  orders: 'blip',
  fills: 'glock_up',
  sells: 'cash',
  rejections: 'buzz',
}

export function getSoundChoices(): Record<SoundCategory, string> {
  try {
    const raw = localStorage.getItem(CHOICE_KEY)
    if (raw) return { ...DEFAULT_CHOICE, ...JSON.parse(raw) }
  } catch {}
  return { ...DEFAULT_CHOICE }
}

export function setSoundChoice(category: SoundCategory, presetId: string): void {
  const c = getSoundChoices()
  c[category] = presetId
  try { localStorage.setItem(CHOICE_KEY, JSON.stringify(c)) } catch {}
}

// ── Audio engine ─────────────────────────────────────────────────────

let _ctx: AudioContext | null = null

function getCtx(): AudioContext | null {
  try {
    const Ctx = (window as any).AudioContext || (window as any).webkitAudioContext
    if (!Ctx) return null
    if (!_ctx || _ctx.state === 'closed') _ctx = new Ctx()
    if (_ctx && _ctx.state === 'suspended') _ctx.resume().catch(() => {})
    return _ctx
  } catch { return null }
}

/** Simple oscillator tone with smooth AD envelope. */
function tone(
  ctx: AudioContext, freq: number, at: number, dur: number,
  vol: number, type: OscType = 'sine',
) {
  const osc = ctx.createOscillator()
  const gain = ctx.createGain()
  osc.type = type
  osc.frequency.value = freq
  const t = ctx.currentTime + at
  gain.gain.setValueAtTime(0.0001, t)
  gain.gain.exponentialRampToValueAtTime(vol, t + 0.012)
  gain.gain.exponentialRampToValueAtTime(0.0001, t + dur)
  osc.connect(gain); gain.connect(ctx.destination)
  osc.start(t); osc.stop(t + dur + 0.02)
}

type Partial = { ratio: number; gain: number; decay: number }

/** Struck-note synth — layered inharmonic partials = real instrument timbre. */
function struck(
  ctx: AudioContext, fundamental: number, at: number, vol: number,
  partials: Partial[], attack: number,
) {
  const t = ctx.currentTime + at
  for (const p of partials) {
    const osc = ctx.createOscillator()
    const gain = ctx.createGain()
    osc.type = 'sine'
    osc.frequency.value = fundamental * p.ratio
    const peak = vol * p.gain
    gain.gain.setValueAtTime(0.0001, t)
    gain.gain.exponentialRampToValueAtTime(peak, t + attack)
    gain.gain.exponentialRampToValueAtTime(0.0001, t + p.decay)
    osc.connect(gain); gain.connect(ctx.destination)
    osc.start(t); osc.stop(t + p.decay + 0.05)
  }
}

// ── Timbre presets ───────────────────────────────────────────────────

const T_BELL: Partial[]     = [{ratio:1,gain:1,decay:1.6},{ratio:2,gain:0.6,decay:1.1},{ratio:2.76,gain:0.4,decay:0.7},{ratio:3,gain:0.25,decay:0.5},{ratio:5.4,gain:0.15,decay:0.3}]
const T_GLOCK: Partial[]    = [{ratio:1,gain:1,decay:0.6},{ratio:4,gain:0.5,decay:0.3},{ratio:10,gain:0.12,decay:0.12}]
const T_MARIMBA: Partial[]  = [{ratio:1,gain:1,decay:0.5},{ratio:3.9,gain:0.35,decay:0.22},{ratio:9.2,gain:0.08,decay:0.1}]
const T_DOORBELL: Partial[] = [{ratio:1,gain:1,decay:0.9},{ratio:2,gain:0.35,decay:0.6},{ratio:3.01,gain:0.12,decay:0.35}]
const T_MUSICBOX: Partial[] = [{ratio:1,gain:1,decay:0.9},{ratio:3,gain:0.4,decay:0.5},{ratio:6,gain:0.18,decay:0.25},{ratio:11,gain:0.06,decay:0.12}]
const T_BOWL: Partial[]     = [{ratio:1,gain:1,decay:3.2},{ratio:2.7,gain:0.5,decay:2.4},{ratio:5.4,gain:0.2,decay:1.4}]
const T_PIANO: Partial[]    = [{ratio:1,gain:1,decay:0.7},{ratio:2,gain:0.45,decay:0.5},{ratio:3,gain:0.2,decay:0.35},{ratio:4,gain:0.1,decay:0.25}]

// Musical note frequencies (Hz)
const N = {
  C5: 523.25, D5: 587.33, E5: 659.25, F5: 698.46, G5: 783.99, A5: 880.0, B5: 987.77,
  C6: 1046.5, D6: 1174.66, E6: 1318.51, F6: 1396.91, G6: 1567.98, A6: 1760.0, B6: 1975.53,
  C7: 2093.0, E7: 2637.02,
}

// ── Preset library ───────────────────────────────────────────────────

export interface SoundPreset {
  id: string
  label: string
  desc: string
  render: (ctx: AudioContext) => void
}

export const SOUND_PRESETS: SoundPreset[] = [
  { id: 'glock_up', label: 'Glockenspiel ↑', desc: 'Bright clean rising two-note', render: c => {
    struck(c, N.C6, 0, 0.20, T_GLOCK, 0.004); struck(c, N.G6, 0.12, 0.20, T_GLOCK, 0.004)
  }},
  { id: 'glock_down', label: 'Glockenspiel ↓', desc: 'Bright falling two-note', render: c => {
    struck(c, N.G6, 0, 0.20, T_GLOCK, 0.004); struck(c, N.C6, 0.12, 0.20, T_GLOCK, 0.004)
  }},
  { id: 'ding_dong', label: 'Ding-Dong', desc: 'Classic doorbell (bing-bong)', render: c => {
    struck(c, N.E5, 0, 0.22, T_DOORBELL, 0.008); struck(c, N.C5, 0.22, 0.26, T_DOORBELL, 0.008)
  }},
  { id: 'marimba', label: 'Marimba', desc: 'Warm wooden mallet, mellow', render: c => {
    struck(c, N.G5, 0, 0.20, T_MARIMBA, 0.01); struck(c, N.D5, 0.14, 0.22, T_MARIMBA, 0.01)
  }},
  { id: 'music_box', label: 'Music Box', desc: 'Delicate high sparkle, 3 notes', render: c => {
    struck(c, N.E6, 0, 0.16, T_MUSICBOX, 0.004); struck(c, N.G6, 0.12, 0.16, T_MUSICBOX, 0.004); struck(c, N.C7, 0.24, 0.18, T_MUSICBOX, 0.004)
  }},
  { id: 'success', label: 'Success Arpeggio', desc: 'Rising C-E-G major chord', render: c => {
    struck(c, N.C5, 0, 0.18, T_GLOCK, 0.006); struck(c, N.E5, 0.10, 0.18, T_GLOCK, 0.006); struck(c, N.G5, 0.20, 0.22, T_GLOCK, 0.006)
  }},
  { id: 'fanfare', label: 'Triumph Fanfare', desc: 'Rising 4-note victory run', render: c => {
    struck(c, N.C5, 0, 0.15, T_PIANO, 0.006); struck(c, N.E5, 0.09, 0.15, T_PIANO, 0.006); struck(c, N.G5, 0.18, 0.15, T_PIANO, 0.006); struck(c, N.C6, 0.27, 0.28, T_PIANO, 0.006)
  }},
  { id: 'bell', label: 'Bell', desc: 'Metallic struck bell, long ring', render: c => {
    struck(c, N.G5, 0, 0.22, T_BELL, 0.006); struck(c, N.C6, 0.16, 0.20, T_BELL, 0.006)
  }},
  { id: 'bowl', label: 'Zen Bowl', desc: 'Singing bowl, long calm sustain', render: c => {
    struck(c, N.A5, 0, 0.22, T_BOWL, 0.02)
  }},
  { id: 'chime_pair', label: 'Chime Pair', desc: 'Two notes together (perfect fifth)', render: c => {
    struck(c, N.C6, 0, 0.20, T_GLOCK, 0.005); struck(c, N.G6, 0.02, 0.18, T_GLOCK, 0.005)
  }},
  { id: 'blip', label: 'Digital Blip', desc: 'Modern app notification', render: c => {
    tone(c, N.E6, 0, 0.09, 0.12, 'triangle'); tone(c, N.B6, 0.10, 0.12, 0.12, 'triangle')
  }},
  { id: 'coin', label: 'Coin', desc: 'Retro game coin pickup', render: c => {
    tone(c, N.B5, 0, 0.07, 0.14, 'square'); tone(c, N.E6, 0.07, 0.30, 0.12, 'square')
  }},
  { id: 'pop', label: 'Pop', desc: 'Soft single percussive pop', render: c => {
    struck(c, N.A5, 0, 0.16, T_MARIMBA, 0.006)
  }},
  { id: 'cash', label: 'Cash Register', desc: 'Bright ka-ching (money in)', render: c => {
    tone(c, N.G5, 0, 0.16, 0.16, 'sine'); tone(c, N.G6, 0, 0.07, 0.05, 'triangle')
    tone(c, N.C6, 0.13, 0.22, 0.16, 'sine'); tone(c, N.C7, 0.13, 0.09, 0.05, 'triangle')
  }},
  { id: 'ping', label: 'Soft Ping', desc: 'Single gentle sine ping', render: c => {
    tone(c, N.A5, 0, 0.15, 0.10, 'sine')
  }},
  { id: 'buzz', label: 'Buzz (error)', desc: 'Low warning buzz', render: c => {
    tone(c, 180, 0, 0.35, 0.12, 'sawtooth'); tone(c, 175, 0.05, 0.30, 0.08, 'square')
  }},
  { id: 'thud', label: 'Thud (error)', desc: 'Dull low descending error', render: c => {
    tone(c, 300, 0, 0.14, 0.14, 'sine'); tone(c, 160, 0.12, 0.30, 0.14, 'sine')
  }},
  { id: 'none', label: 'Silent', desc: 'No sound for this event', render: () => {} },
]

function presetById(id: string): SoundPreset | undefined {
  return SOUND_PRESETS.find(p => p.id === id)
}

// ── Public play functions ────────────────────────────────────────────

function playCategory(category: SoundCategory) {
  if (!getSoundPrefs()[category]) return
  const ctx = getCtx()
  if (!ctx) return
  const choice = getSoundChoices()[category]
  presetById(choice)?.render(ctx)
}

function submitted()  { playCategory('orders') }
function buyFilled()  { playCategory('fills') }
function sellFilled() { playCategory('sells') }
function rejected()   { playCategory('rejections') }

/** Preview the preset currently chosen for a category (ignores on/off). */
function testCategory(category: SoundCategory) {
  const ctx = getCtx()
  if (!ctx) return
  presetById(getSoundChoices()[category])?.render(ctx)
}

/** Preview any preset by id (ignores prefs — for the picker). */
function testPreset(id: string) {
  const ctx = getCtx()
  if (!ctx) return
  presetById(id)?.render(ctx)
}

export const tradeSounds = {
  submitted,
  buyFilled,
  sellFilled,
  rejected,
  testCategory,
  testPreset,
}
