// The bar's locks and its layout in a browser (T-UI-058, REQ-UI-007, 25 §10): what a key may do,
// what stays in sight while the page scrolls, and what stands under the banners of a played day.
// The exchanges written here are TEST MESSAGES.
import { expect, type Page } from '@playwright/test'
import { PAGES } from '../src/app/route'
import { CONTRACT_VERSION } from '../src/contract/version'
import { chain, chart, ticket } from './manualPage'
import { CALL_5990, openTicket } from './manualTicket'
import { test } from './replay/engine'
import { book, followed, NORMAL, PAPER } from './replay/withBar'
import { withPages } from './replay/withPages'
import { at, recorded, settingsRead } from './studioRecorded'

const bar = (page: Page) => page.getByRole('region', { name: 'Top bar' })
const silence = async (page: Page): Promise<void> => {
  await page.evaluate(() => { (window as unknown as { replaySilent: boolean }).replaySilent = true })
  await expect(page.locator('[data-link="lost"]')).toBeVisible({ timeout: 15_000 })
}

const ID = { command_id: 'recorded-id', idempotency_key: 'recorded-key' }
const command = (op: string, body: object, answer: object) =>
  ({ line: { op, request: { ...ID, body } }, answer, events: [] })
const starting = [
  { line: { op: 'system.version', request: {} }, answer: { build_version: 'x', build_commit: 'x', contract_version: CONTRACT_VERSION }, events: [] },
  { line: { op: 'system.status', request: {} }, answer: { data_state: 'READY', owner: { state: 'PRESENT', earlier_install: false, setup_due: false } }, events: [] },
  command('session.login', { password: 'not stored' }, { command_id: 'recorded-id' }),
]
const usual = [...followed('mode', PAPER), ...followed('safety', NORMAL)]

async function signedIn(page: Page, engine: { play: (recording: object) => Promise<{ misses: string[] }> }, extra: object[]) {
  const replay = await engine.play({ exchanges: withPages([...starting, ...extra] as { line: object }[]) })
  await page.goto('/')
  await page.getByLabel('Password', { exact: true }).fill('secret')
  await page.getByRole('button', { name: 'Sign In' }).click()
  await expect(bar(page)).toBeVisible()
  return replay
}

test('T-UI-058 with the link lost no key arms or sends an order, and the tabs still work', async ({ page, engine }) => {
  await openTicket(page, engine)
  await chain(page).getByRole('button', { name: CALL_5990 }).click()
  await ticket(page).getByRole('button', { name: '25%' }).click()
  const buy = ticket(page).locator('button[data-tone]')
  await expect(buy).toBeEnabled()
  await silence(page)
  await page.keyboard.press('b')
  await page.waitForTimeout(1000)
  for (const key of ['Enter', 'x', 'Shift+X', 'Shift+F']) await page.keyboard.press(key)
  await expect(ticket(page)).not.toContainText('ARMED')
  await expect(page.locator('dialog[open]')).toHaveCount(0)
  await expect(buy).toBeDisabled()
  const fiveMinutes = chart(page).getByRole('button', { name: '5m', exact: true })
  await fiveMinutes.click()
  await expect(fiveMinutes).toHaveAttribute('aria-pressed', 'true')
})

test('a refusal and the lost link are in sight from further down the page', async ({ page, engine }) => {
  const refused = { reason_code: 'VENUE_NOT_READY', message: 'The paper account is not linked', evidence: {} }
  const replay = await signedIn(page, engine, [...usual, at(recorded('config-apply'), 'subscribe', { topics: ['config'] }), ...settingsRead(), command('mode.set_dry_run', { environment: 'paper', enabled: false }, refused), ...usual])
  await page.goto('/#config')
  await page.getByRole('navigation', { name: 'Settings sections' }).getByRole('button', { name: /^Shields/ }).click()
  await page.getByRole('button', { name: /^Advanced/ }).click()
  await page.mouse.move(700, 600)
  // The page is short until its settings are there.
  await expect.poll(async () => {
    await page.mouse.wheel(0, 700)
    return page.evaluate(() => window.scrollY)
  }).toBeGreaterThan(100)
  await bar(page).getByRole('button', { name: 'Turn Dry Run off' }).click()
  await expect(page.getByText('The paper account is not linked')).toBeInViewport()
  await silence(page)
  await expect(page.locator('[data-link="lost"]')).toBeInViewport()
  replay.misses.length = 0
})

const open = (positions: number, working_orders: number) =>
  ({ positions: [], totals: { real: book(positions, working_orders), dry_run: book() }, unassigned: [] })
for (const [held, said] of [[open(0, 0), null], [open(2, 1), '2 positions open · 1 order working.'], [open(0, 1), '1 order working.']] as const) {
  test(`the permanent line says ${said ?? 'nothing while nothing is open'}`, async ({ page, engine }) => {
    const replay = await signedIn(page, engine, [...usual, ...followed('positions', held)])
    await expect(bar(page)).toContainText('AUTO: DRY RUN')
    await expect(page.getByText('only the resting target sell at the broker protects you')).toHaveCount(said === null ? 0 : 1)
    if (said !== null) await expect(page.getByText(said, { exact: true })).toBeVisible()
    replay.misses.length = 0
  })
}

test('on a played day the locked page’s banner and every title stand clear of what is above', async ({ page, engine }) => {
  const replay = await engine.play('player-day')
  await page.goto('/')
  const leave = page.getByRole('button', { name: 'Leave' })
  const sample = page.getByRole('note', { name: 'Simulated data notice' })
  await expect(leave).toBeVisible()
  const bottom = (await sample.boundingBox())?.height ?? 0
  expect((await leave.boundingBox())?.y).toBeGreaterThanOrEqual(bottom)
  await page.getByLabel('Password', { exact: true }).fill('a password of this test')
  await page.getByRole('button', { name: 'Sign In' }).click()
  const banner = page.getByRole('region', { name: 'Loaded day' })
  for (const { key } of PAGES) {
    await page.goto(`/#${key}`)
    const title = page.getByRole('heading', { level: 1 })
    await expect(title).toBeVisible()
    await page.evaluate(() => { window.scrollTo(0, 0) })
    const above = [await banner.boundingBox(), await bar(page).boundingBox()]
    const top = (await title.boundingBox())?.y ?? 0
    for (const box of above) expect(top, key).toBeGreaterThanOrEqual((box?.y ?? 0) + (box?.height ?? 0))
  }
  replay.misses.length = 0
})
