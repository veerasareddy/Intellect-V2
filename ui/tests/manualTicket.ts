// TEST MESSAGES for the Manual ticket and the strip below it: no recording of the engine holds a check,
// an order or a position yet, and the check is renewed by the clock, so a replay cannot count it. The
// afternoon of the sample day gives the chain and the chart; this file answers the rest. Once a recording
// holds these moments, only the source named here changes.
import type { Page } from '@playwright/test'
import type { Mode, Order, PlaceOrder, Positions, Preflight } from '../src/contract/types'
import { preflight } from '../src/features/manual/testData'
import { held, order } from '../src/shared/positions/testData'
import { open } from './manualPage'
import type { test } from './replay/engine'
import { message, PAPER } from './replay/withBar'

type Engine = Parameters<Parameters<typeof test>[2]>[0]['engine']

export const SIM = 'sim:paper:RUN1'
export const CALL_5990 = 'Call 5990, ask 18.90: load it'
export const CONTRACT = 'SPXW:SPX:20270310:5990:C'

/** What stands at the engine; a test changes it while the page runs. */
export interface World {
  mode: Mode
  account: string
  session: string | null
  positions: Positions
  orders: Order[]
  /** What the next check says. */
  check: Parameters<typeof preflight>[0]
  /** What `orders.place` does: an order that is taken (and then what the orders topic says), a refusal, or no answer at all. */
  place: 'taken' | 'lost' | { readonly refused: string }
  /** The operation that answers with a refusal, as a chain that cannot be read. */
  broken: string | null
}

export interface Desk {
  readonly world: World
  /** The bodies of the commands the page sent, by operation. */
  readonly sent: (op: string) => unknown[]
  /** The token of the last check that was answered before the order arrived; the clock renews the check also after it. */
  readonly newestAtPlace: () => string
}

/** The simulator has an account only while a day is played (19 §4). */
const SIMULATOR = (world: World) => ({
  venues: world.session === null ? [] : [{ id: 'sim', state: 'READY', accounts: [{ account: world.account, shown: 'sim:paper:••••' }] }],
})

function placed(world: World, body: PlaceOrder): { answer: unknown; events: unknown[] } | null {
  if (world.place === 'lost') return null
  if (world.place !== 'taken') return { answer: { reason_code: 'BUYING_POWER', message: world.place.refused, evidence: {} }, events: [] }
  const contract = { instrument: 'SPX', contract_id: body.contract, expiry: '20270310', strike: '5990', side: 'CALL' } as Order['contract']
  const working = order({ order_id: 'o-new', trade_id: 'T-new', side: 'BUY', qty: body.qty, limit_px: body.limit_px ?? null, contract })
  // An entry has no reason at all, so the key is left out.
  const entry = JSON.parse(JSON.stringify({ ...working, role: 'ENTRY', reason: undefined })) as object
  return { answer: { trade_id: 'T-new', order_id: 'o-new', command_id: 'recorded-id' }, events: [message('orders', entry, 1, 'delta')] }
}

const REFUSED = { answer: { reason_code: 'NOT_AVAILABLE', message: 'It cannot be read now', evidence: {} }, events: [] }
/** The operation that answers with a refusal: the one the test broke, and any market read of an instrument the recording does not follow. */
const unreadable = (world: World, command: string, request: { symbol?: string }): boolean =>
  command.replace('_', '.') === world.broken || (command.startsWith('market_') && request.symbol === 'QQQ')
/** The topics, the brokers and the status; the recording answers all else. */
function reads(world: World, command: string, request: { topics?: string[]; op?: string }) {
  const snapshots: Record<string, () => object> = { mode: () => world.mode, positions: () => world.positions, orders: () => ({ orders: world.orders }) }
  if (command === 'subscribe' || command === 'unsubscribe') {
    const topic = request.topics?.[0] ?? ''
    const data = snapshots[topic]
    if (data === undefined || request.op === undefined) return undefined
    return { answer: null, events: command === 'subscribe' ? [message(topic, data())] : [] }
  }
  if (command === 'venues_list') return { answer: SIMULATOR(world), events: [] }
  if (command === 'system_status') {
    const session = world.session === null ? {} : { session: { session: world.session, kind: 'SYNTHETIC' } }
    return { answer: { data_state: 'READY', owner: { state: 'PRESENT', earlier_install: false, setup_due: false }, ...session }, events: [] }
  }
  return undefined
}
export async function openTicket(page: Page, engine: Engine, start: Partial<World> = {}): Promise<Desk> {
  const world: World = {
    mode: PAPER as Mode, account: SIM, session: 'sample-day', positions: held([]), orders: [], check: {}, place: 'taken', broken: null, ...start,
  }
  const commands: { op: string; body: unknown }[] = []
  let checks = 0
  let atPlace = 0
  const own = (command: string, request: unknown) => {
    const asked = request as { body?: unknown; symbol?: string; topics?: string[]; op?: string }
    const { body } = asked
    if (unreadable(world, command, asked)) return REFUSED
    const read = reads(world, command, asked)
    if (read !== undefined || body === undefined || !/^(orders|positions)_/.test(command)) return read
    commands.push({ op: command.replace('_', '.'), body })
    if (command === 'orders_preflight') {
      // The check answers the bid the chain shows for this contract.
      const answer: Preflight = preflight({ bid: '18.40', ...world.check, token: `tok-${String(++checks)}` })
      return { answer, events: [] }
    }
    if (command === 'orders_cancel_all') return { answer: { command_id: 'recorded-id', left_out: [] }, events: [] }
    if (command !== 'orders_place') return { answer: { command_id: 'recorded-id' }, events: [] }
    atPlace = checks
    return placed(world, body as PlaceOrder)
  }
  await open(page, engine, 'sample-day-afternoon', { own })
  return { world, sent: (op) => commands.filter((one) => one.op === op).map((one) => one.body), newestAtPlace: () => `tok-${String(atPlace)}` }
}
