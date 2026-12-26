// What the Options page says about the engine's words. It maps a word to its label and its colour;
// it decides no lean, and it works out no figure.
import type { Known, Lean, Favours, GammaRegime } from '@/contract/types'

export type Tone = 'good' | 'bad' | 'muted' | 'warn' | 'cyan'
export interface Chip { readonly text: string; readonly tone: Tone }

/** The value of a figure, or null where the engine gives only the reason why there is none. */
export const valueOf = <T>(figure: Known<T>): T | null => ('value' in figure ? figure.value : null)

/** The reasons of the figures that are missing, each once, with the figures that it explains. */
export function reasonsOf(figures: readonly (readonly [label: string, figure: Known<unknown>])[]): readonly { readonly labels: string; readonly reason: string }[] {
  const by = new Map<string, string[]>()
  for (const [label, figure] of figures) {
    if (!('unknown' in figure)) continue
    by.set(figure.unknown, [...(by.get(figure.unknown) ?? []), label])
  }
  return [...by].map(([reason, labels]) => ({ labels: labels.join(', '), reason: `${reason.charAt(0).toUpperCase()}${reason.slice(1)}.` }))
}

const LEAN: Readonly<Record<Lean, Chip>> = { BULL: { text: '\u2197 BULL', tone: 'good' }, BEAR: { text: '\u2198 BEAR', tone: 'bad' }, NEUTRAL: { text: '\u2192 NEUTRAL', tone: 'muted' } }
export const leanChip = (lean: Lean): Chip => LEAN[lean]

/** The price of options is not a direction, so its chip says who it favours. */
export const favoursChip = (favours: Favours): Chip =>
  favours === 'BUYERS' ? { text: '\u2197 FAVORS BUYERS', tone: 'good' } : favours === 'SELLERS' ? { text: '\u2198 FAVORS SELLERS', tone: 'bad' } : { text: '\u2192 FAIR PRICE', tone: 'muted' }

/** Gamma is not a direction either: short gamma trends, long gamma pins. */
export const regimeChip = (regime: GammaRegime): Chip => (regime === 'SHORT' ? { text: '\u26a1 TRENDING', tone: 'warn' } : { text: '\u25ce PINNED', tone: 'cyan' })

/** Where `at` stands between `low` and `high`, 0 to 100, to draw its marker; null when it is not between them. */
export function placed(at: string, low: string, high: string): number | null {
  const share = (Number(at) - Number(low)) / (Number(high) - Number(low))
  return share >= 0 && share <= 1 ? Math.round(share * 1000) / 10 : null
}
