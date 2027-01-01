// The Positions page on the engine's own recordings (`openRecorded`), and TEST MESSAGES for what a
// played day never brings: a gap, a stuck exit, a short, a refusal by the broker, a lost answer.
// Those are built on the contract types (`shared/positions/testData.ts`).
import { readFileSync } from 'node:fs'
import { expect, type Page } from '@playwright/test'
import type { Order, Positions, Venue } from '../src/contract/types'
import { CONTRACT_VERSION } from '../src/contract/version'
import { held, order, position, sale, totals } from '../src/shared/positions/testData'
import type { test } from './replay/engine'
import { followed, PAPER } from './replay/withBar'
import { withPages } from './replay/withPages'

type Engine = Parameters<Parameters<typeof test>[2]>[0]['engine']

const NOW = '2027-03-10T10:00:00-05:00'
const session = (id: string) => ({ id, state: 'OPEN', reason: null, open: '2027-03-10T09:30:00-05:00', close: '2027-03-10T16:00:00-05:00', next_open: null })
const owner = { state: 'PRESENT', earlier_install: false, setup_due: false }
const read = (op: string, request: object, answer: object) => ({ line: { op, request }, answer, events: [] })
const ID = { command_id: 'recorded-id', idempotency_key: 'recorded-key' }
/** A command the page is expected to send, what it answers, and the messages that follow it. */
export const command = (op: string, body: object, answer: object = { command_id: 'recorded-id' }, events: object[] = []) =>
  ({ line: { op, request: { ...ID, body } }, answer, events })

const statistics = {
  provisional: 0, other_currency: 0, summary: null, curve: [], strategies: [], scanners: [], results: [], exits: [], sides: [], entry_times: [],
  vix: { buckets: [], without_reading: 0 }, blocked: { total: 0, reasons: [] }, execution: { brokers: [], fill_to_protection: null },
}

export interface Stands {
  readonly positions: Positions
  readonly orders: readonly Order[]
  /** The brokers the engine reports; the paper IBKR account, ready, when left out. */
  readonly venues?: readonly Venue[]
}

const stretch = ({ positions, orders, venues = [{ id: 'ibkr', state: 'READY', accounts: [] }] }: Stands) => [
  read('system.status', {}, { data_state: 'READY', owner, sessions: { now: NOW, instruments: ['SPX', 'SPY', 'QQQ'].map(session) } }),
  read('venues.list', {}, { venues }),
  read('stats.single', { book: PAPER.automated_book, days: 1 }, statistics),
  ...followed('positions', positions),
  ...followed('orders', { orders }),
]

interface More {
  readonly options?: Parameters<Engine['play']>[1]
}

/** Plays the engine with what stands, signs in and opens the page. `then` are the commands expected, in order. */
export async function openPositions(page: Page, engine: Engine, stands: Stands, then: readonly ReturnType<typeof command>[] = [], more: More = {}) {
  const after = stretch(stands)
  const replay = await engine.play({
    exchanges: withPages([
      read('system.version', {}, { build_version: 'x', build_commit: 'x', contract_version: CONTRACT_VERSION }),
      read('system.status', {}, { data_state: 'READY', owner }),
      command('session.login', { password: 'not stored' }),
      ...after,
      ...then.flatMap((one) => [one, ...after]),
    ] as { line: object }[]),
  }, more.options)
  await signIn(page)
  return replay
}

async function signIn(page: Page) {
  await page.goto('/')
  await page.getByLabel('Password', { exact: true }).fill('a password of this test')
  await page.getByRole('button', { name: 'Sign In' }).click()
  await page.getByRole('navigation', { name: 'Pages' }).waitFor()
  await page.goto('/#positions')
  await expect(page.getByRole('heading', { level: 1, name: /Positions Dashboard/ })).toBeVisible()
}

/** Plays a recording that begins with what is held and what works, and opens the page. Gives the trade of
 *  the strategy and that of the owner's order, whose ids a new recording can change. */
export async function openRecorded(page: Page, engine: Engine, name: string) {
  const recorded = readFileSync(new URL(`fixtures/${name}.json`, import.meta.url), 'utf8')
  const { exchanges } = JSON.parse(recorded) as { exchanges: { events: { topic: string; data: Stands['positions'] & Pick<Stands, 'orders'> }[] }[] }
  const first = (topic: string) => exchanges.flatMap((one) => one.events).find((one) => one.topic === topic)?.data
  const strategy = first('positions')?.positions.find((one) => one.origin === 'STRATEGY')?.trade_id ?? 'not recorded'
  const manual = first('orders')?.orders.find((one) => one.origin === 'MANUAL')?.trade_id ?? 'not recorded'
  const replay = await engine.play(name)
  await signIn(page)
  return { replay, strategy, manual }
}

const LIVE = { manual_route: 'ACCOUNT', destination: 'IBKR ••••4567', real_money: true } as const

/** An entry has no reason at all, so the key is left out. */
export const ENTRY = JSON.parse(JSON.stringify({
  ...order({ order_id: 'o-2', trade_id: 'T-N', origin: 'MANUAL', side: 'BUY', limit_px: '4.50', over_entry_pct: null, entry_px: null }), role: 'ENTRY', reason: undefined,
})) as Order

/** A full page: a covered position, one with a stuck exit, a short, a refused order, an entry with no position and a sale in no trade. */
export const BUSY: Stands = {
  positions: held([
    position(),
    position({
      trade_id: 'T-B', route: LIVE, book: 'LIVE', pnl: { amount: '-60.00', currency: 'USD' }, pnl_pct: '-0.0638',
      protection: { required: '2', working: '0', state: 'GAP', waits_for: { reason_code: 'MARKET_SELL_REFUSED_LIVE_SELL', message: 'An earlier sell may still be working' } },
      exit: {
        step: 'HELD', reason: 'HARD_STOP', round: 1, next_try_ts_ns: null, next_try: null, stop_stands: false,
        waits_for: { reason_code: 'MARKET_SELL_REFUSED_LIVE_SELL', message: 'An earlier sell may still be working', order_id: 'o-9', only_owner_can_end: false, position_unconfirmed: false },
      },
    }),
    position({ trade_id: 'T-C', side: 'SHORT', policy: 'USER_MANAGED', shield: null, target: null, protection: { required: '1', working: '0', state: 'NONE' }, qty: '1', hand_back: { due: null } }),
  ], {
    unassigned: [sale({ trades: ['T-A', 'T-B'] })],
    totals: { real: totals({ positions: 3, working_orders: 2, contracts: 5, covered: 2 }), dry_run: totals({ positions: 0, working_orders: 0, contracts: 0, covered: 0, cost: null, value: null, net_pnl: null, if_targets_fill: null, max_loss: null, reward_to_risk: null }) },
  }),
  orders: [
    order(),
    ENTRY,
    order({ order_id: 'o-3', trade_id: 'T-B', state: 'REJECTED', venue_status: 'Inactive', reject: { reason_code: 'PRICE_REFUSED', message: 'Price outside the range', venue_text: 'Order price is invalid' } }),
  ],
}
