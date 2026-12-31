// The alerts of the app (17 §1a, 19 §4), inside the app only: those that wait for the owner, as the
// topic `alerts` holds them, and the inbox of all. Nothing is worked out here: the count is the
// number of alerts the engine says wait.
import { z } from 'zod'
import type { Alert, AlertScope, Alerts, PlanScope } from '@/contract/types'
import { ACCEPTED, contractSchema, createBridge, insideApp, type Transport } from './bridge'
import { topicCopies } from './topics'
const text = z.string()
const venue = z.enum(['ibkr', 'tastytrade', 'sim'])
const plan: z.ZodType<PlanScope> = z.strictObject({
  wealth_plan: z.enum(['WM231K', 'WM232K', 'WM235K', 'WM2310K', 'WM2320K']),
  environment: z.enum(['paper', 'live']),
})
const scope: z.ZodType<AlertScope> = z.discriminatedUnion('kind', [
  z.strictObject({ kind: z.literal('platform') }),
  z.strictObject({ kind: z.literal('trade'), id: text }),
  z.strictObject({ kind: z.literal('order'), id: text }),
  z.strictObject({ kind: z.literal('exposure'), id: text }),
  z.strictObject({ kind: z.literal('instrument'), id: text }),
  z.strictObject({ kind: z.literal('venue'), id: venue }),
  z.strictObject({ kind: z.literal('account'), id: text }),
  z.strictObject({ kind: z.literal('plan'), id: plan }),
])
const ALERT = contractSchema<Alert>()(z.strictObject({
  alert_id: text,
  key: text,
  severity: z.enum(['INFO', 'WARNING', 'CRITICAL']),
  text,
  scope,
  first: text,
  last: text,
  times: z.number().int().nonnegative(),
  closed: text.nullable(),
  acknowledged: text.nullable(),
  waits_for_owner: z.boolean(),
}))
const ALERTS = contractSchema<Alerts>()(z.strictObject({ alerts: z.array(ALERT) }))
/** One change of the topic: an alert that waits is put in or replaced, one that does not leaves. */
export function changed(held: Alerts, change: Alert): Alerts {
  const rest = held.alerts.filter((one) => one.alert_id !== change.alert_id)
  if (!change.waits_for_owner) return { alerts: rest }
  const place = held.alerts.findIndex((one) => one.alert_id === change.alert_id)
  return { alerts: place < 0 ? [...rest, change] : held.alerts.map((one) => (one.alert_id === change.alert_id ? change : one)) }
}
/** The engine's side of the bell and the inbox, or null in a browser, where there is no engine. */
export function alertsEngine(inside: () => boolean = insideApp, transport?: Transport) {
  if (!inside()) return null
  const bridge = createBridge(transport)
  const waiting = topicCopies<Alerts, Alert>(
    (_key, listener) => bridge.subscribe('alerts', { snapshot: ALERTS, delta: ALERT }, listener),
    changed,
  )()
  return {
    waiting,
    /** The first page when `before` is null, otherwise the one after the alert it names. The last page is empty. */
    inbox: (before: string | null) => bridge.query('alerts.inbox', { before }, ALERTS),
    acknowledge: (alertId: string) => bridge.command('alerts.ack', { alert_id: alertId }, ACCEPTED).send(),
  }
}
export type AlertsEngine = NonNullable<ReturnType<typeof alertsEngine>>
