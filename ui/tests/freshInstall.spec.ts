// A fresh install with no broker, on the engine's own recording `fresh-install` (scenario 103 up to the
// Dashboard, T-UI-060, 28 F1a): every page that M1 has moved says what is not set up and links to its
// next step, and no broker that was never linked is shown as a fault.
import { expect, type Page } from '@playwright/test'
import { test } from './replay/engine'
import { studio } from './studioRecorded'
const PASSWORD = 'a password of this test'
const pages = (page: Page) => page.getByRole('navigation', { name: 'Pages' })
const go = (page: Page, name: string) => pages(page).getByRole('button', { name, exact: true }).click()
const step = (page: Page) => page.getByRole('note', { name: 'Not set up yet' })
/** The pages of 28 F1a whose next step is the sample day, by their name in the sidebar and their heading. */
const SAMPLE_DAY = [
  ['Dashboard', 'Dashboard'], ['Options', 'Options Intelligence'], ['Trade Story', /Trade Story/], ['Portfolio', 'Portfolio & Risk'],
  ['Positions', /Positions Dashboard/], ['Analytics', /Analytics/], ['Manual', 'Manual Orders'],
] as const
/** A broker named together with a word of a fault. "not linked" is a fact and none of these. */
const BROKER_FAULT = /(IBKR|Interactive Brokers|Tastytrade)[^\n]{0,40}(offline|down|disconnected|not connected|fault|error|failed)/i
async function firstRun(page: Page): Promise<void> {
  await page.goto('/')
  await page.getByLabel('New password', { exact: true }).fill(PASSWORD)
  await page.getByLabel('Type it again', { exact: true }).fill(PASSWORD)
  await page.getByRole('button', { name: 'Create Password' }).click()
  await page.getByRole('button', { name: 'I have written it down' }).click()
  await page.getByRole('button', { name: 'Go to the Dashboard' }).click()
  await expect(pages(page)).toBeVisible()
}
test('a fresh install: each page says that nothing is set up and links to the sample day, and no broker is a fault', async ({ page, engine }) => {
  await engine.play('fresh-install')
  await firstRun(page)
  for (const [name, heading] of SAMPLE_DAY) {
    await go(page, name)
    await expect(page.getByRole('heading', { level: 1, name: heading })).toBeVisible()
    await expect(step(page), name).toHaveText('No broker is linked and no day is being played, so this page has nothing to show yet. Try a sample day')
    await expect(step(page).getByRole('link', { name: 'Try a sample day' })).toHaveAttribute('href', '#player')
    await expect(page.locator('main').getByText('Broker Offline')).toHaveCount(0)
    expect(await page.locator('main').innerText(), name).not.toMatch(BROKER_FAULT)
  }
  // The broker chips and cards say the fact.
  await go(page, 'Portfolio')
  await expect(page.getByText('No broker linked', { exact: true })).toBeVisible()
  await expect(page.getByRole('region', { name: 'IBKR, not linked' })).toContainText('not linked')
  await expect(page.getByRole('region', { name: 'Tastytrade, not linked' })).toContainText('not linked')
  await go(page, 'Positions')
  await expect(page.getByText('No broker linked', { exact: true })).toBeVisible()
  // The owner has left the list, so the first run has ended: with no paper account the manual route is the simulator (25 §2).
  await go(page, 'Manual')
  await expect(page.getByText('Simulator', { exact: true })).toBeVisible()
  await expect(page.getByText('There is no account of the simulator now: load a sample session.')).toBeVisible()
  // The link leads to the sample day, which can be loaded from there.
  await step(page).getByRole('link', { name: 'Try a sample day' }).click()
  await expect(page.getByRole('heading', { level: 1, name: 'Sample day' })).toBeVisible()
  await expect(page.getByLabel('Starting capital in US dollars')).toHaveValue('')
  await expect(step(page)).toHaveCount(0)
})
test('a fresh install: the Studio names its own next step, and Config, Wealth and Spreads have no line of the sample day', async ({ page, engine }) => {
  await engine.play('fresh-install')
  await firstRun(page)
  await page.goto('/#config?section=studio')
  await expect(studio(page).getByRole('list')).toContainText('No scanners yet. Press + New scanner to make your first one, blank or from a template.')
  await expect(studio(page).getByRole('button', { name: '+ New scanner' })).toBeEnabled()
  await expect(step(page)).toHaveCount(0)
  for (const name of ['Wealth', 'Spreads']) {
    await go(page, name)
    await expect(pages(page).getByRole('button', { name, exact: true })).toHaveAttribute('aria-current', 'page')
    await expect(step(page), name).toHaveCount(0)
  }
})
