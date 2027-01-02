// The alert bell, the standing CRITICAL alert, the inbox, and a Quit that the shell asks for (T-UI-061,
// T-API-008; the page's side of scenarios 99 and 112). The exchanges written here are TEST MESSAGES:
// what the engine's topics say and how it answers.
import { expect, type Page } from '@playwright/test'
import { CONTRACT_VERSION } from '../src/contract/version'
import { test } from './replay/engine'
import { followed, message, NORMAL, PAPER } from './replay/withBar'
import { withPages } from './replay/withPages'
const bar = (page: Page) => page.getByRole('region', { name: 'Top bar' })
const ID = { command_id: 'recorded-id', idempotency_key: 'recorded-key' }
const command = (op: string, body: object, answer: object, events: object[] = []) => ({ line: { op, request: { ...ID, body } }, answer, events })
const accepted = { command_id: 'recorded-id' }
const GAP = {
  alert_id: '01JD0000000000000000000001', key: 'risk.protection.coverage_gap.v1', severity: 'CRITICAL', text: 'A position has no cover.',
  scope: { kind: 'trade', id: 't1' }, first: '2027-03-10T10:31:05-05:00', last: '2027-03-10T10:34:05-05:00', times: 4, closed: null, acknowledged: null, waits_for_owner: true,
}
const DONE = { ...GAP, alert_id: '01JD0000000000000000000002', severity: 'INFO', text: 'The order filled.', times: 1, waits_for_owner: false, acknowledged: '2027-03-10T11:00:00-05:00' }
const LIST = {
  token: 'st_1', in_session_window: true, state_known: true, venues_not_ready: [], halt: null, fees_not_final: 0, orders: [],
  positions: [{ position: 'ibkr:paper:DU***567:SPXW:SPX:20270310:5900:C', side: 'LONG', qty: '10', simulated: false, protection: 'AT_BROKER' }],
}
const start = (alerts: number) => [
  { line: { op: 'system.version', request: {} }, answer: { build_version: 'x', build_commit: 'x', contract_version: CONTRACT_VERSION }, events: [] },
  { line: { op: 'system.status', request: {} }, answer: { data_state: 'READY', owner: { state: 'PRESENT', earlier_install: false, setup_due: false }, alerts_waiting: alerts }, events: [] },
]
const login = command('session.login', { password: 'not stored' }, accepted)
const bars = () => [...followed('mode', PAPER), ...followed('safety', NORMAL)]
async function signIn(page: Page): Promise<void> {
  await page.goto('/')
  await page.getByLabel('Password', { exact: true }).fill('secret')
  await page.getByRole('button', { name: 'Sign In' }).click()
  await expect(bar(page)).toBeVisible()
}
const shellAsksForQuit = (page: Page) => page.evaluate(() => {
  Object.assign(window, { __intellectQuit: true })
  window.dispatchEvent(new Event('intellect-quit'))
})
test('the count stands on every page, a CRITICAL alert stands under the bar until it is acknowledged', async ({ page, engine }) => {
  const gone = { ...GAP, waits_for_owner: false, acknowledged: '2027-03-10T10:40:00-05:00' }
  const replay = await engine.play({ exchanges: withPages([
    ...start(1), login, ...bars(), ...followed('alerts', { alerts: [GAP] }),
    command('alerts.ack', { alert_id: GAP.alert_id }, accepted, [message('alerts', gone, 1, 'delta')]),
    ...bars(), ...followed('alerts', { alerts: [] }),
  ] as { line: object }[]) })
  await signIn(page)
  for (const key of ['dashboard', 'positions', 'config']) {
    await page.goto(`/#${key}`)
    await expect(bar(page).getByRole('button', { name: 'Alerts, 1 wait' })).toHaveText('1')
    await expect(page.getByRole('region', { name: 'Alerts that wait for you' })).toContainText('A position has no cover.')
  }
  await page.getByRole('button', { name: 'Acknowledge' }).click()
  await expect(page.getByRole('region', { name: 'Alerts that wait for you' })).toHaveCount(0)
  await expect(bar(page).getByRole('button', { name: 'Alerts, 0 wait' })).toHaveText('0')
  // The pages ask their own questions, which no line here answers; only the bar and the alerts are looked at.
  replay.misses.length = 0
})
test('the inbox lists what waits and the finished alerts, and says what each is', async ({ page, engine }) => {
  const replay = await engine.play({ exchanges: withPages([
    ...start(1), login, ...bars(), ...followed('alerts', { alerts: [GAP] }),
    { line: { op: 'alerts.inbox', request: { before: null } }, answer: { alerts: [GAP, DONE] }, events: [] },
  ] as { line: object }[]) })
  await signIn(page)
  await bar(page).getByRole('button', { name: 'Alerts, 1 wait' }).click()
  const inbox = page.getByRole('dialog', { name: 'Alert inbox' })
  await expect(inbox.getByRole('listitem')).toHaveCount(2)
  await expect(inbox).toContainText('4 times')
  await expect(inbox).toContainText('Waiting for you')
  await expect(inbox).toContainText('Acknowledged')
  await expect(inbox.getByRole('button', { name: 'Acknowledge' })).toHaveCount(1)
  replay.misses.length = 0
})
test('a Quit from the shell asks the engine, shows its list, and ends nothing until it is confirmed', async ({ page, engine }) => {
  const asked = { reason_code: 'STOP_NEEDS_CONFIRMATION', message: 'Something is open.', evidence: LIST }
  const replay = await engine.play({ exchanges: withPages([
    ...start(0), login, ...bars(), command('system.shutdown', {}, asked), ...bars(),
  ] as { line: object }[]) })
  await signIn(page)
  await shellAsksForQuit(page)
  const dialog = page.getByRole('dialog', { name: 'Before Intellect closes: check what is open' })
  await expect(dialog).toContainText('ibkr:paper:DU***567:SPXW:SPX:20270310:5900:C')
  await expect(dialog.getByRole('button', { name: 'Shut down anyway' })).toBeVisible()
  await dialog.getByRole('button', { name: 'Keep running' }).click()
  await expect(dialog).toHaveCount(0)
  replay.misses.length = 0
})
test('on a locked app the Login page counts the alerts and says nothing of them, and a Quit waits for the password', async ({ page, engine }) => {
  const locked = { reason_code: 'NOT_LOGGED_IN', message: 'Sign in first.', evidence: {} }
  const asked = { reason_code: 'STOP_NEEDS_CONFIRMATION', message: 'Something is open.', evidence: LIST }
  const replay = await engine.play({ exchanges: withPages([
    ...start(2), command('system.shutdown', {}, locked), login, ...bars(), command('system.shutdown', {}, asked), ...bars(),
  ] as { line: object }[]) })
  await page.goto('/')
  await expect(page.getByRole('status', { name: 'Alerts that wait' })).toHaveText('2 alerts wait for you. Sign in to read them.')
  await shellAsksForQuit(page)
  await expect(page.getByText('Intellect closes after you have signed in')).toBeVisible()
  await page.getByLabel('Password', { exact: true }).fill('secret')
  await page.getByRole('button', { name: 'Sign In' }).click()
  const dialog = page.getByRole('dialog', { name: 'Before Intellect closes: check what is open' })
  await expect(dialog).toContainText('ibkr:paper:DU***567:SPXW:SPX:20270310:5900:C')
  replay.misses.length = 0
})
