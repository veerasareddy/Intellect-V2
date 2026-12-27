// The provider in the page: the built UI runs its own bridge, and the replay stands where the
// desktop shell does. The exchanges here are TEST MESSAGES that check the provider in a browser;
// they are not recordings of the engine. Config is the one page that reads the engine today.
import { expect, type Page } from '@playwright/test'
import { CONTRACT_VERSION } from '../src/contract/version'
import { signIn } from './helpers'
import { test } from './replay/engine'
import { withPages } from './replay/withPages'

const envelope = (body: unknown) => ({ command_id: 'x', idempotency_key: 'x', body })
const event = (kind: string, seq: number, data: unknown) => ({ v: 1, topic: 'config', kind, seq, ts_ns: 1, data })
const version = { line: { op: 'system.version', request: {} }, answer: { build_version: '2', build_commit: 'c', contract_version: CONTRACT_VERSION }, events: [] }
const subscribe = { line: { op: 'subscribe', topics: ['config'] }, answer: null, events: [event('snapshot', 0, { version: 1, waiting: [] })] }
const section = (keep: number, at: number) => ({ line: { op: 'config.section', request: { section: 'Updates & Backups' } }, answer: { version: at, values: { 'backups.keep': keep }, waiting: [] }, events: [] })
// The sign-in that stands before every page inside the app.
const SIGN_IN = [
  { line: { op: 'system.status', request: {} }, answer: { data_state: 'READY', owner: { state: 'PRESENT', earlier_install: false } }, events: [] },
  { line: { op: 'session.login', request: envelope({ password: 'not stored' }) }, answer: { command_id: 'x' }, events: [] },
]
const SAVE = [
  { line: { op: 'config.save_draft', request: envelope({ values: { 'backups.keep': 15 } }) }, answer: { draft_hash: 'h', command_id: 'x' }, events: [] },
  { line: { op: 'config.apply', request: envelope({ draft_hash: 'h', reauth: null }) }, answer: { command_id: 'x' }, events: [event('delta', 1, { state: 'APPLIED', command_id: 'x', version: 2, applied_ts_ns: 1, waiting: [] })] },
]

const openSystem = async (page: Page) => {
  await signIn(page)
  await page.goto('/#config')
  await page.getByRole('navigation', { name: 'Settings sections' }).getByRole('button', { name: /System & profile/ }).click()
  await page.getByRole('button', { name: /^Advanced/ }).click()
}
const save = async (page: Page, value: string) => {
  await page.getByLabel('Backups kept').fill(value)
  await page.getByRole('button', { name: /^Review & save/ }).click()
  await page.getByRole('dialog', { name: 'Review & save' }).getByRole('button', { name: 'Save and apply' }).click()
}

test('a page inside the app reads, saves and hears the outcome from the replay', async ({ page, engine }) => {
  await engine.play({ exchanges: withPages([version, ...SIGN_IN, subscribe, section(14, 1), ...SAVE, section(15, 2)]) })
  await openSystem(page)
  await expect(page.getByText('The engine holds 14.')).toBeVisible()
  await save(page, '15')
  await expect(page.getByText('The engine holds 15.')).toBeVisible()
})

// The four tests below run on the engine's own recordings in `tests/fixtures`.
const applied = (page: Page, sent: number, version: number) => page.getByText(`Backups kept: ${String(sent)} was saved by the engine (its version ${String(version)}).`)

for (const late of [false, true]) test(`config-apply: each save is shown as applied, with the version and value the engine gave, messages after the answer: ${String(late)}`, async ({ page, engine }) => {
  await engine.play('config-apply', { late })
  await openSystem(page)
  await expect(page.getByText('The engine holds 14.')).toBeVisible()
  await save(page, '15')
  await expect(applied(page, 15, 2)).toBeVisible()
  await expect(page.getByText('The engine holds 15.')).toBeVisible()
  await save(page, '16')
  await expect(applied(page, 16, 3)).toBeVisible()
  await expect(page.getByText('The engine holds 16.')).toBeVisible()
})

