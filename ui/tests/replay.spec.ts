// The provider in the page: the built UI runs its own bridge, and the replay stands where the
// desktop shell does. The exchanges here are TEST MESSAGES that check the provider in a browser;
// they are not recordings of the engine. Config is the one page that reads the engine today.
import { expect, type Page } from '@playwright/test'
import { CONTRACT_VERSION } from '../src/contract/version'
import { signIn } from './helpers'
import { test } from './replay/engine'

const envelope = (body: unknown) => ({ command_id: 'x', idempotency_key: 'x', body })
const event = (kind: string, seq: number, data: unknown) => ({ v: 1, topic: 'config', kind, seq, ts_ns: 1, data })
const version = { line: { op: 'system.version', request: {} }, answer: { build_version: '2', build_commit: 'c', contract_version: CONTRACT_VERSION }, events: [] }
const subscribe = { line: { op: 'subscribe', topics: ['config'] }, answer: null, events: [event('snapshot', 0, { version: 1, waiting: [] })] }
const section = (keep: number, at: number) => ({ line: { op: 'config.section', request: { section: 'Updates & Backups' } }, answer: { version: at, values: { 'backups.keep': keep }, waiting: [] }, events: [] })
const SAVE = [
  { line: { op: 'config.save_draft', request: envelope({ values: { 'backups.keep': 15 } }) }, answer: { draft_hash: 'h', command_id: 'x' }, events: [] },
  { line: { op: 'config.apply', request: envelope({ draft_hash: 'h' }) }, answer: { command_id: 'x' }, events: [event('delta', 1, { state: 'APPLIED', version: 2, applied_ts_ns: 1, waiting: [] })] },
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
  await engine.play({ exchanges: [version, subscribe, section(14, 1), ...SAVE, section(15, 2)] })
  await openSystem(page)
  await expect(page.getByText('The engine holds 14.')).toBeVisible()
  await save(page, '15')
  await expect(page.getByText('The engine holds 15.')).toBeVisible()
})

// Expected to fail: the fixture itself must fail a test that leaves such a call behind.
test.fail('a test with a call that was not recorded fails at its end', async ({ page, engine }) => {
  const replay = await engine.play({ exchanges: [version, subscribe] })
  await openSystem(page)
  await expect.poll(() => replay.misses.length).toBeGreaterThan(0)
})

test('a call that was not recorded is shown, and is written down for the test', async ({ page, engine }) => {
  const replay = await engine.play({ exchanges: [version, subscribe] })
  await openSystem(page)
  await expect(page.getByText(/The engine’s value is not known\..*No recording for config_section/)).toBeVisible()
  expect(replay.misses.every((miss) => miss.startsWith('config_section'))).toBe(true)
  expect(replay.misses.length).toBeGreaterThan(0)
  replay.misses.length = 0 // expected here; anywhere else they fail the test at its end
})
