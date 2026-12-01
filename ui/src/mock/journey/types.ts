// The shapes of a trade's journey as the projector serves them. Values are typed (money with its
// currency, a number with its digits, a duration) so the UI formats them; nothing here is display text
// except a card's own words.
export type Value =
  | { kind: 'text'; text: string }
  | { kind: 'money'; amount: number; currency: string; sign?: boolean }
  | { kind: 'number'; value: number; digits: number }
  | { kind: 'percent'; value: number; digits: number; sign?: boolean }
  | { kind: 'duration_us'; us: number }
  | { kind: 'duration_ms'; ms: number }
export type ChipTone = 'good' | 'bad' | 'gold' | 'cyan' | 'warn'
export interface Chip { label: string; value: Value; tone?: ChipTone }
export interface Check { label: string; ok: boolean | null; detail: string }
export interface MathRow { label: string; value: Value; note: string; tone?: ChipTone }
export interface Callout { tone: 'warn' | 'bad' | 'info'; text: string }
export type CardTone = 'ok' | 'bad' | 'warn' | 'info'
export interface Card {
  key: string; icon: string; title: string; ts: number | null; tone: CardTone
  chips: Chip[]; checks: Check[]; math: MathRow[]; callouts: Callout[]
}
export const text = (label: string, value: string | number | boolean | null | undefined, tone?: ChipTone): Chip => ({ label, value: { kind: 'text', text: value === null || value === undefined ? '—' : String(value) }, ...(tone ? { tone } : {}) })
export const money = (label: string, amount: number | null, currency: string, options: { sign?: boolean | undefined; tone?: ChipTone | undefined } = {}): Chip =>
  amount === null ? text(label, null) : { label, value: { kind: 'money', amount, currency, ...(options.sign ? { sign: true } : {}) }, ...(options.tone ? { tone: options.tone } : {}) }
export const num = (label: string, value: number | null, digits: number, tone?: ChipTone): Chip =>
  value === null ? text(label, null) : { label, value: { kind: 'number', value, digits }, ...(tone ? { tone } : {}) }
export const pct = (label: string, value: number | null, digits: number, options: { sign?: boolean | undefined; tone?: ChipTone | undefined } = {}): Chip =>
  value === null ? text(label, null) : { label, value: { kind: 'percent', value, digits, ...(options.sign ? { sign: true } : {}) }, ...(options.tone ? { tone: options.tone } : {}) }
export const micros = (label: string, us: number | undefined): Chip => (us === undefined ? text(label, null) : { label, value: { kind: 'duration_us', us } })
export const millis = (label: string, ms: number | null, tone?: ChipTone): Chip => (ms === null ? text(label, null) : { label, value: { kind: 'duration_ms', ms }, ...(tone ? { tone } : {}) })
export const emptyCard = (key: string, icon: string, title: string, ts: number | null, tone: CardTone = 'info'): Card => ({ key, icon, title, ts, tone, chips: [], checks: [], math: [], callouts: [] })
