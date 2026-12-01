// The Config page: every setting with its value and limits, checking and applying a change as one, the version history, restore, and
// the export and import bundle. A value the engine did not give is not shown as zero.
import { z } from 'zod'
import { getJson, postJson, type ApiResult } from './http'
const scalar = z.union([z.string(), z.boolean()])
const field = z.object({
  id: z.string(), template: z.string(), section: z.string(), item: z.string().nullable(), item_label: z.string().nullable(), item_kind: z.string().nullable(), label: z.string(), help: z.string(), row_label: z.string(), kind: z.enum(['toggle', 'number', 'select', 'time', 'text']),
  unit: z.string(), basic: z.boolean(), value: scalar, default: scalar, default_text: z.string(), min: z.string().nullable(), max: z.string().nullable(), range: z.string(), options: z.array(z.object({ value: z.string(), label: z.string() })).nullable(),
  activation: z.string(), activation_text: z.string(), req: z.string(),
})
const settings = z.object({
  generated_at: z.string(), environment: z.string(),
  versions: z.object({ saved: z.number(), effective: z.number(), open_trades: z.array(z.number()), saved_at: z.string() }),
  restart_pending: z.array(z.object({ id: z.string(), label: z.string(), item_label: z.string().nullable() })),
  groups: z.array(z.object({ key: z.string(), label: z.string(), sections: z.array(z.object({ key: z.string(), label: z.string(), icon: z.string(), summary: z.string(), total: z.number() })) })),
  fields: z.array(field),
})
const change = z.object({ id: z.string(), label: z.string(), item_label: z.string().nullable(), section: z.string(), from: scalar, to: scalar, activation_text: z.string() })
const review = z.object({ can_apply: z.boolean(), rows: z.array(change.extend({ error: z.string().nullable() })), effects: z.record(z.string(), z.number()) })
const applied = z.object({
  version: z.number(), changed: z.number().optional(), at: z.string().optional(),
  applied: z.array(z.object({ id: z.string(), label: z.string(), item_label: z.string().nullable(), state: z.enum(['IN_FORCE', 'NEXT_TRADE', 'WHEN_FLAT', 'AFTER_RESTART', 'SAVED_ONLY']), text: z.string() })).optional(),
})
export type Applied = z.infer<typeof applied>
const history = z.object({ versions: z.array(z.object({ version: z.number(), saved_at: z.string(), note: z.string(), changes: z.number(), current: z.boolean(), changed: z.array(change) })) })
const bundle = z.object({ format: z.string(), config_version: z.number(), exported_at: z.string(), checksum: z.string(), values: z.record(z.string(), z.union([z.string(), z.number(), z.boolean()])) })
const imported = z.object({ changes: z.record(z.string(), scalar), skipped: z.array(z.object({ id: z.string(), why: z.string() })), count: z.number() })
export type Settings = z.infer<typeof settings>
export type SettingField = z.infer<typeof field>
export type Scalar = z.infer<typeof scalar>
export type Review = z.infer<typeof review>
export type SettingsHistory = z.infer<typeof history>['versions']
type Bundle = z.infer<typeof bundle>
/** What the owner has typed so far, by setting id: text for most settings, yes or no for a switch. */
export type Edits = Readonly<Record<string, Scalar>>
export const fetchSettings = () => getJson('/api/settings', settings)
export const fetchHistory = () => getJson('/api/settings/history', history)
export const fetchBundle = (): Promise<ApiResult<Bundle>> => getJson('/api/settings/export', bundle)
export const reviewChanges = (changes: Edits): Promise<ApiResult<Review>> => postJson('/api/settings/validate', { changes }, review)
export const applyChanges = (changes: Edits, note: string): Promise<ApiResult<Applied>> => postJson('/api/settings/apply', { changes, note }, applied)
export const restoreVersion = (version: number): Promise<ApiResult<z.infer<typeof applied>>> => postJson('/api/settings/restore', { version }, applied)
export const readBundle = (value: unknown): Promise<ApiResult<z.infer<typeof imported>>> => postJson('/api/settings/import', { bundle: value }, imported)
const alertsPanel = z.object({
  routing: z.array(z.object({ key: z.string(), label: z.string(), severity: z.string(), lane: z.string(), channels: z.array(z.object({ id: z.string(), routed: z.boolean(), on: z.boolean() })) })),
  events: z.array(z.object({ key: z.string(), label: z.string() })),
})
const preview = z.object({ key: z.string(), label: z.string(), messages: z.array(z.object({ channel: z.string(), subject: z.string().nullable(), body: z.string() })) })
export type AlertsPanel = z.infer<typeof alertsPanel>
export type AlertPreview = z.infer<typeof preview>
export const fetchAlertsPanel = () => getJson('/api/settings/alerts', alertsPanel)
export const fetchPreview = (key: string): Promise<ApiResult<AlertPreview>> => postJson('/api/settings/alerts/preview', { key }, preview)
export const sendTest = (channel: string): Promise<ApiResult<{ note: string }>> => postJson('/api/settings/alerts/test', { channel }, z.object({ note: z.string() }))
const brokerField = z.object({ key: z.string(), label: z.string(), kind: z.enum(['text', 'secret', 'choice']), help: z.string(), placeholder: z.string().optional(), options: z.array(z.object({ value: z.string(), label: z.string() })).optional(), required: z.boolean() })
const broker = z.object({
  id: z.string(), label: z.string(), tagline: z.string(), steps: z.array(z.string()), fields: z.array(brokerField), sign_in: z.boolean(), state: z.enum(['NOT_CONNECTED', 'CONNECTED', 'ATTENTION']), state_text: z.string(),
  environment: z.enum(['paper', 'live']).nullable(), account: z.string().nullable(), sends_orders: z.boolean(), gives_prices: z.boolean(), open_trades: z.number(),
})
const link = z.object({ code: z.string(), seconds_left: z.number(), link: z.string() })
const channel = z.object({ id: z.enum(['telegram', 'email']), label: z.string(), state: z.enum(['NOT_CONNECTED', 'PAIRING', 'CONNECTED']), state_text: z.string(), detail: z.string().nullable(), alerts_on: z.boolean(), can_test: z.boolean(), pairing: link.nullable(), bot: z.string().optional() })
const connections = z.object({ brokers: z.array(broker), channels: z.array(channel) })
export type Connections = z.infer<typeof connections>
export type Broker = z.infer<typeof broker>
export type Channel = z.infer<typeof channel>
export type BrokerField = z.infer<typeof brokerField>
const done = z.record(z.string(), z.unknown())
const connected = z.object({ account: z.string() })
const started = z.object({ code: z.string().optional() })
export const fetchConnections = () => getJson('/api/connections', connections)
export const connectBroker = (id: string, environment: 'paper' | 'live', fields: Readonly<Record<string, string>>, authorized: boolean) => postJson(`/api/connections/brokers/${id}/connect`, { environment, fields, authorized }, connected)
export const disconnectBroker = (id: string): Promise<ApiResult<Record<string, unknown>>> => postJson(`/api/connections/brokers/${id}/disconnect`, {}, done)
export const channelCommand = (channelId: 'telegram' | 'email', what: 'start' | 'bind' | 'verify' | 'unpair' | 'remove', body: Readonly<Record<string, string>> = {}) => postJson(`/api/connections/${channelId}/${what}`, body, started)
