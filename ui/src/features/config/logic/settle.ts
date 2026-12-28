// What came of a change that was sent: the engine accepts it, and its outcome comes on the topic
// `config` with the id of the command (19 §4). A screen takes an outcome for its own only by that id.
import type { Answer } from '@/data/bridge'
import type { ConfigOutcome, ConfigWaitingItem } from '@/contract/types'
import { HALTED, STOPPED, why } from './state'
/** How long a change may wait for the engine's word before the page says that it is not confirmed. */
export const WAIT_MS = 10_000
/** What became of a change that the engine accepted, or did not. */
export type Settled =
  | { readonly kind: 'applied'; readonly version: number; readonly waiting: readonly ConfigWaitingItem[] }
  /** `problems` names the fields, by id, with their reasons. */
  | { readonly kind: 'rejected'; readonly text: string; readonly problems: Readonly<Record<string, string>> }
  | { readonly kind: 'refused'; readonly text: string }
  | { readonly kind: 'unconfirmed'; readonly text: string }
type Finished = Exclude<ConfigOutcome, { readonly state: 'IN_FORCE' }>
const words = (code: string): string => (code === 'JOURNAL_BUSY'
  ? 'This was not saved, because too much waits to be written at this moment. Nothing was changed. Try it again in a moment.'
  : 'Nothing was changed. Try it again, and if it is refused again, quit the app and start it again.')
const pair = (one: unknown): (readonly [string, string])[] =>
  (typeof one === 'object' && one !== null && 'field' in one && 'problem' in one && typeof one.field === 'string' && typeof one.problem === 'string' ? [[one.field, one.problem]] : [])
function rejection(outcome: Extract<Finished, { readonly state: 'REJECTED' }>): Settled {
  // HALTED on the topic is not a refusal: the record may be stored, and only the next start shows it.
  if (outcome.reason_code === HALTED) return { kind: 'unconfirmed', text: STOPPED }
  const list = outcome.evidence.problems
  const problems = Array.isArray(list) ? list.flatMap(pair) : []
  const text = problems.length === 0 ? words(outcome.reason_code) : problems.map(([, problem]) => problem).join('; ')
  return { kind: 'rejected', text: `${text} (${outcome.reason_code})`, problems: Object.fromEntries(problems) }
}
/** The outcomes that name a command. The topic can be faster than the answer, so what came before it is kept. */
export function outcomes() {
  const early: Finished[] = []
  const waiters = new Map<string, (outcome: Finished) => void>()
  return {
    heard: (outcome: Finished): void => {
      const waiter = outcome.command_id === null ? undefined : waiters.get(outcome.command_id)
      if (waiter !== undefined) { waiter(outcome); return }
      early.push(outcome)
      if (early.length > 20) early.shift()
    },
    /** The outcome that names this command, or null when none came in time. */
    of: (id: string): Promise<Finished | null> => new Promise((resolve) => {
      const own = early.find((outcome) => outcome.command_id === id)
      if (own !== undefined) { resolve(own); return }
      const timer = setTimeout(() => { waiters.delete(id); resolve(null) }, WAIT_MS)
      waiters.set(id, (outcome) => { clearTimeout(timer); waiters.delete(id); resolve(outcome) })
    }),
  }
}
export type Outcomes = ReturnType<typeof outcomes>
/** Sends a change and says what came of it. */
export async function settle(send: () => Promise<Answer<{ readonly command_id: string }>>, heard: Outcomes): Promise<Settled> {
  const answer = await send()
  if (answer.kind === 'refused') return { kind: 'refused', text: why(answer) }
  if (answer.kind === 'bridge_error') return { kind: 'unconfirmed', text: `It is not known whether this was saved. ${answer.message}` }
  const outcome = await heard.of(answer.data.command_id)
  if (outcome === null) return { kind: 'unconfirmed', text: 'The engine has not confirmed it. Look at the version number before you try it again.' }
  return outcome.state === 'APPLIED' ? { kind: 'applied', version: outcome.version, waiting: outcome.waiting } : rejection(outcome)
}
