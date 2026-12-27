// What the engine has told the page since it was opened: how often each topic spoke, and whether it
// may have gone quiet. The page follows the topics once and ends them when it is left.
import { createContext, useContext, useEffect, useState } from 'react'
import { storyTopics, type StoryTopic } from '@/data/storyTopics'

/** For `Waiting`: an answer is not old for its age, only when a newer one could not be had. */
export const UNTIL_CHANGE = Number.POSITIVE_INFINITY

interface News {
  readonly trades: number
  readonly decisions: number
  readonly scanners: number
  readonly mode: number
  /** Why what is shown may be old; null while the topics are in step. */
  readonly lost: string | null
  /** Follows the topics anew. */
  readonly retry: () => void
}

const QUIET: News = { trades: 0, decisions: 0, scanners: 0, mode: 0, lost: null, retry: () => undefined }

export const NewsContext = createContext<News>(QUIET)
export const useNews = (): News => useContext(NewsContext)

type Counts = Readonly<Record<StoryTopic, number>>
type Lost = Readonly<Partial<Record<StoryTopic, string>>>

const without = (lost: Lost, topic: StoryTopic, why: string | null): Lost => {
  if (why !== null) return { ...lost, [topic]: why }
  return Object.fromEntries(Object.entries(lost).filter(([key]) => key !== topic))
}

/** Follows the topics of the page for as long as it is shown. */
export function useFollowedNews(): News {
  const [engine] = useState(() => storyTopics())
  const [counts, setCounts] = useState<Counts>({ trades: 0, decisions: 0, scanners: 0, mode: 0 })
  const [lost, setLost] = useState<Lost>({})
  const [attempt, setAttempt] = useState(0)
  useEffect(() => {
    if (engine === null) return
    let stop: (() => Promise<unknown>) | null = null
    // After the turn: a page that is mounted and left at once subscribes to nothing.
    const start = setTimeout(() => {
      stop = engine.follow({
        changed: (topic) => { setCounts((c) => ({ ...c, [topic]: c[topic] + 1 })) },
        lost: (topic, why) => { setLost((l) => without(l, topic, why)) },
      })
    })
    return () => {
      clearTimeout(start)
      void stop?.()
    }
  }, [engine, attempt])
  const retry = (): void => { setLost({}); setAttempt((n) => n + 1) }
  return { ...counts, lost: Object.values(lost)[0] ?? null, retry }
}
