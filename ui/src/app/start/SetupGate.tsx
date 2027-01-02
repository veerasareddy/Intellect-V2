// The set-up list after the sign-in (25 §2, ADR-0063). The engine says in `system.status` whether the list is due:
// true opens the list, false (or no answer) opens the pages. The page keeps no fact of its own about it.
import { useEffect, useState, type ReactNode } from 'react'
import type { OwnerEngine } from '@/data/owner'
import { modeCopy } from '@/data/mode'
import { studioEngine } from '@/data/studioEngine'
import { SetupList } from './SetupList'
import styles from './SetupList.module.css'
type Phase = 'asking' | 'list' | 'pages'
export function SetupGate({ engine, children }: { readonly engine: OwnerEngine; readonly children: ReactNode }) {
  const [phase, setPhase] = useState<Phase>('asking')
  const [studio] = useState(studioEngine)
  const [mode] = useState(() => modeCopy())
  useEffect(() => {
    let alive = true
    void engine.status().then((answer) => {
      if (alive) setPhase(answer.kind === 'answer' && answer.data.owner?.setup_due === true ? 'list' : 'pages')
    })
    return () => { alive = false }
  }, [engine])
  if (phase === 'asking') return <p className={styles.asking} role="status">Opening Intellect…</p>
  if (phase === 'list') return <SetupList engine={engine} studio={studio} mode={mode} onLeave={() => { setPhase('pages') }} />
  return children
}
