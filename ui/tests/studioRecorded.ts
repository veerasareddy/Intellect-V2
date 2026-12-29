// The Studio inside the app, on the engine's recordings. A test picks the recorded exchanges it
// plays, in the order it presses.
//
// The recordings do not hold a read of the list after each command, which the page makes. Those
// reads are TEST MESSAGES, put together from the recorded rows and the recorded message of the
// topic; a test that needs an answer the engine never gave writes it and says so.
import { readFileSync } from 'node:fs'
import { expect, type Page } from '@playwright/test'
import type { DefinitionRow } from '../src/contract/types'

export interface Exchange {
  line: { op: string; request?: unknown; topics?: string[] }
  answer: unknown
  events: { topic: string; kind: string; seq: number; data: Record<string, unknown> }[]
}

export const recorded = (name: string): Exchange[] =>
  (JSON.parse(readFileSync(new URL(`fixtures/${name}.json`, import.meta.url), 'utf8')) as { exchanges: Exchange[] }).exchanges

export const DRAFTS = recorded('studio-drafts')
export const IN_FORCE = recorded('studio-in-force-first-records-by-the-test')
export const NOT_READABLE = recorded('studio-not-readable-first-records-by-the-test')

/** What an exchange asked: the body of a command, else the request, or the topics. */
function asked({ line }: Exchange): Record<string, unknown> {
  const request = (line.request ?? { topics: line.topics }) as Record<string, unknown>
  return (request.body ?? request) as Record<string, unknown>
}

/** Where the `nth` exchange of an operation that asked this stands. A test that names none fails. */
function placeOf(recording: readonly Exchange[], op: string, of: Record<string, unknown>, nth: number): number {
  const places = recording.flatMap((one, place) =>
    (one.line.op === op && Object.entries(of).every(([key, value]) => JSON.stringify(asked(one)[key]) === JSON.stringify(value)) ? [place] : []))
  const place = places[nth]
  if (place === undefined) throw new Error(`no exchange ${String(nth)} of ${op} ${JSON.stringify(of)}: ${String(places.length)} recorded`)
  return place
}

/**
 * The exchange of this operation that asked this, found by that and not by its place, so that a
 * new recording does not move it. `nth` tells apart those that asked the same, from 0.
 */
export function at(recording: readonly Exchange[], op: string, of: Record<string, unknown> = {}, nth = 0): Exchange {
  const found = recording[placeOf(recording, op, of, nth)]
  if (found === undefined) throw new Error(`no exchange of ${op}`)
  return found
}

/** The exchanges from one to the one before another. */
export const between = (recording: readonly Exchange[], from: [string, Record<string, unknown>?, number?], to: [string, Record<string, unknown>?, number?]): Exchange[] =>
  recording.slice(placeOf(recording, from[0], from[1] ?? {}, from[2] ?? 0), placeOf(recording, to[0], to[1] ?? {}, to[2] ?? 0))

/** A query of the page. */
export const query = (op: string, request: object, answer: unknown): Exchange => ({ line: { op, request }, answer, events: [] })
/** TEST MESSAGE: the list as it stands. */
export const list = (rows: readonly DefinitionRow[]): Exchange => query('studio.definitions', { kind: null, state: null }, { definitions: rows })

export const rowsOf = (recording: readonly Exchange[]): DefinitionRow[] =>
  (at(recording, 'subscribe', { topics: ['studio'] }).events[0]?.data.definitions ?? []) as DefinitionRow[]

/** The rows after the messages of an exchange: each row takes what the message says of it. */
export function after(rows: readonly DefinitionRow[], { events }: Exchange): DefinitionRow[] {
  return events.reduce<DefinitionRow[]>((all, { data }) => all.map((row) => {
    if (row.id !== data.id) return row
    const { state, name, version, draft_version, open_trades, live_approved } = data as unknown as Omit<DefinitionRow, 'state'> & { state: DefinitionRow['state'] | 'RENAMED' }
    return { ...row, name, version, draft_version, open_trades, live_approved, state: state === 'RENAMED' ? row.state : state }
  }), [...rows])
}

/** A row that a message of the topic tells of and the list did not have yet. */
export const newRow = ({ events }: Exchange, more: Partial<DefinitionRow> = {}): DefinitionRow => {
  const data = events[0]?.data as unknown as DefinitionRow
  return {
    id: data.id, kind: data.kind, name: data.name, state: data.state, version: data.version, draft_version: data.draft_version,
    live_approved: data.live_approved, open_trades: data.open_trades, sentence: 'Empty draft: nothing to run yet', problem: null, ...more,
  }
}

/**
 * A recording of these exchanges. The messages of the topic are numbered anew, in the order they
 * are played here, since each was recorded in a longer run.
 */
export function numbered(exchanges: readonly Exchange[]): { exchanges: Exchange[] } {
  let seq = 0
  const counted = (event: Exchange['events'][number]) => {
    if (event.topic !== 'studio') return event
    seq = event.kind === 'snapshot' ? 0 : seq + 1
    return { ...event, seq }
  }
  return { exchanges: exchanges.map((one) => ({ ...one, events: one.events.map(counted) })) }
}

/** A recorded command with the password that the test types: the recorder stores none. */
export function typed({ line, ...rest }: Exchange, password: string): Exchange {
  const request = line.request as { body: object }
  return { ...rest, line: { ...line, request: { ...request, body: { ...request.body, reauth: { password } } } } }
}

/** The topic with these rows as its first state. */
const topic =(rows: readonly DefinitionRow[]): Exchange => ({
  line: { op: 'subscribe', topics: ['studio'] },
  answer: null,
  events: [{ v: 1, topic: 'studio', kind: 'snapshot', seq: 0, ts_ns: 1, data: { definitions: rows } } as Exchange['events'][number]],
})

/** What the Config page reads when it is shown: the manifest, each of its sections and the state of the engine, as the engine recorded them. */
export function settingsRead(): Exchange[] {
  const config = recorded('config-apply')
  const schema = at(config, 'config.schema')
  const headings = [...new Set((schema.answer as { fields: { section: string }[] }).fields.map((field) => field.section))]
  return [schema, ...headings.map((section) => at(config, 'config.section', { section })), at(config, 'system.status')]
}
/** What the Config page reads in the app, and the Studio's first state. */
export function screen(rows: readonly DefinitionRow[]): Exchange[] {
  return [at(recorded('config-apply'), 'subscribe', { topics: ['config'] }), ...settingsRead(), topic(rows), list(rows)]
}

/** Sign-in, with what the session itself follows, and then the screen. */
export const start = (rows: readonly DefinitionRow[]): Exchange[] =>
  [...between(IN_FORCE, ['system.version'], ['subscribe', { topics: ['studio'] }]), ...screen(rows)]

export const studio = (page: Page) => page.getByRole('region', { name: 'Scanner & Strategy Studio' })

export async function signInToStudio(page: Page): Promise<void> {
  await page.goto('/')
  await page.getByLabel('Password', { exact: true }).fill('a password of this test')
  await page.getByRole('button', { name: 'Sign In' }).click()
  await page.getByRole('navigation', { name: 'Pages' }).waitFor()
  await page.goto('/#config?section=studio')
  await expect(studio(page).getByRole('tab', { name: /Scanners/ })).toBeVisible()
}
