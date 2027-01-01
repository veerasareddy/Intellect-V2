// The one top bar on every page, in the app (T-UI-003, T-UI-058; scenario SAFETY_CONTROLS). The
// exchanges written here are TEST MESSAGES: what the engine's topics say and how it answers.
import { expect, type Page } from '@playwright/test'
import { PAGES } from '../src/app/route'
import { test } from './replay/engine'
import { followed, message, NORMAL, PAPER } from './replay/withBar'
import { withPages } from './replay/withPages'

const bar = (page: Page) => page.getByRole('region', { name: 'Top bar' })

const ID = { command_id: 'recorded-id', idempotency_key: 'recorded-key' }
const command = (op: string, body: object, answer: object, events: object[] = []) =>
  ({ line: { op, request: { ...ID, body } }, answer, events })
const accepted = { command_id: 'recorded-id' }

const start = [
  { line: { op: 'system.version', request: {} }, answer: { build_version: 'x', build_commit: 'x', contract_version: '' }, events: [] },
  { line: { op: 'system.status', request: {} }, answer: { data_state: 'READY', owner: { state: 'PRESENT', earlier_install: false, setup_due: false } }, events: [] },
]

async function open(page: Page, engine: { play: (recording: object) => Promise<{ misses: string[] }> }, extra: object[]) {
  const { CONTRACT_VERSION } = await import('../src/contract/version')
  const version = { ...start[0], answer: { build_version: 'x', build_commit: 'x', contract_version: CONTRACT_VERSION } }
  const login = command('session.login', { password: 'not stored' }, accepted)
  const replay = await engine.play({ exchanges: withPages([version, start[1] as object, login, start[1] as object, ...extra] as { line: object }[]) })
  await page.goto('/')
  await page.getByLabel('Password', { exact: true }).fill('secret')
  await page.getByRole('button', { name: 'Sign In' }).click()
  await expect(bar(page)).toBeVisible()
  return replay
}

test('every page shows the one top bar with each control the requirement names', async ({ page, engine }) => {
  const replay = await open(page, engine, [...followed('mode', PAPER), ...followed('safety', NORMAL)])
  for (const { key } of PAGES) {
    await page.goto(`/#${key}`)
    await expect(bar(page)).toHaveCount(1)
    for (const text of ['PAPER', 'AUTO: DRY RUN', '🧪 SIM', 'ENGINE ONLINE']) await expect(bar(page)).toContainText(text)
    for (const name of ['Engage kill switch', 'Turn Dry Run off', 'Restart system', 'Shutdown system', 'Sign out']) {
      await expect(bar(page).getByRole('button', { name })).toBeEnabled()
    }
    await expect(page.getByRole('navigation', { name: 'Quick links' })).toHaveCount(0)
    await expect(page.getByText('INTELLECT', { exact: true })).toHaveCount(1)
  }
  // The pages ask their own questions, which no line here answers; only the bar is looked at.
  replay.misses.length = 0
})

test('the kill switch engages with one click, shows only on the engine’s word, and its release asks once', async ({ page, engine }) => {
  const evidence = { action: 'Releasing the kill switch', environment: 'PAPER', auto_orders: 'AUTO: DRY RUN', active_strategies: 1 }
  const killed = { ...PAPER, kill_switch: true }
  await open(page, engine, [
    ...followed('mode', PAPER), ...followed('safety', NORMAL),
    command('mode.set_kill_switch', { engaged: true }, accepted, [message('mode', killed, 1, 'delta')]),
    ...followed('mode', killed), ...followed('safety', NORMAL),
    command('mode.set_kill_switch', { engaged: false }, { reason_code: 'CONFIRMATION_REQUIRED', message: 'Confirm it.', evidence }),
    ...followed('mode', killed), ...followed('safety', NORMAL),
    command('mode.set_kill_switch', { engaged: false, confirm: true }, accepted, [message('mode', PAPER, 2, 'delta')]),
  ])
  await bar(page).getByRole('button', { name: 'Engage kill switch' }).click()
  await expect(page.getByText('Positions stay open.')).toBeVisible()
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Flatten All' })).toBeDisabled()
  await bar(page).getByRole('button', { name: 'Release kill switch' }).click()
  await expect(page.getByRole('dialog')).toContainText('1 active strategy can start again.')
  await page.getByRole('button', { name: 'Confirm', exact: true }).click()
  await expect(bar(page).getByRole('button', { name: 'Engage kill switch' })).toBeVisible()
  await expect(page.getByText('Positions stay open.')).toHaveCount(0)
})

test('HALTED shows its cause, and Resume asks for the password again', async ({ page, engine }) => {
  const halt = {
    cause: 'database_integrity', since_ts_ns: 1, since: '2027-03-10T10:05:00-05:00',
    conditions: [{ invariant: 'database_integrity', healthy: false }],
  }
  await open(page, engine, [
    ...followed('mode', PAPER), ...followed('safety', { state: 'HALTED', blocks: [], halt }),
    command('safety.resume', { reauth: { password: 'not stored' } }, { reason_code: 'HALT_CONDITION_UNHEALTHY', message: 'Still unhealthy.', evidence: {} }),
  ])
  await expect(bar(page)).toContainText('HALTED')
  // The Dashboard under the bar says the cause too; this is the bar's own line.
  await expect(page.getByRole('alert').getByText('Trading is halted since Mar 10, 10:05 ET: the database failed its check.', { exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'Resume', exact: true }).click()
  await page.getByLabel('Type your password again').fill('not stored') // the word a recording has for a password
  await page.getByRole('button', { name: 'Resume trading' }).click()
  await expect(page.getByText('Still unhealthy. (HALT_CONDITION_UNHEALTHY)')).toBeVisible()
})

test('DEGRADED names its scope and reason', async ({ page, engine }) => {
  const blocks = [{ scope: 'INSTRUMENT', key: 'SPX', reason_code: 'FEED_STALE', message: 'The SPX feed is stale.' }]
  await open(page, engine, [...followed('mode', PAPER), ...followed('safety', { state: 'DEGRADED', blocks, halt: null })])
  await expect(bar(page)).toContainText('DEGRADED')
  await expect(page.getByText('SPX: The SPX feed is stale. (FEED_STALE)')).toBeVisible()
})

test('a silent engine gets a banner and every command is off', async ({ page, engine }) => {
  await open(page, engine, [...followed('mode', PAPER), ...followed('safety', NORMAL)])
  await expect(page.locator('[data-link="lost"]')).toHaveCount(0)
  await page.evaluate(() => { (window as unknown as { replaySilent: boolean }).replaySilent = true })
  await expect(page.locator('[data-link="lost"]')).toContainText('not the broker', { timeout: 15_000 })
  await expect(bar(page)).toContainText('ENGINE LINK LOST')
  await expect(bar(page)).toContainText('ENVIRONMENT UNKNOWN')
  for (const name of ['Restart system', 'Shutdown system', 'Sign out']) await expect(bar(page).getByRole('button', { name })).toBeDisabled()
  await expect(bar(page).getByRole('button', { name: 'Sign out' })).toHaveAttribute('title', 'The engine link is lost.')
  // Spreads is not moved to the engine yet, so the whole page is off with the link.
  await page.goto('/#spread-manager')
  await expect(page.locator('fieldset button').first()).toBeDisabled()
  await expect(page.locator('fieldset button:enabled')).toHaveCount(0)
})
