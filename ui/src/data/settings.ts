// The alert routing and the broker and message cards of the Config page: the calls that the engine does not serve yet
// (M1-84 and M1-116 move them).
import { z } from 'zod'
import { getJson, postJson, type ApiResult } from './http'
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
