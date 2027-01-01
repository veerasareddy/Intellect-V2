// What may be sold or cancelled in every state (16 §4, §7, T-FSM-100, T-FSM-319): the exits of
// Positions and of Manual and both shared questions, off only while the engine link is lost.
// The exchanges written here are TEST MESSAGES.
import { expect, type Page } from '@playwright/test'
import { CONTRACT_VERSION } from '../src/contract/version'
import { held, order, position } from '../src/shared/positions/testData'
import { test } from './replay/engine'
import { followed, NORMAL, PAPER } from './replay/withBar'
import { withPages } from './replay/withPages'

const command = (op: string, body: object, answer: object) =>
  ({ line: { op, request: { command_id: 'recorded-id', idempotency_key: 'recorded-key', body } }, answer, events: [] })
const starting = [
  { line: { op: 'system.version', request: {} }, answer: { build_version: 'x', build_commit: 'x', contract_version: CONTRACT_VERSION }, events: [] },
  { line: { op: 'system.status', request: {} }, answer: { data_state: 'READY', owner: { state: 'PRESENT', earlier_install: false, setup_due: false } }, events: [] },
  command('session.login', { password: 'not stored' }, { command_id: 'recorded-id' }),
]

const halted = {
  state: 'HALTED', blocks: [],
  halt: { cause: 'database_integrity', since_ts_ns: 1, since: '2027-03-10T10:05:00-05:00', conditions: [{ invariant: 'database_integrity', healthy: false }] },
}
const stopping = { state: 'DEGRADED', halt: null, blocks: [{ scope: 'PLATFORM', reason_code: 'PLATFORM_STOPPING', message: 'Intellect is stopping.' }] }
const noEnvironment = { line: { op: 'subscribe', topics: ['mode'] }, answer: null, events: [] }

const STATES = {
  'in HALTED': [...followed('mode', PAPER), ...followed('safety', halted)],
  'while the engine stops': [...followed('mode', PAPER), ...followed('safety', stopping), ...followed('system', { platform_mode: 'SHUTTING_DOWN', stop: { restarts: false } })],
  'with the environment unknown': [noEnvironment, ...followed('safety', NORMAL)],
  'with the link lost': [...followed('mode', PAPER), ...followed('safety', NORMAL)],
}

/** A position and its sell order, so that the Positions page has something to sell and to cancel. */
const open = [...followed('positions', held([position()])), ...followed('orders', { orders: [order()] })]

const button = (page: Page, name: string | RegExp) => page.getByRole('button', { name }).first()
const dialog = (page: Page) => page.locator('dialog[open]')
const go = async (page: Page, name: string): Promise<void> => {
  await page.getByRole('navigation', { name: 'Pages' }).getByRole('button', { name }).click()
}
const silence = async (page: Page): Promise<void> => {
  await page.evaluate(() => { (window as unknown as { replaySilent: boolean }).replaySilent = true })
  await expect(page.locator('[data-link="lost"]')).toBeVisible({ timeout: 15_000 })
}

/** The controls of each page that sell or cancel, and the one among them that opens each question. */
const PAGES = [
  { page: 'Positions', controls: [/^Close all$/, /^✕ Cancel all$/, /^Sell$/, /^Cancel$/], confirm: /^Sell$/, price: /^Limit$/ },
  { page: 'Manual', controls: [/^Exit .+ at market$/, /^Limit exit for /], confirm: /^Exit .+ at market$/, price: /^Limit exit for / },
] as const

for (const [state, lines] of Object.entries(STATES)) {
  const lost = state === 'with the link lost'
  test(`every way out is ${lost ? 'off' : 'open'} ${state}`, async ({ page, engine }) => {
    // The lost link is waited for three times, each after a long silence.
    if (lost) test.slow()
    const replay = await engine.play({ exchanges: withPages([...starting, ...lines, ...open] as { line: object }[]) })
    await page.goto('/')
    await page.getByLabel('Password', { exact: true }).fill('secret')
    await page.getByRole('button', { name: 'Sign In' }).click()
    const asked = async (opener: string | RegExp, goOn: RegExp): Promise<void> => {
      await button(page, opener).click()
      const send = dialog(page).getByRole('button', { name: goOn })
      await expect(send).toBeEnabled()
      if (lost) {
        await silence(page)
        await expect(send).toBeDisabled()
        await page.keyboard.press('Escape')
        await expect(dialog(page)).toHaveCount(0)
        await page.evaluate(() => { (window as unknown as { replaySilent: boolean }).replaySilent = false })
        await expect(page.locator('[data-link="lost"]')).toHaveCount(0, { timeout: 15_000 })
      } else {
        await page.keyboard.press('Escape')
      }
    }
    for (const one of PAGES) {
      await go(page, one.page)
      for (const name of one.controls) await expect(button(page, name)).toBeEnabled()
      await asked(one.confirm, /^(?!Cancel$|Close$|Keep|✕).+/)
      await asked(one.price, /^(?!Cancel$|Close$|Keep|✕).+/)
    }
    if (lost) {
      await silence(page)
      for (const one of [...PAGES].reverse()) {
        await go(page, one.page)
        for (const name of one.controls) await expect(button(page, name)).toBeDisabled()
      }
    }
    replay.misses.length = 0
  })
}
