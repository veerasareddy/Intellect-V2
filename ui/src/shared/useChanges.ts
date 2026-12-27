import { useEffect, useState } from 'react'

type Topic = 'trades' | 'decisions' | 'scanners' | 'mode'

/** How to follow the topics, declared here so that `shared` needs no data import. */
type Follow = (heard: { readonly changed: (topic: Topic) => void; readonly lost: (topic: Topic, why: string | null) => void }) => () => unknown

interface Changes {
  /** How often each topic has spoken since the page was opened. */
  readonly trades: number
  readonly decisions: number
  readonly mode: number
  /** Why what is shown may be old; null while the topics are in step. */
  readonly lost: string | null
}

/** Follows the topics for as long as the page is shown. */
export function useChanges(follow: Follow | null): Changes {
  const [counts, setCounts] = useState<Record<Topic, number>>({ trades: 0, decisions: 0, scanners: 0, mode: 0 })
  const [lost, setLost] = useState<Partial<Record<Topic, string | null>>>({})
  useEffect(() => {
    if (follow === null) return
    let stop: (() => unknown) | null = null
    // After the turn: a page that is mounted and left at once subscribes to nothing.
    const start = setTimeout(() => {
      stop = follow({
        changed: (topic) => { setCounts((c) => ({ ...c, [topic]: c[topic] + 1 })) },
        lost: (topic, why) => { setLost((l) => ({ ...l, [topic]: why })) },
      })
    })
    return () => {
      clearTimeout(start)
      stop?.()
    }
  }, [follow])
  return { ...counts, lost: lost.trades ?? lost.decisions ?? lost.scanners ?? lost.mode ?? null }
}
