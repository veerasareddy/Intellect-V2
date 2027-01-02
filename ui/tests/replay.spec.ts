// The provider in the page: the built UI runs its own bridge, and the replay stands where the
// desktop shell does. The exchanges here are TEST MESSAGES that check the provider in a browser;
// they are not recordings of the engine.
import { expect, type Page } from '@playwright/test'
import { CONTRACT_VERSION } from '../src/contract/version'
import { signIn } from './helpers'
import { test } from './replay/engine'
import { withPages } from './replay/withPages'

import { change, openConfig, receipt, review } from './settingsPage'
const envelope = (body: unknown) => ({ command_id: 'x', idempotency_key: 'x', body })
const event = (kind: string, seq: number, data: unknown) => ({ v: 1, topic: 'config', kind, seq, ts_ns: 1, data })
const version = { line: { op: 'system.version', request: {} }, answer: { build_version: '2', build_commit: 'c', contract_version: CONTRACT_VERSION }, events: [] }
const subscribe = { line: { op: 'subscribe', topics: ['config'] }, answer: null, events: [event('snapshot', 0, { version: 1, waiting: [] })] }
// The sign-in that stands before every page inside the app.
const SIGN_IN = [
  { line: { op: 'system.status', request: {} }, answer: { data_state: 'READY', owner: { state: 'PRESENT', earlier_install: false, setup_due: false } }, events: [] },
  { line: { op: 'session.login', request: envelope({ password: 'not stored' }) }, answer: { command_id: 'x' }, events: [] },
  { line: { op: 'system.status', request: {} }, answer: { data_state: 'READY', owner: { state: 'PRESENT', earlier_install: false, setup_due: false } }, events: [] },
]
const KEEP = 'Backups kept'
const save = async (page: Page, value: string) => {
  await review(page, KEEP, value)
  await change(page).getByRole('button', { name: 'Save and apply' }).click()
}
// The tests below run on the engine's own recordings in `tests/fixtures`.
for (const late of [false, true]) test(`config-apply: each save is shown as applied, with the version the engine gave, messages after the answer: ${String(late)}`, async ({ page, engine }) => {
  await engine.play('config-apply', { late })
  await openConfig(page, /^Updates & Backups/)
  await expect(page.getByLabel(KEEP, { exact: true })).toHaveValue('14')
  await save(page, '15')
  await expect(receipt(page)).toContainText('Saved as version 2, confirmed by the engine')
  await expect(page.getByLabel(KEEP, { exact: true })).toHaveValue('15')
  await save(page, '16')
  await expect(receipt(page)).toContainText('Saved as version 3, confirmed by the engine')
  await expect(page.getByLabel(KEEP, { exact: true })).toHaveValue('16')
})
// The first APPLIED is lost on the way. The second one's `seq` shows the gap, and the engine's
// snapshot answers the one resync. Neither save was heard as applied, so neither is called saved.
test('config-apply with a lost change: one resync, and nothing is called saved', async ({ page, engine }) => {
  test.setTimeout(90_000)
  const replay = await engine.play('config-apply', { loseChange: 1 })
  const sent: string[] = []
  const call = replay.call.bind(replay)
  replay.call = (command, request) => { sent.push(command); return call(command, request) }
  await openConfig(page, /^Updates & Backups/)
  await save(page, '15')
  const unconfirmed = change(page).getByRole('alert').filter({ hasText: 'The engine has not confirmed it' })
  await expect(unconfirmed).toBeVisible({ timeout: 20_000 }) // the page waits 10 s for the outcome
  expect(sent).not.toContain('resync')
  await change(page).getByRole('button', { name: 'Back' }).click()
  await save(page, '16')
  await expect(unconfirmed).toBeVisible({ timeout: 20_000 })
  await change(page).getByRole('button', { name: 'Back' }).click()
  await expect(page.getByLabel(KEEP, { exact: true })).toHaveValue('16')
  await expect(receipt(page)).toHaveCount(0)
  expect(sent.filter((command) => command === 'resync')).toHaveLength(1)
})
// The page cannot ask for an unknown section or apply an unknown draft by itself. So the two calls
// are made in the page on the transport under its bridge (the built page does not hand out the
// bridge itself): the refusal comes back as the engine said it, and the page claims no success.
test('config-refused: a refused call gives the engine’s message and the page stays as it was', async ({ page, engine }) => {
  await engine.play('config-refused')
  await openConfig(page, /^Updates & Backups/)
  await expect(page.getByLabel(KEEP, { exact: true })).toHaveValue('14')
  const refusals = await page.evaluate(async () => {
    const tauri = (window as unknown as { __TAURI_INTERNALS__: { invoke: (command: string, args: object) => Promise<{ message?: string }> } }).__TAURI_INTERNALS__
    const section = await tauri.invoke('config_section', { request: { section: 'No such section' } })
    const apply = await tauri.invoke('config_apply', { request: { command_id: 'x', idempotency_key: 'x', body: { draft_hash: 'none' } } })
    return [section.message, apply.message]
  })
  const text = (kind: string) => `Intellect cannot use this ${kind}: it is not there, or something newer has replaced it. The request changed nothing. Open the page again and repeat the step`
  expect(refusals).toEqual([text('section'), text('draft')])
  await expect(page.getByLabel(KEEP, { exact: true })).toHaveValue('14')
  await expect(receipt(page)).toHaveCount(0)
})
// Expected to fail: the fixture itself must fail a test that leaves such a call behind.
test.fail('a test with a call that was not recorded fails at its end', async ({ page, engine }) => {
  const replay = await engine.play({ exchanges: withPages([version, ...SIGN_IN, subscribe]) })
  await signIn(page)
  await page.goto('/#config')
  await expect.poll(() => replay.misses.length).toBeGreaterThan(0)
})
test('a call that was not recorded is shown, and is written down for the test', async ({ page, engine }) => {
  const replay = await engine.play({ exchanges: withPages([version, ...SIGN_IN, subscribe]) })
  await signIn(page)
  await page.goto('/#config')
  await expect(page.getByText(/The settings could not be read:.*No recording for config_schema/)).toBeVisible()
  expect(replay.misses.every((miss) => miss.startsWith('config_schema') || miss.startsWith('system_status'))).toBe(true)
  expect(replay.misses.length).toBeGreaterThan(0)
  replay.misses.length = 0 // expected here; anywhere else they fail the test at its end
})
