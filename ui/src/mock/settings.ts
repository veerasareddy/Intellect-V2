// The Config page (REQ-UI-040): every setting in its section with its value, limits and activation class, the version history with what
// each version changed, and the export bundle. Stand-in for the Rust projector; the page shows what is here and asks the engine to change it.
import { FIELDS, type ManifestField } from '@engine/config'
import { hash32 } from '@engine/rng'
import { linkedVenues } from '@engine/venueDesk'
import { engine, iso } from './adapter'
import { activationText, fieldById, fieldWire, isIncluded, itemLabel, shown } from './settingsFields'
type Val = string | number | boolean
interface Meta { readonly key: string; readonly label: string; readonly icon: string; readonly summary: string }
const GROUPS: readonly { readonly key: string; readonly label: string; readonly sections: readonly Meta[] }[] = [
  { key: 'connections', label: 'Connect', sections: [{ key: 'connections', label: 'Brokers, Telegram & email', icon: '🔌', summary: 'Connect your brokers and your alerts, and choose the one broker for your orders and the one for your prices.' }] },
  {
    key: 'trading', label: 'Trading',
    sections: [
      { key: 'instruments', label: 'Instruments & data', icon: '📊', summary: 'Which instruments are watched, traded and scanned, and how fresh a quote must be.' },
      { key: 'shields', label: 'Shields & exits', icon: '🛡', summary: 'How an open position protects itself: stops, time limits and the exit ladder.' },
      { key: 'spreads', label: 'Spreads', icon: '🧩', summary: 'The structures offered, their starting delta and width, and their exit rules.' },
      { key: 'sizing', label: 'Position sizing', icon: '💰', summary: 'How the wealth plan turns its capital into a quantity.' },
      { key: 'risk', label: 'Risk limits', icon: '🚧', summary: 'Limits that stop an order or a day before they can hurt. They never block an exit.' },
      { key: 'manual', label: 'Manual ticket defaults', icon: '🖐', summary: 'What the Manual ticket starts with.' },
    ],
  },
  {
    key: 'system', label: 'System',
    sections: [
      { key: 'alerts', label: 'Alerts', icon: '🔔', summary: 'Which alerts leave the app, how often, and what they may say. Connect Telegram and email under Connect.' },
      { key: 'system', label: 'System & profile', icon: '⚙', summary: 'How the engine runs, updates and backups, and your name and time zone. Dry Run and going live are on the Dashboard.' },
    ],
  },
]
const included = (): ManifestField[] => FIELDS.filter(isIncluded)
const plans = (): string[] => Object.keys(engine.wealth.ladders)
export const planNames = plans
export function settingsWire() {
  const values = engine.config.effective.values
  const fields = included().map((f) => fieldWire(f, values[f.id], plans(), linkedVenues(engine)))
  const open = [...new Set(engine.allAccounts().flatMap((a) => [...a.trades.values()]).filter((t) => ['OPEN', 'ENTRY_WORKING', 'EXITING'].includes(t.state)).map((t) => t.configVersion))].sort((a, b) => a - b)
  return {
    generated_at: iso(), environment: engine.modeView().environment.toUpperCase(),
    versions: { saved: engine.config.version, effective: engine.config.version, open_trades: open, saved_at: iso(engine.config.effective.ts) },
    restart_pending: pendingRestart().map((f) => ({ id: f.id, label: fieldWire(f, undefined, []).label, item_label: itemLabel(f.item) })),
    groups: GROUPS.map((g) => ({ key: g.key, label: g.label, sections: g.sections.map((s) => ({ key: s.key, label: s.label, icon: s.icon, summary: s.summary, total: fields.filter((f) => f.section === s.key).length })) })),
    fields,
  }
}
/** Settings changed since the engine started whose class is RESTART: saved, but not yet in force. */
const restarted = new Set<string>()
export const markRestart = (ids: readonly string[]): void => { for (const id of ids) if (fieldById(id)?.activation === 'RESTART') restarted.add(id) }
function pendingRestart(): ManifestField[] { return [...restarted].flatMap((id) => { const f = fieldById(id); return f ? [f] : [] }) }
export function changeWire(f: ManifestField, from: Val | undefined, to: Val | undefined) {
  return { id: f.id, label: fieldWire(f, undefined, []).label, item_label: itemLabel(f.item), section: f.sectionKey, from: shown(f, from), to: shown(f, to), activation_text: activationText(f.activation) }
}
/** Each version, newest first, with what it changed from the one before. */
export function historyWire() {
  const all = engine.config.history()
  const current = engine.config.version
  return all.map((v) => {
    const before = engine.config.versionValues(v.version - 1)
    const after = engine.config.versionValues(v.version)
    const changes = v.changed.flatMap((id) => { const f = fieldById(id); return f ? [changeWire(f, before?.[id], after?.[id])] : [] })
    return { version: v.version, saved_at: iso(v.ts), note: v.note, changes: v.changes, current: v.version === current, changed: changes.slice(0, 40) }
  }).reverse()
}
/** The configuration as a bundle: every setting the owner can edit, with a checksum over its content. */
export function exportWire() {
  const values = engine.config.effective.values
  const body = Object.fromEntries(FIELDS.filter(isIncluded).map((f) => [f.id, values[f.id] ?? '']))
  return { format: 'intellect-config', config_version: engine.config.version, exported_at: iso(), checksum: checksumOf(body), values: body }
}
export const checksumOf = (values: Readonly<Record<string, Val>>): string => hash32(JSON.stringify(Object.keys(values).sort().map((k) => [k, values[k]]))).toString(16).padStart(8, '0')
