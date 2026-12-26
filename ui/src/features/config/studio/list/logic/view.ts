// How the engine's rows are shown: which of them, in what order and in what words. Nothing here
// says whether a definition may run.
import type { DefinitionKind, DefinitionRow } from '@/contract/types'

export type Show = 'ALL' | 'ACTIVE' | 'PAUSED' | 'DRAFT' | 'ARCHIVED'
export const SHOWS: readonly { readonly key: Show; readonly label: string }[] = [
  { key: 'ALL', label: 'All' }, { key: 'ACTIVE', label: 'Active' }, { key: 'PAUSED', label: 'Paused' },
  { key: 'DRAFT', label: 'Drafts' }, { key: 'ARCHIVED', label: 'Archived' },
]

export const STATE_WORDS: Readonly<Record<DefinitionRow['state'], string>> = { DRAFT: 'Draft', ACTIVE: 'Active', PAUSED: 'Paused', ARCHIVED: 'Archived' }
export const STATE_HINTS: Readonly<Record<DefinitionRow['state'], string>> = {
  DRAFT: 'Being written. It runs nothing until it is checked, previewed and applied.', ACTIVE: 'Switched on.',
  PAUSED: 'Switched off. It keeps its settings and can be resumed.', ARCHIVED: 'Put away. Its history stays and it can be restored as a new draft.',
}
export const KIND_WORDS: Readonly<Record<DefinitionKind, string>> = { SCANNER: 'Scanner', STRATEGY: 'Strategy' }

const RANK: Readonly<Record<DefinitionRow['state'], number>> = { ACTIVE: 0, PAUSED: 1, DRAFT: 2, ARCHIVED: 3 }

export function shownRows(rows: readonly DefinitionRow[], kind: DefinitionKind, show: Show, query: string): readonly DefinitionRow[] {
  const asked = query.trim().toLowerCase()
  return rows
    .filter((d) => d.kind === kind && (show === 'ALL' || d.state === show) && `${d.name} ${d.sentence} ${d.id}`.toLowerCase().includes(asked))
    .sort((a, b) => RANK[a.state] - RANK[b.state])
}

/** How many of a kind are not archived, for its tab; "—" while the list is not there. */
export const tabCount = (rows: readonly DefinitionRow[] | null, kind: DefinitionKind): string =>
  (rows === null ? '—' : String(rows.filter((d) => d.kind === kind && d.state !== 'ARCHIVED').length))

/** A draft that waits beside what was applied, or beside what is put away. */
export const draftWaits = (d: DefinitionRow): boolean => d.draft_version !== null && d.state !== 'DRAFT'

const openTrades = (count: number): string => `${String(count)} open ${count === 1 ? 'trade' : 'trades'}`

/** A strategy that takes no new trade: off or put away. */
const stopped = (d: DefinitionRow): boolean => d.kind === 'STRATEGY' && (d.state === 'PAUSED' || d.state === 'ARCHIVED')

/** It still has trades to finish. The topic does not tell when that changes, so the list is read again. */
export const isFinishing = (d: DefinitionRow): boolean => stopped(d) && (d.open_trades ?? 0) > 0

const finishing = (d: DefinitionRow): string => `Finishing ${openTrades(d.open_trades ?? 0)}`

/** What a row says beside its sentence: the id where the name is not enough, and what still runs. */
export function rowNotes(d: DefinitionRow, shared: ReadonlySet<string>): string {
  return [
    shared.has(d.name.trim()) ? `id ${d.id}` : null,
    d.live_approved === false ? 'DRY RUN ONLY' : null,
    isFinishing(d) ? finishing(d) : null,
    stopped(d) && d.open_trades === null ? 'Open trades: —' : null,
  ].filter((note) => note !== null).join(' · ')
}

/**
 * What still runs or waits beside an open definition, in one line. A strategy that is on shows no
 * number of trades: nothing tells the page when it changes, and a wrong one is worse than none.
 */
export function standing(d: DefinitionRow): string {
  const trades = !stopped(d) ? null : isFinishing(d) ? finishing(d) : `Open trades: ${d.open_trades === null ? '—' : String(d.open_trades)}`
  return [
    trades,
    d.live_approved === false ? 'DRY RUN ONLY' : null,
    draftWaits(d) ? 'A draft waits beside it' : null,
  ].filter((part) => part !== null).join(' · ')
}

interface NamePart { readonly text: string; readonly mark: 'line break' | 'invisible sign' | null }

// Controls, format signs (the ones that turn text around among them), separators and every other
// sign that shows nothing. Left alone: the sign that asks for an emoji's look, and the one that
// joins two emoji into one picture.
const HIDDEN = /((?!\uFE0F|(?<=[\p{Extended_Pictographic}\p{Emoji_Modifier}\uFE0F])\u200D(?=\p{Extended_Pictographic}))[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\p{Default_Ignorable_Code_Point}\u2800])/u
const BREAK = /[\n\r\v\f\u0085\p{Zl}\p{Zp}]/u

/** A name cut at every sign that would break the line or that nobody can see. */
export function nameParts(name: string): readonly NamePart[] {
  return name.split(HIDDEN).flatMap((text, i): NamePart[] => {
    if (i % 2 === 0) return text === '' ? [] : [{ text, mark: null }]
    return BREAK.test(text) ? [{ text: '↵', mark: 'line break' }] : [{ text: '▯', mark: 'invisible sign' }]
  })
}

/** The same name where only plain text can stand: the label of a control. */
export const plainName = (name: string): string => nameParts(name).map((part) => (part.mark === null ? part.text : ` [${part.mark}] `)).join('')

/** The names that more than one definition has: those rows show their id too (12 §9.1). */
export function sharedNames(rows: readonly DefinitionRow[]): ReadonlySet<string> {
  const seen = new Set<string>()
  const shared = new Set<string>()
  for (const { name } of rows) (seen.has(name.trim()) ? shared : seen).add(name.trim())
  return shared
}
