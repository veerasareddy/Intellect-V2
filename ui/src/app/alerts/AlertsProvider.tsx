// The alerts that wait for the owner, kept once for every page (REQ-UI-061), and the inbox that opens from the bell.
import { useCallback, useMemo, useState, useSyncExternalStore, type ReactNode } from 'react'
import type { Alert } from '@/contract/types'
import type { AlertsEngine } from '@/data/alerts'
import { AlertsContext, type AlertsView } from './context'
import { Inbox } from './Inbox'
/** What the owner reads when an acknowledgement did not go through. */
const refusalText = (answer: Awaited<ReturnType<AlertsEngine['acknowledge']>>): string | null => {
  if (answer.kind === 'answer') return null
  return answer.kind === 'refused' ? `${answer.refusal.message} (${answer.refusal.reason_code})` : answer.message
}
export function AlertsProvider({ engine, children }: { engine: AlertsEngine; children: ReactNode }) {
  const held = useSyncExternalStore(engine.waiting.subscribe, engine.waiting.get)
  const [inbox, setInbox] = useState(false)
  const waiting = held.current && held.data !== null ? held.data.alerts : null
  const openInbox = useCallback(() => { setInbox(true) }, [])
  const acknowledge = useCallback(async (alert: Alert) => refusalText(await engine.acknowledge(alert.alert_id)), [engine])
  const view = useMemo<AlertsView>(() => ({ waiting, openInbox, acknowledge }), [waiting, openInbox, acknowledge])
  return (
    <AlertsContext.Provider value={view}>
      {children}
      <Inbox engine={engine} open={inbox} waiting={waiting} acknowledge={acknowledge} onClose={() => { setInbox(false) }} />
    </AlertsContext.Provider>
  )
}
