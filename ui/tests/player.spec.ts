// The session player on the engine's own recordings (M1-72, A13): a day is loaded, stepped, played,
// paused and left. The new process that a LOAD starts is a reload of the page here.
import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { expect, type Page } from '@playwright/test'
import { test } from './replay/engine'

const PASSWORD = 'a password of this test'
const AXE = fileURLToPath(new URL('../node_modules/axe-core/axe.min.js', import.meta.url))

const recorded = (name: string) => (JSON.parse(readFileSync(new URL(`fixtures/${name}.json`, import.meta.url), 'utf8')) as { exchanges: unknown[] }).exchanges
/** The process that is loaded from and the one that plays. */
const whole = { exchanges: [...recorded('player-load'), ...recorded('player-day')] }

const signIn = async (page: Page) => {
  await page.getByLabel('Password', { exact: true }).fill(PASSWORD)
  await page.getByRole('button', { name: 'Sign In' }).click()
  await expect(page.getByRole('navigation', { name: 'Pages' })).toBeVisible()
}
const banner = (page: Page) => page.getByRole('region', { name: 'Loaded day' })
const drawer = (page: Page) => page.getByRole('dialog', { name: 'Play and events · SYNTHETIC (invented)' })
const inDrawer = (page: Page, name: string) => drawer(page).getByRole('button', { name, exact: true })

/** What `axe-core` finds that is serious. */
async function serious(page: Page) {
  await page.addScriptTag({ path: AXE })
  return page.evaluate(async () => {
    interface Axe { run: () => Promise<{ violations: { id: string; impact: string; nodes: { html: string }[] }[] }> }
    const { violations } = await (window as unknown as { axe: Axe }).axe.run()
    return violations.filter((one) => one.impact === 'serious' || one.impact === 'critical').map((one) => `${one.id} ${one.nodes.map((n) => n.html).join()}`)
  })
}

test('loads the sample day, steps, reads the events of that step, plays, pauses and leaves', async ({ page, engine }) => {
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  await engine.play(whole)
  await page.goto('/')
  await signIn(page)

  await page.getByRole('link', { name: 'Try a sample day' }).click()
  const capital = page.getByLabel('Starting capital in US dollars')
  const load = page.getByRole('button', { name: 'Load the day' })
  await expect(capital).toHaveValue('')
  await expect(load).toBeDisabled()
  await capital.fill('25.000')
  await load.click()
  await expect(page.getByRole('alert')).toHaveText('Check the amount: digits only, above zero.') // the page sends nothing
  await capital.fill('9'.repeat(40))
  await load.click()
  await expect(page.getByRole('alert')).toContainText('Intellect could not read a part of this request')
  await capital.fill('25000')
  await load.click()
  await expect(page.getByText('Intellect is closing and starting again.')).toBeVisible()
  await expect(banner(page)).toHaveCount(0)

  await page.reload() // the new process
  await expect(banner(page)).toContainText('SYNTHETIC (invented) Sample day is loaded.') // at the sign-in card already
  await signIn(page)
  await expect(banner(page)).toContainText('SYNTHETIC (invented) Sample day, March 10, 2027 · 09:29:00 ET · Standing still')
  await expect(page.getByRole('link', { name: 'Try a sample day' })).toHaveCount(0)
  await banner(page).getByRole('link', { name: 'Sample day page' }).click()
  await expect(page.getByText('$25,000.00')).toBeVisible()

  await banner(page).getByRole('button', { name: 'Play and events' }).click()
  await inDrawer(page, 'Step').click()
  await expect(drawer(page)).toContainText('No record of this step has come.')
  await expect(drawer(page)).toContainText('09:29:01 ET · Standing still')

  await inDrawer(page, 'Play').click()
  await expect(drawer(page)).toContainText('· Playing')
  await expect(inDrawer(page, 'Step')).toBeDisabled()
  await inDrawer(page, 'Pause').click()
  await expect(inDrawer(page, 'Play')).toBeEnabled()
  await inDrawer(page, 'Play').click()
  await expect(drawer(page)).toContainText('· Playing')
  await inDrawer(page, 'Pause').click() // the day has run out meanwhile
  await expect(drawer(page)).toContainText('16:01:21 ET · The day is over')
  await expect(drawer(page)).toContainText('Close this panel, then press Leave')
  await expect(inDrawer(page, 'Play')).toHaveCount(0)
  await expect(inDrawer(page, 'Step')).toHaveCount(0)
  const events = drawer(page).getByRole('list', { name: 'The last 150 events' })
  await expect(events).toContainText('16:01:15.000 ET')
  await expect(events).toContainText('instrument SPX · provider synthetic · from LIVE · to STALE')
  expect(await serious(page)).toEqual([])

  await drawer(page).getByRole('button', { name: 'Close' }).click()
  await banner(page).getByRole('button', { name: 'Leave' }).click()
  await expect(banner(page)).toContainText('Intellect is closing and starting again.')
  await expect(banner(page).getByRole('button', { name: 'Leave' })).toBeDisabled()
  expect(errors).toEqual([])
})

