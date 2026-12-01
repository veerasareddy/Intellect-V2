// Waiting for the backend after a restart. Pure: every outside effect is passed in, so it is tested
// with fakes and no timers.
import type { HealthSnapshot } from '@/data/health'
import { isBack, warmingMessage } from './logic/restart'

const POLL_MS = 2000
export const RESTART_ATTEMPTS = 30
export const RESUME_ATTEMPTS = 25

export interface PollDeps {
  readonly snapshot: () => Promise<HealthSnapshot | null>
  readonly sleep: (ms: number) => Promise<void>
  readonly notice: (message: string) => void
  readonly cancelled: () => boolean
}

/** Polls until the system is back and trading, or gives up after `maxAttempts`. Returns the snapshot, or null. */
export async function pollUntilBack(deps: PollDeps, maxAttempts: number, headStartSec = 0): Promise<HealthSnapshot | null> {
  for (let attempt = 0; attempt < maxAttempts; attempt++) {
    if (deps.cancelled()) return null
    const elapsed = headStartSec + (attempt + 1) * (POLL_MS / 1000)
    const snapshot = await deps.snapshot()
    if (snapshot && isBack(snapshot)) return snapshot
    deps.notice(snapshot ? warmingMessage(elapsed, snapshot) : `⏳ Waiting for backend… (${String(elapsed)}s)`)
    await deps.sleep(POLL_MS)
  }
  return null
}
