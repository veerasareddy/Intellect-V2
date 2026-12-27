// The topics that tell the Trade Story page that something changed (19 §5): `trades`, `decisions`,
// `scanners` and `mode`, followed with one call. Their messages are checked like every other; the page
// reads nothing out of them and asks its question again.
import { z } from 'zod'
import type { Mode, ScannersChange } from '@/contract/types'
import { contractSchema, createBridge, insideApp, type Transport } from './bridge'
import { DECISION_ROW, DECISIONS, SCANNER, SCANNERS, TAPE_ROW } from './decisionLog'
import { TRADE, TRADES } from './trades'

const change = contractSchema<ScannersChange>()(z.union([z.strictObject({ scanner: SCANNER }), z.strictObject({ signal: TAPE_ROW })]))
const perEnvironment = <T extends z.ZodType>(of: T) => z.strictObject({ paper: of, live: of })
const MODE = contractSchema<Mode>()(z.strictObject({
  environment: z.enum(['paper', 'live']), dry_run: perEnvironment(z.boolean()),
  manual_route: perEnvironment(z.enum(['ACCOUNT', 'SIM'])), kill_switch: z.boolean(), automated_book: z.enum(['LIVE', 'PAPER', 'DRY']),
}))

export type StoryTopic = 'trades' | 'decisions' | 'scanners' | 'mode'

interface StoryHeard {
  /** A snapshot or a change has come. */
  readonly changed: (topic: StoryTopic) => void
  /** What is shown may be old, in words; `null` when the topic is in step again. */
  readonly lost: (topic: StoryTopic, why: string | null) => void
}

interface StoryTopics {
  /** Returns the function that unsubscribes. */
  readonly follow: (heard: StoryHeard) => () => Promise<unknown>
}

interface Told {
  readonly kind: string
  readonly refusal?: { readonly message: string }
  readonly message?: string
}

const why = (event: Told): string => (event.kind === 'stale' ? 'Changes were missed on the way.' : (event.refusal?.message ?? event.message ?? 'no reason given'))

function hear({ changed, lost }: StoryHeard, topic: StoryTopic) {
  return (event: Told): void => {
    if (event.kind === 'snapshot') lost(topic, null)
    if (event.kind === 'snapshot' || event.kind === 'delta') changed(topic)
    else lost(topic, why(event))
  }
}

/** The engine's topics of the page, or null in a browser, where there is no engine. */
export function storyTopics(inside: () => boolean = insideApp, transport?: Transport): StoryTopics | null {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return {
    follow: (heard) => bridge.together([
      bridge.following('trades', { snapshot: TRADES, delta: TRADE }, hear(heard, 'trades')),
      bridge.following('decisions', { snapshot: DECISIONS, delta: DECISION_ROW }, hear(heard, 'decisions')),
      bridge.following('scanners', { snapshot: SCANNERS, delta: change }, hear(heard, 'scanners')),
      bridge.following('mode', { snapshot: MODE, delta: MODE }, hear(heard, 'mode')),
    ]),
  }
}
