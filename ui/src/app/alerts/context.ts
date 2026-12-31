import { createContext, useContext } from 'react'
import type { Alert } from '@/contract/types'
export interface AlertsView {
  /** The alerts that wait for the owner; null while the engine's list is not current. */
  readonly waiting: readonly Alert[] | null
  readonly openInbox: () => void
  /** The words of a refusal or of a failed call; null once the engine has taken the acknowledgement. */
  readonly acknowledge: (alert: Alert) => Promise<string | null>
}
export const AlertsContext = createContext<AlertsView | null>(null)
/** Null where there is no engine, as in a browser. */
export const useAlerts = (): AlertsView | null => useContext(AlertsContext)
