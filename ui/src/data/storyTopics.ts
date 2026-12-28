// The topics that tell the Trade Story page that something changed (19 §5): `trades`, `decisions` and
// `scanners`, followed with one call, and `mode`, whose copy the page shares with the top bar. Their
// messages are checked like every other; the page reads nothing out of them and asks its question again.
import { z } from 'zod'
import type { ScannersChange } from '@/contract/types'
import { contractSchema, createBridge, insideApp, type Transport } from './bridge'
import { DECISION_ROW, DECISIONS, SCANNER, SCANNERS, TAPE_ROW } from './decisionLog'
import { modeCopy } from './mode'
import { TRADE, TRADES } from './trades'

const change = contractSchema<ScannersChange>()(z.union([z.strictObject({ scanner: SCANNER }), z.strictObject({ signal: TAPE_ROW })]))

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

const MISSED = 'Changes were missed on the way.'
const why = (event: Told): string => (event.kind === 'stale' ? MISSED : (event.refusal?.message ?? event.message ?? 'no reason given'))

function hear({ changed, lost }: StoryHeard, topic: StoryTopic) {
  return (event: Told): void => {
    if (event.kind === 'snapshot') lost(topic, null)
    if (event.kind === 'snapshot' || event.kind === 'delta') changed(topic)
    else lost(topic, why(event))
  }
}

/** Reads the copy of `mode` along with the top bar, and leaves it to the bar at the end. */
export function followMode({ changed, lost }: { readonly changed: (topic: 'mode') => void; readonly lost: (topic: 'mode', why: string | null) => void }, transport?: Transport): () => void {
  const copy = modeCopy(transport)
  const tell = (): void => {
    const { current, problem } = copy.get()
    lost('mode', current ? null : (problem ?? MISSED))
    if (current) changed('mode')
  }
  if (copy.get().problem !== null) copy.retry()
  const leave = copy.subscribe(tell)
  // The snapshot can have come before the page.
  if (copy.get().current) tell()
  return leave
}

/** The engine's topics of the page, or null in a browser, where there is no engine. */
export function storyTopics(inside: () => boolean = insideApp, transport?: Transport): StoryTopics | null {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return {
    follow: (heard) => {
      const stop = bridge.together([
        bridge.following('trades', { snapshot: TRADES, delta: TRADE }, hear(heard, 'trades')),
        bridge.following('decisions', { snapshot: DECISIONS, delta: DECISION_ROW }, hear(heard, 'decisions')),
        bridge.following('scanners', { snapshot: SCANNERS, delta: change }, hear(heard, 'scanners')),
      ])
      const leaveMode = followMode(heard, transport)
      return () => {
        leaveMode()
        return stop()
      }
    },
  }
}