test('the banner stands on every page while a day is loaded', async ({ page, engine }) => {
  // Options, Manual and Config ask the engine for themselves, so the recording holds their answers.
  await engine.play('player-pages')
  await page.goto('/')
  await signIn(page)
  await expect(banner(page)).toBeVisible()
  for (const name of ['Options', 'Trade Story', 'Portfolio', 'Positions', 'Wealth', 'Analytics', 'Manual', 'Spreads', 'Config', 'Dashboard']) {
    const to = page.getByRole('navigation', { name: 'Pages' }).getByRole('button', { name })
    await to.click()
    await expect(to).toHaveAttribute('aria-current', 'page') // the page before it is gone
    await expect(banner(page).getByRole('button', { name: 'Leave' }), name).toBeInViewport()
  }
  // Nothing of a page lies over the banner, however far the page is scrolled.
  await page.getByRole('navigation', { name: 'Pages' }).getByRole('button', { name: 'Options' }).click()
  await expect(page.locator('main').getByText('SYNTHETIC', { exact: true }).first()).toBeVisible()
  for (const top of [150, 400, 5000]) {
    await page.evaluate((y) => { window.scrollTo(0, y) }, top)
    const free = await banner(page).getByRole('button', { name: 'Leave' }).evaluate((one) => {
      const at = one.getBoundingClientRect()
      return one.contains(document.elementFromPoint(at.x + at.width / 2, at.y + at.height / 2))
    })
    expect(free, `Leave is covered at ${String(top)}`).toBe(true)
  }
  // It stays at the top when the page under it is scrolled to its end.
  await page.setViewportSize({ width: 1280, height: 360 })
  await page.evaluate(() => { window.scrollTo(0, document.documentElement.scrollHeight) })
  expect(await page.evaluate(() => window.scrollY)).toBeGreaterThan(100)
  await expect(banner(page).getByRole('button', { name: 'Leave' })).toBeInViewport()
})

test('a loaded day is left at the sign-in card, without a password', async ({ page, engine }) => {
  await engine.play('player-locked-leave')
  await page.goto('/')
  await expect(banner(page)).toContainText('SYNTHETIC (invented) Sample day is loaded.')
  await expect(banner(page)).toBeInViewport()
  expect(await serious(page)).toEqual([])
  await banner(page).getByRole('button', { name: 'Leave' }).click()
  await expect(banner(page)).toContainText('Intellect is closing and starting again.')
  await expect(banner(page).getByRole('button', { name: 'Leave' })).toBeDisabled()
})

test('a day that was not loaded is said in the engine’s words, with where to try again', async ({ page, engine }) => {
  await engine.play('player-not-loaded')
  await page.goto('/')
  await signIn(page)
  const alert = page.getByRole('alert').filter({ hasText: 'A session can be played only while' })
  await expect(alert).toBeVisible()
  await alert.getByRole('link', { name: 'Open the sample day page to try again' }).click()
  await expect(page.getByLabel('Starting capital in US dollars')).toHaveValue('')
  await expect(banner(page)).toHaveCount(0)
})
