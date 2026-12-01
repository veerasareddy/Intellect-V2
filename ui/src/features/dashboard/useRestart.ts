import { useCallback, useEffect, useRef, useState } from 'react'
import { fetchHealth, type HealthSnapshot } from '@/data/health'
import { isFrontendReachable, restartSystem } from '@/data/system'
import { readyMessage } from './logic/restart'
import { RESTART_ATTEMPTS, RESUME_ATTEMPTS, pollUntilBack, type PollDeps } from './restartFlow'
import { clearRestart, loadRestart, saveRestart } from './restartStore'

const sleep = (ms: number): Promise<void> => new Promise((resolve) => { setTimeout(resolve, ms) })
const FRONTEND_TRIES = 15

export interface Restart {
  readonly pending: boolean
  readonly notice: string | null
  readonly start: () => void
}

async function reloadWhenFrontendIsUp(say: (message: string) => void): Promise<void> {
  for (let i = 0; i < FRONTEND_TRIES; i++) {
    if (await isFrontendReachable()) {
      say('✅ All systems go — refreshing…')
      await sleep(1500)
      break
    }
    await sleep(2000)
  }
  window.location.reload()
}

/** Restart the system and follow it back up. Survives a page reload while it is in progress. */
export function useRestart(onBack: (snapshot: HealthSnapshot) => void): Restart {
  const saved = useRef(loadRestart())
  const [pending, setPending] = useState(saved.current !== null)
  const [notice, setNoticeState] = useState<string | null>(saved.current?.notice ?? null)
  const alive = useRef(true)

  const say = useCallback((message: string | null) => {
    setNoticeState(message)
    if (message === null || message.startsWith('✓') || message.startsWith('✅')) clearRestart()
    else saveRestart(message)
  }, [])

  const deps = useCallback((): PollDeps => ({
    snapshot: async () => { const r = await fetchHealth(); return r.ok ? r.data : null },
    sleep, notice: say, cancelled: () => !alive.current,
  }), [say])

  const finish = useCallback(async (snapshot: HealthSnapshot | null) => {
    setPending(false)
    if (!snapshot) { say('✗ Restart timed out — check logs/main.log'); return }
    onBack(snapshot)
    say(readyMessage(snapshot))
    await reloadWhenFrontendIsUp((m) => { setNoticeState(m) })
  }, [onBack, say])

  const start = useCallback(() => {
    setPending(true)
    say('⏳ Stopping services…')
    void (async () => {
      await restartSystem()
      say('⏳ Services stopped — waiting for backend…')
      await sleep(3000)
      await finish(await pollUntilBack(deps(), RESTART_ATTEMPTS, 4))
    })()
  }, [deps, finish, say])

  useEffect(() => {
    alive.current = true
    if (saved.current) {
      say('⏳ Reconnecting after restart…')
      void pollUntilBack(deps(), RESUME_ATTEMPTS).then(finish)
    }
    return () => { alive.current = false }
  }, [deps, finish, say])

  return { pending, notice, start }
}
