// The topics that tell the Portfolio page that something changed (19 §5): `trades`,
// which also tells a corrected old trade, and `mode`, whose copy the page shares with the top bar.
// Their messages are checked; the page reads nothing out of them and asks its questions again.
import { createBridge, insideApp, type Transport } from './bridge'
import { followMode } from './storyTopics'
import { TRADE, TRADES } from './trades'

interface RecordHeard {
  /** A snapshot or a change has come. */
  readonly changed: (topic: 'trades' | 'mode') => void
  /** What is shown may be old, in words; `null` when the topic is in step again. */
  readonly lost: (topic: 'trades' | 'mode', why: string | null) => void
}

type FollowRecords = (heard: RecordHeard) => () => unknown

const MISSED = 'Changes were missed on the way.'

/** Follows both topics, or null in a browser, where there is no engine. */
export function recordTopics(inside: () => boolean = insideApp, transport?: Transport): FollowRecords | null {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return (heard) => {
    const stop = bridge.subscribe('trades', { snapshot: TRADES, delta: TRADE }, (event) => {
      if (event.kind === 'snapshot' || event.kind === 'delta') {
        if (event.kind === 'snapshot') heard.lost('trades', null)
        heard.changed('trades')
      } else {
        heard.lost('trades', event.kind === 'refused' ? event.refusal.message : event.kind === 'stale' ? MISSED : event.message)
      }
    })
    const leaveMode = followMode(heard, transport)
    return () => {
      leaveMode()
      return stop()
    }
  }
}
