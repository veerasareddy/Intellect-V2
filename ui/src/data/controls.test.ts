// What the top bar sends to the engine and what it takes from its two topics (T-UI-003).
import { describe, expect, it } from 'vitest'
import type { Transport } from './bridge'
import { controlEngine } from './controls'

interface Request { readonly body: object; readonly command_id: string }
interface Sent { readonly command: string; readonly args: Record<string, unknown> }

/** An engine that accepts every command, and keeps what each topic listens with. */
function transport() {
  const sent: Sent[] = []
  const channels: ((message: unknown) => void)[] = []
  const at: Transport = {
    invoke: (command, args) => {
      sent.push({ command, args })
      const request = args.request as Request | undefined
      return Promise.resolve(command.includes('subscribe') || command === 'heartbeat' ? null : { command_id: request?.command_id })
    },
    channel: (onMessage) => channels.push(onMessage),
    now: () => 1_800_000_000_000,
    randomBytes: (length) => new Uint8Array(length).fill(7),
    after: () => () => undefined,
  }
  return { at, sent, channels }
}

const message = (topic: string, data: object) => ({ v: 1, topic, kind: 'snapshot', seq: 0, ts_ns: 1, data })
const MODE = { environment: 'paper', dry_run: { paper: true, live: true }, manual_route: { paper: 'SIM', live: 'SIM' }, kill_switch: false, automated_book: 'DRY' }
const HALT = { cause: 'database_integrity', since_ts_ns: 1, since: '2027-03-10T10:05:00-05:00', conditions: [] }

describe('controlEngine', () => {
  it('has no engine in a browser', () => {
    expect(controlEngine(() => false)).toBeNull()
  })

  it('sends each command with what was asked, and nothing that was not', async () => {
    const { at, sent } = transport()
    const engine = controlEngine(() => true, at)
    if (engine === null) throw new Error('no engine')
    await engine.killSwitch(true)
    await engine.killSwitch(false, true)
    await engine.dryRun('live', false)
    await engine.dryRun('live', false, true)
    await engine.resume('pw')
    await engine.shutdown(null)
    await engine.restart('st_1')
    expect(sent.map((one) => [one.command, (one.args.request as Request).body])).toEqual([
      ['mode_set_kill_switch', { engaged: true }],
      ['mode_set_kill_switch', { engaged: false, confirm: true }],
      ['mode_set_dry_run', { environment: 'live', enabled: false }],
      ['mode_set_dry_run', { environment: 'live', enabled: false, confirm: true }],
      ['safety_resume', { reauth: { password: 'pw' } }],
      ['system_shutdown', {}],
      ['system_restart', { token: 'st_1' }],
    ])
  })

  it.each([
    ['an environment it does not know', { ...MODE, environment: 'sim' }],
    ['a field that it would leave out', { ...MODE, account: '4567' }],
    ['no kill switch', { ...MODE, kill_switch: undefined }],
  ])('takes no mode with %s', (_name, data) => {
    const { at, channels } = transport()
    const engine = controlEngine(() => true, at)
    engine?.mode.subscribe(() => undefined)
    channels[0]?.(message('mode', data))
    expect(engine?.mode.get().data).toBeNull()
  })

  it('keeps what is open at a broker, without what a Dry Run holds, from the positions and their changes', () => {
    const { at, channels } = transport()
    const engine = controlEngine(() => true, at)
    engine?.open.subscribe(() => undefined)
    const book = (positions: number, working_orders: number) => ({
      positions, working_orders, contracts: 0, covered: 0, cost: null, value: null, net_pnl: null, if_targets_fill: null, max_loss: null, reward_to_risk: null,
    })
    const said = (real: object, dry_run: object, unassigned: object[] = []) => ({ totals: { real, dry_run }, unassigned })
    channels[0]?.(message('positions', { ...said(book(1, 0), book(1, 2)), positions: [] }))
    expect(engine?.open.get().data).toEqual({ positions: 1, orders: 0, unmatched: 0 })
    const sale = { exec_key: 'x', account: 'a', side: 'SELL', at: 'x', qty: '1', px: null, trades: [], contract: null, other_contract: 'X' }
    const change = { ...said(book(0, 1), book(0, 0), [sale]), upsert: [], remove: [] }
    channels[0]?.({ ...message('positions', change), kind: 'delta', seq: 1 })
    expect(engine?.open.get()).toMatchObject({ data: { positions: 0, orders: 1, unmatched: 1 }, current: true })
  })

  it('keeps whether a planned stop runs, from the system topic', () => {
    const { at, channels } = transport()
    const engine = controlEngine(() => true, at)
    engine?.system.subscribe(() => undefined)
    channels[0]?.(message('system', { platform_mode: 'SHUTTING_DOWN', sessions: {}, stop: { began: 'x', restarts: true, asked: null } }))
    expect(engine?.system.get().data).toEqual({ platform_mode: 'SHUTTING_DOWN', stop: { restarts: true, asked: null } })
  })

  it('sends the owner’s answer to a stop that has gone on too long, and keeps the list that it asks about', () => {
    const { at, sent, channels } = transport()
    const engine = controlEngine(() => true, at)
    if (engine === null) throw new Error('no engine')
    engine.system.subscribe(() => undefined)
    const list = { token: 'st_1', in_session_window: true, state_known: true, positions: [], orders: [], venues_not_ready: [], halt: null, fees_not_final: 0 }
    const stop = { began: 'x', restarts: false, asked: list }
    channels[0]?.(message('system', { platform_mode: 'SHUTTING_DOWN', sessions: {}, stop }))
    expect(engine.system.get().data?.stop?.asked).toEqual(list)
    void engine.quitAnyway('st_1')
    void engine.keepRunning()
    expect(sent.map((one) => [one.command, (one.args.request as Request).body])).toContainEqual(['system_answer_stop', { answer: 'QUIT_ANYWAY', token: 'st_1' }])
    expect(sent.map((one) => [one.command, (one.args.request as Request).body])).toContainEqual(['system_answer_stop', { answer: 'KEEP_RUNNING' }])
    // A list that this page cannot read whole is no message of the topic.
    channels[0]?.({ ...message('system', { platform_mode: 'SHUTTING_DOWN', sessions: {}, stop: { ...stop, asked: { ...list, more: 1 } } }), seq: 1, kind: 'delta' })
    expect(engine.system.get().current).toBe(false)
  })
  it('takes the two topics as the engine sends them', () => {
    const { at, channels } = transport()
    const engine = controlEngine(() => true, at)
    engine?.mode.subscribe(() => undefined)
    engine?.safety.subscribe(() => undefined)
    const blocks = [{ scope: 'PLAN', key: { wealth_plan: 'WM231K', environment: 'paper' }, reason_code: 'R', message: 'm' }]
    channels[0]?.(message('mode', MODE))
    channels[1]?.(message('safety', { state: 'HALTED', blocks, halt: HALT }))
    expect(engine?.mode.get().data).toEqual(MODE)
    expect(engine?.safety.get().data).toEqual({ state: 'HALTED', blocks, halt: HALT })
  })
})
