import { useState } from 'react'
import { setKillSwitch } from '@/data/system'
import { failureText } from '@/shared/failureText'
/** Engaging or releasing the kill switch: ask first, send once, say plainly if it was refused. `refresh` reads the state again at once. */
export function useKillSwitch(refresh: () => void) {
  const [asking, setAsking] = useState<'engage' | 'release' | null>(null)
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const confirm = (): void => {
    if (asking === null) return
    const engaged = asking === 'engage'
    setBusy(true); setProblem(null)
    void setKillSwitch(engaged).then((r) => { setBusy(false); setAsking(null); if (r.ok) refresh(); else setProblem(failureText(r.failure)) })
  }
  return { asking, busy, problem, ask: setAsking, cancel: () => { setAsking(null) }, confirm }
}
