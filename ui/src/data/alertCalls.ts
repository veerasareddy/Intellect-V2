// The query, the command and the topic of 19 that the alert bell and the inbox read, as the bridge carries them.
import type { Accepted, AckAlert, Alert, Alerts, AlertsRequest } from '@/contract/types'
export const ALERT_CALLS = {
  'alerts.inbox': 'alerts_inbox',
  'alerts.ack': 'alerts_ack',
} as const
export interface AlertQueries {
  'alerts.inbox': { request: AlertsRequest; answer: Alerts }
}
export interface AlertCommands {
  'alerts.ack': { body: AckAlert; answer: Accepted }
}
export interface AlertTopics {
  /** The alerts that wait for the owner; one that stops waiting is a change that takes it out. */
  alerts: { snapshot: Alerts; delta: Alert }
}
