// The Dashboard's source of truth: one REST load plus the live WebSocket, with the WebSocket's
// bursts (up to 4 a second) flushed to the screen at most once a second.
import { openChannel } from '@/data/live'
import { fetchHealth, healthSnapshotSchema, type HealthSnapshot } from '@/data/health'

const FLUSH_MS = 1000
const RETRY_FIRST_MS = 2500
const RETRY_AFTER_DATA_MS = 5000

interface FeedHandlers {
  readonly onSnapshot: (snapshot: HealthSnapshot) => void
  readonly onFailure: () => void
  readonly hasData: () => boolean
}

/** Starts the feed and returns the function that stops it. */
export function startHealthFeed({ onSnapshot, onFailure, hasData }: FeedHandlers): () => void {
  let alive = true
  let retryTimer: ReturnType<typeof setTimeout> | undefined
  let flushTimer: ReturnType<typeof setTimeout> | undefined
  let pending: HealthSnapshot | null = null

  const load = async (): Promise<void> => {
    const result = await fetchHealth()
    if (!alive) return
    if (result.ok) { onSnapshot(result.data); return }
    onFailure()
    retryTimer = setTimeout(() => { void load() }, hasData() ? RETRY_AFTER_DATA_MS : RETRY_FIRST_MS)
  }

  const flush = (): void => {
    flushTimer = undefined
    if (alive && pending) onSnapshot(pending)
    pending = null
  }

  void load()
  const close = openChannel('/ws/health/full', healthSnapshotSchema, {
    onMessage: (message) => {
      pending = message
      flushTimer ??= setTimeout(flush, FLUSH_MS)
    },
  })

  return () => {
    alive = false
    clearTimeout(retryTimer)
    clearTimeout(flushTimer)
    close()
  }
}
