// The self-check's side of the page (25 §4), on the replayed pages: `pages.js` as it stands, run
// before the page's own scripts as the web view of the app runs it, and asked with the lines that
// `self_check/pages.rs` sends.
import { fileURLToPath } from 'node:url'
import { expect, type Page } from '@playwright/test'
import { CONTRACT_VERSION } from '../src/contract/version'
import { test } from './replay/engine'
import { withPages } from './replay/withPages'

const SCRIPT = fileURLToPath(new URL('../../desktop/src/self_check/pages.js', import.meta.url))

const version = { line: { op: 'system.version', request: {} }, answer: { build_version: '2.0.0', build_commit: 'c', contract_version: CONTRACT_VERSION }, events: [] }
const ready = (state: string) => ({ line: { op: 'system.status', request: {} }, answer: { data_state: 'READY', owner: { state, earlier_install: false, setup_due: false } }, events: [] })
const command = (op: string, body: unknown, answer: unknown) => ({ line: { op, request: { command_id: 'x', idempotency_key: 'x', body } }, answer, events: [] })
/** What the page Config reads: the manifest of this one setting, its section and the state of the engine. */
const field = {
  id: 'backups.keep', entry: 'backups.keep', items: [], section: 'Updates & Backups', label: 'Backups kept', help: 'Help.', level: 'basic', unit: 'backups', factor: '1', type: 'int',
  min: 3, max: 90, default: 14, choices: [], zone: null, scope: 'global', activation: 'HOT', ui_widget: 'number',
}
const config = (keep: number) => [
  { line: { op: 'subscribe', topics: ['config'] }, answer: null, events: [{ v: 1, topic: 'config', kind: 'snapshot', seq: 0, ts_ns: 1, data: { version: 1, waiting: [] } }] },
  { line: { op: 'config.schema', request: {} }, answer: { fields: [field], labels: {} }, events: [] },
  { line: { op: 'config.section', request: { section: 'Updates & Backups' } }, answer: { version: 1, values: { 'backups.keep': keep }, waiting: [] }, events: [] },
  ready('PRESENT'),
]
const ask = (page: Page, line: string): Promise<unknown> => page.evaluate(line)
/** Sent again until it says something, as the app does. */
const until = (page: Page, line: string) => expect.poll(() => ask(page, line), line).toBe(true)
const open = async (page: Page) => {
  await page.addInitScript({ path: SCRIPT })
  await page.goto('/')
}
const toConfig = async (page: Page) => {
  for (const key of ['config', 'section']) await until(page, `window.__selfCheck.press("${key}")`)
}

test('the first step: it types, presses each button once and sees the pages and the setting', async ({ page, engine }) => {
  await engine.play({ exchanges: withPages([
    version, ready('NONE'),
    command('owner.create', { password: 'x', password_again: 'x' }, { command_id: 'x', recovery_code: 'ABCDEFGHIJ' }), ready('PRESENT'),
    command('owner.confirm_recovery_code', { recovery_code: 'x' }, { command_id: 'x' }), ready('PRESENT'), ...config(15),
  ]) })
  await open(page)
  const password = await ask(page, 'window.__selfCheck.draw()')
  expect(password).toMatch(/^[0-9a-f]{48}$/)
  expect(await ask(page, 'window.__selfCheck.draw()')).toBe(password)
  expect(await ask(page, 'window.__selfCheck.signedIn()')).toBeNull()
  expect(await ask(page, 'window.__selfCheck.configShown()')).toBeNull()
  expect(await ask(page, 'window.__selfCheck.fill(1, "one field is not two")')).toBeNull()
  // The button is off until the page has heard what was typed, and a press of it is not made.
  await expect(page.getByLabel('Type it again')).toBeVisible()
  expect(await ask(page, 'window.__selfCheck.press("create")')).toBeNull()
  await until(page, `window.__selfCheck.fill(2, "${String(password)}")`)
  await until(page, 'window.__selfCheck.press("create")')
  await until(page, 'window.__selfCheck.press("create")') // sent again: nothing is pressed
  await until(page, 'window.__selfCheck.press("written")')
  await until(page, 'window.__selfCheck.signedIn()')
  expect(await ask(page, 'window.__selfCheck.configShown()')).toBeNull()
  await toConfig(page)
  await until(page, 'window.__selfCheck.configShown()')
  expect(await ask(page, 'window.__selfCheck?.errors ?? null')).toEqual([])
})