// The first APPLIED is lost on the way. The second one's `seq` shows the gap, and the engine's
// snapshot answers the one resync. Neither save was heard as applied, so neither is called saved.
test('config-apply with a lost change: one resync, and nothing is called saved', async ({ page, engine }) => {
  test.setTimeout(90_000)
  const replay = await engine.play('config-apply', { loseChange: 1 })
  const sent: string[] = []
  const call = replay.call.bind(replay)
  replay.call = (command, request) => { sent.push(command); return call(command, request) }
  await openSystem(page)
  await save(page, '15')
  const unconfirmed = (value: number) => page.getByText(`Backups kept: it is not known whether ${String(value)} was saved. The engine’s value now: ${String(value)}.`)
  await expect(unconfirmed(15)).toBeVisible({ timeout: 20_000 }) // the page waits 10 s for the outcome
  expect(sent).not.toContain('resync')
  await save(page, '16')
  await expect(unconfirmed(16)).toBeVisible({ timeout: 20_000 })
  await expect(page.getByText('The engine holds 16.')).toBeVisible()
  await expect(page.getByText(/was saved by the engine/)).toHaveCount(0)
  expect(sent.filter((command) => command === 'resync')).toHaveLength(1)
})

test('config-rejected: the engine refuses 2 in words, and 14 stays in force', async ({ page, engine }) => {
  await engine.play('config-rejected')
  await openSystem(page)
  await expect(page.getByText('The engine holds 14.')).toBeVisible()
  await save(page, '2')
  await expect(page.getByText('Backups kept: 2 was refused by the engine. 2 is outside the bounds 3 to 90 (CONFIG_VALIDATION_FAILED)')).toBeVisible()
  await expect(page.getByText('The engine holds 14.')).toBeVisible()
  await expect(page.getByText(/was saved by the engine/)).toHaveCount(0)
})

// The page cannot ask for an unknown section or apply an unknown draft by itself. So the two calls
// are made in the page on the transport under its bridge (the built page does not hand out the
// bridge itself): the refusal comes back as the engine said it, and the page claims no success.
test('config-refused: a refused call gives the engine’s message and the page stays as it was', async ({ page, engine }) => {
  await engine.play('config-refused')
  await openSystem(page)
  await expect(page.getByText('The engine holds 14.')).toBeVisible()
  const refusals = await page.evaluate(async () => {
    const tauri = (window as unknown as { __TAURI_INTERNALS__: { invoke: (command: string, args: object) => Promise<{ message?: string }> } }).__TAURI_INTERNALS__
    const section = await tauri.invoke('config_section', { request: { section: 'No such section' } })
    const apply = await tauri.invoke('config_apply', { request: { command_id: 'x', idempotency_key: 'x', body: { draft_hash: 'none' } } })
    return [section.message, apply.message]
  })
  const text = (kind: string) => `Intellect cannot use this ${kind}: it is not there, or something newer has replaced it. The request changed nothing. Open the page again and repeat the step`
  expect(refusals).toEqual([text('section'), text('draft')])
  await expect(page.getByText('The engine holds 14.')).toBeVisible()
  await expect(page.getByText(/was saved by the engine/)).toHaveCount(0)
})

// Expected to fail: the fixture itself must fail a test that leaves such a call behind.
test.fail('a test with a call that was not recorded fails at its end', async ({ page, engine }) => {
  const replay = await engine.play({ exchanges: withPages([version, ...SIGN_IN, subscribe]) })
  await openSystem(page)
  await expect.poll(() => replay.misses.length).toBeGreaterThan(0)
})

test('a call that was not recorded is shown, and is written down for the test', async ({ page, engine }) => {
  const replay = await engine.play({ exchanges: withPages([version, ...SIGN_IN, subscribe]) })
  await openSystem(page)
  await expect(page.getByText(/The engine’s value is not known\..*No recording for config_section/)).toBeVisible()
  expect(replay.misses.every((miss) => miss.startsWith('config_section'))).toBe(true)
  expect(replay.misses.length).toBeGreaterThan(0)
  replay.misses.length = 0 // expected here; anywhere else they fail the test at its end
})
