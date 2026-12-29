import { describe, expect, it } from 'vitest'
import type { Transport } from '../bridge'
import { configEngine } from './engine'
import { signInEngine } from './signIn'
interface Call { command: string; args: Record<string, unknown> }
function fake(reply: (call: Call) => unknown = () => null) {
  const calls: Call[] = []
  const transport: Transport = {
    invoke: (command, args) => { calls.push({ command, args }); return Promise.resolve(reply({ command, args })) },
    channel: () => 'channel',
    now: () => 0,
    randomBytes: (length) => new Uint8Array(length),
  }
  const bodies = (command: string) => calls.filter((c) => c.command === command).map((c) => (c.args.request as { body: unknown }).body)
  return { transport, calls, bodies }
}
const field = {
  id: 'backups.keep', entry: 'backups.keep', items: [], section: 'Updates & Backups', label: 'Backups kept', help: 'h', level: 'basic', unit: 'backups', factor: '1', type: 'int',
  min: 3, max: 90, default: 20, choices: [], zone: null, scope: 'global', activation: 'HOT', ui_widget: 'number',
}
const checked = { command_id: 'c', base: 3, draft_hash: '9f1c', valid: true, left_out: [], strategies: [], fields: [{ field: 'backups.keep', old: 20, new: 15, problem: null, takes_effect: 'NOW', reauth: null }] }
const engine = (reply?: (call: Call) => unknown) => {
  const t = fake(reply)
  const port = configEngine(() => true, t.transport)
  if (port === null) throw new Error('no engine inside the app')
  return { ...t, port }
}
describe('the engine of the Config page', () => {
  it('is nothing in a browser, and nothing is called', () => {
    const t = fake()
    expect(configEngine(() => false, t.transport)).toBeNull()
    expect(signInEngine(() => false, t.transport)).toBeNull()
    expect(t.calls).toEqual([])
  })
  it('reads the manifest and a section by their names', async () => {
    const { port, calls } = engine((c) => (c.command === 'config_schema' ? { fields: [field], labels: { DEGRADED: 'x' } } : { version: 3, values: { 'backups.keep': 20 }, waiting: [] }))
    expect(await port.schema()).toMatchObject({ kind: 'answer', data: { fields: [{ id: 'backups.keep' }] } })
    expect(await port.section('Updates & Backups')).toEqual({ kind: 'answer', data: { version: 3, values: { 'backups.keep': 20 }, waiting: [] } })
    expect(calls.map((c) => [c.command, c.args])).toEqual([['config_schema', { request: {} }], ['config_section', { request: { section: 'Updates & Backups' } }]])
  })
  it('does not take a manifest whose factor is no power of ten, or that has a key the contract lacks', async () => {
    expect((await engine(() => ({ fields: [{ ...field, factor: '2' }], labels: {} })).port.schema()).kind).toBe('bridge_error')
    expect((await engine(() => ({ fields: [{ ...field, extra: 1 }], labels: {} })).port.schema()).kind).toBe('bridge_error')
  })
  it('sends the edits by field id, then the hash it was given and the password only where it is given', async () => {
    const { port, bodies } = engine((c) => (c.command === 'config_save_draft' ? { command_id: 'a', draft_hash: '9f1c' } : c.command === 'config_validate' ? checked : { command_id: 'b' }))
    await port.saveDraft({ 'backups.keep': 15, 'a.flag': true, 'a.empty': null })
    await port.check('9f1c')
    await port.apply('9f1c', null)
    await port.apply('9f1c', 'secret')
    expect(bodies('config_save_draft')).toEqual([{ values: { 'backups.keep': 15, 'a.flag': true, 'a.empty': null } }])
    expect(bodies('config_validate')).toEqual([{ draft_hash: '9f1c' }])
    expect(bodies('config_apply')).toEqual([{ draft_hash: '9f1c', reauth: null }, { draft_hash: '9f1c', reauth: { password: 'secret' } }])
  })
  it('checks and sends a rollback with the version, the corrections and the latest version it compared with', async () => {
    const { port, bodies } = engine((c) => (c.command === 'config_validate' ? { ...checked, draft_hash: null } : { command_id: 'b' }))
    expect((await port.checkRollback(2, { 'backups.keep': 10 })).kind).toBe('answer')
    await port.rollback(2, { 'backups.keep': 10 }, 3, 'secret')
    expect(bodies('config_validate')).toEqual([{ rollback_to: 2, values: { 'backups.keep': 10 } }])
    expect(bodies('config_rollback')).toEqual([{ version: 2, values: { 'backups.keep': 10 }, base: 3, reauth: { password: 'secret' } }])
  })
  it('reads the versions and the bundle, and sends a bundle as text with its corrections', async () => {
    const version = { version: 3, cause: 'OWNER_EDIT', applied_ts_ns: 1_767_225_600_000_000_000, applied: '2026-01-01T09:30:00-05:00', changes: [{ field: 'backups.keep', old: 20, new: 15, reason: null }] }
    const { port, bodies } = engine((c) => (c.command === 'config_versions' ? { versions: [version] } : c.command === 'config_export' ? { bundle: '{"format":"x"}' } : { command_id: 'a', draft_hash: '9f1c' }))
    expect(await port.versions()).toEqual({ kind: 'answer', data: { versions: [version] } })
    expect(await port.export()).toEqual({ kind: 'answer', data: { bundle: '{"format":"x"}' } })
    await port.import('{"format":"x"}', {})
    expect(bodies('config_import')).toEqual([{ bundle: '{"format":"x"}', values: {} }])
  })
  it('sends the new password with the one in force, and asks for a new code with it', async () => {
    const t = fake((c) => (c.command === 'owner_new_recovery_code' ? { command_id: 'b', recovery_code: 'ABCD' } : { command_id: 'a' }))
    const port = signInEngine(() => true, t.transport)
    await port?.setPassword('new one', 'new one', 'old one')
    expect(await port?.newRecoveryCode('old one')).toEqual({ kind: 'answer', data: { command_id: 'b', recovery_code: 'ABCD' } })
    expect(t.bodies('owner_set_password')).toEqual([{ password: 'new one', password_again: 'new one', reauth: { password: 'old one' } }])
    expect(t.bodies('owner_new_recovery_code')).toEqual([{ reauth: { password: 'old one' } }])
  })
})