test('where the set-up list is due, the pages open only once its button is pressed', async ({ page, engine }) => {
  await engine.play('fresh-install')
  await open(page)
  await until(page, 'window.__selfCheck.fill(2, "a password of this test")')
  await until(page, 'window.__selfCheck.press("create")')
  await until(page, 'window.__selfCheck.press("written")')
  await expect(page.getByRole('region', { name: 'Set up Intellect' })).toBeVisible()
  expect(await ask(page, 'window.__selfCheck.signedIn()')).toBeNull()
  await until(page, 'window.__selfCheck.press("dashboard")')
  await until(page, 'window.__selfCheck.signedIn()')
  expect(await ask(page, 'window.__selfCheck?.errors ?? null')).toEqual([])
})
test('the second step signs in, and another value or one half of the page is not the setting', async ({ page, engine }) => {
  await engine.play({ exchanges: withPages([version, ready('PRESENT'), command('session.login', { password: 'x' }, { command_id: 'x' }), ...config(14)]) })
  await open(page)
  await until(page, 'window.__selfCheck.fill(1, "a password of this test")')
  await until(page, 'window.__selfCheck.press("sign_in")')
  await until(page, 'window.__selfCheck.signedIn()')
  await toConfig(page)
  const input = page.getByLabel('Backups kept')
  await expect(input).toHaveValue('14')
  expect(await ask(page, 'window.__selfCheck.configShown()')).toBeNull() // the heading alone
  await input.fill('15')
  await until(page, 'window.__selfCheck.configShown()')
  await page.evaluate(() => { document.querySelectorAll('h1').forEach((heading) => { heading.remove() }) })
  expect(await ask(page, 'window.__selfCheck.configShown()')).toBeNull() // the value alone
})

test('the page Options is opened and seen only once it shows the signal of an engine without prices', async ({ page, engine }) => {
  await engine.play('no-prices')
  await open(page)
  await until(page, 'window.__selfCheck.fill(1, "a password of this test")')
  await until(page, 'window.__selfCheck.press("sign_in")')
  await until(page, 'window.__selfCheck.signedIn()')
  expect(await ask(page, 'window.__selfCheck.optionsShown()')).toBeNull() // another page
  await until(page, 'window.__selfCheck.press("options")')
  await until(page, 'window.__selfCheck.optionsShown()')
  await page.getByText('SPX · no expiry today').evaluate((line) => { line.textContent = 'Connecting…' })
  expect(await ask(page, 'window.__selfCheck.optionsShown()')).toBeNull() // nothing of the engine in the head
  await page.getByText('Connecting…').evaluate((line) => { line.textContent = 'SPX · no expiry today' })
  await until(page, 'window.__selfCheck.optionsShown()')
  await page.evaluate(() => { document.querySelector('section[aria-label="Today\'s signal"]')?.remove() })
  expect(await ask(page, 'window.__selfCheck.optionsShown()')).toBeNull() // the heading alone
})

test('the page Manual is opened and seen only once it says that the engine has no chain', async ({ page, engine }) => {
  await engine.play('no-prices')
  await open(page)
  await until(page, 'window.__selfCheck.fill(1, "a password of this test")')
  await until(page, 'window.__selfCheck.press("sign_in")')
  await until(page, 'window.__selfCheck.signedIn()')
  expect(await ask(page, 'window.__selfCheck.manualShown()')).toBeNull() // another page
  await until(page, 'window.__selfCheck.press("manual")')
  await until(page, 'window.__selfCheck.manualShown()')
  await page.getByText('there is no chain').evaluate((line) => { line.remove() })
  expect(await ask(page, 'window.__selfCheck.manualShown()')).toBeNull() // the heading alone
})

test('an error of the page’s first line is heard, and so is one that nobody awaits', async ({ page, engine }) => {
  await engine.play({ exchanges: [version, ready('PRESENT')] })
  await page.route('**/', async (route) => {
    const response = await route.fetch()
    const early = '<head><script>throw new Error("the first line")</script>'
    await route.fulfill({ response, body: (await response.text()).replace('<head>', early) })
  })
  await open(page)
  await expect(page.getByLabel('Password', { exact: true })).toBeVisible()
  await page.evaluate(() => { void Promise.reject(new Error('nobody waits')) })
  await expect.poll(() => ask(page, 'window.__selfCheck.errors')).toEqual([
    expect.stringContaining('the first line'),
    expect.stringContaining('nobody waits'),
  ])
})
