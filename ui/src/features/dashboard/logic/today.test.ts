import { describe, expect, it } from 'vitest'
import type { Portfolio } from '@/data/portfolio'
import type { Positions } from '@/data/positions'
import type { Wealth } from '@/data/wealth'
import { todayFigures, todayPnl } from './today'
const account = (over: Record<string, unknown> = {}) => ({ venue: 'ibkr', linked: true, currency: 'USD', today_pnl: -320, ...over })
const portfolio = (over: Record<string, unknown> = {}): Portfolio => ({ accounts: [account()], spreads: { open: 2, closed: 5, net_pnl: 0 }, risk: { daily_loss_limit: 1000 }, ...over }) as unknown as Portfolio
const positions = (over: Record<string, unknown> = {}): Positions => ({ summary: { net_pnl: 118.5, positions: 3, working_orders: 4, covered: 3 }, positions: [{ currency: 'USD' }], ...over }) as unknown as Positions
const wealth = { plan: 'WM235K', currency: 'USD', week: { pnl: 120, target: 400, pct: 30.4 } } as unknown as Wealth
const by = (figs: ReturnType<typeof todayFigures>, key: string) => figs.find((f) => f.key === key)
describe('today\'s result on the linked accounts', () => {
  it('adds the accounts that share a currency and counts the ones left out, never adding across currencies', () => {
    const p = portfolio({ accounts: [account({ today_pnl: 100 }), account({ today_pnl: -30 }), account({ currency: 'EUR', today_pnl: 999 }), account({ linked: false, today_pnl: 5 })] })
    expect(todayPnl(p)).toEqual({ amount: 70, currency: 'USD', left: 1 })
  })
  it('is nothing when no account is linked or none has a figure', () => {
    expect(todayPnl(null)).toBeNull()
    expect(todayPnl(portfolio({ accounts: [account({ linked: false })] }))).toBeNull()
    expect(todayPnl(portfolio({ accounts: [account({ today_pnl: null })] }))).toBeNull()
  })
})
describe('the day at a glance (REQ-UI-012)', () => {
  const figs = todayFigures(positions(), portfolio(), wealth)
  it('has every figure the requirement names, each linking to the page that owns it', () => {
    expect(figs.map((f) => [f.key, f.to])).toEqual([['today', 'portfolio-risk'], ['open', 'positions'], ['loss', 'portfolio-risk'], ['positions', 'positions'], ['orders', 'positions'], ['spreads', 'spread-manager'], ['week', 'wealth']])
  })
  it('writes money with its currency and a sign, and colours a loss', () => {
    expect(by(figs, 'today')).toMatchObject({ value: '-$320.00', tone: 'bad', note: 'on the linked accounts' })
    expect(by(figs, 'open')).toMatchObject({ value: '+$118.50', tone: 'good', note: 'at the bid' })
  })
  it('shows how much of the daily loss limit is used, warning at three quarters and again at the limit', () => {
    expect(by(figs, 'loss')).toMatchObject({ value: '$320.00 of $1,000', note: '32% of the limit', tone: 'muted' })
    expect(by(todayFigures(positions(), portfolio({ accounts: [account({ today_pnl: -800 })] }), wealth), 'loss')).toMatchObject({ note: '80% of the limit', tone: 'warn' })
    expect(by(todayFigures(positions(), portfolio({ accounts: [account({ today_pnl: -1000 })] }), wealth), 'loss')).toMatchObject({ tone: 'bad' })
    expect(by(todayFigures(positions(), portfolio({ accounts: [account({ today_pnl: 50 })] }), wealth), 'loss')).toMatchObject({ value: '$0.00 of $1,000', tone: 'muted' })
  })
  it('says so when no limit is set, and does not call that safe or unsafe', () => {
    expect(by(todayFigures(positions(), portfolio({ risk: { daily_loss_limit: 0 } }), wealth), 'loss')).toMatchObject({ value: '$320.00', note: 'no daily limit is set', tone: 'muted' })
  })
  it('counts what is open, working and protected, and warns when a position is not covered', () => {
    expect(by(figs, 'positions')).toMatchObject({ value: '3', note: '3 of 3 protected', tone: 'muted' })
    expect(by(todayFigures(positions({ summary: { net_pnl: 0, positions: 3, working_orders: 0, covered: 2 } }), portfolio(), wealth), 'positions')).toMatchObject({ note: '2 of 3 protected', tone: 'warn' })
    expect(by(figs, 'orders')?.value).toBe('4')
    expect(by(figs, 'spreads')?.value).toBe('2')
  })
  it('shows the plan week with its plan and money', () => {
    expect(by(figs, 'week')).toMatchObject({ value: '30%', note: 'WM235K · +$120.00 of $400' })
  })
  it('shows a dash for everything it has not heard yet, never zero', () => {
    const none = todayFigures(null, null, null)
    expect(none.map((f) => f.value)).toEqual(['—', '—', '—', '—', '—', '—', '—'])
  })
  it('says nothing open when nothing is', () => {
    expect(by(todayFigures(positions({ summary: { net_pnl: 0, positions: 0, working_orders: 0, covered: 0 } }), portfolio(), wealth), 'open')).toMatchObject({ value: '$0.00', note: 'nothing open', tone: 'muted' })
  })
})
