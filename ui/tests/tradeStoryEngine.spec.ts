// The Trade Story page on the engine's own recordings: a played day with a trade, and one without.
import { readFileSync } from 'node:fs'
import { expect, type Page } from '@playwright/test'
import { test } from './replay/engine'

/** The one trade of the recorded day. A new recording can give it another id. */
const recorded = readFileSync(new URL('fixtures/trade-story.json', import.meta.url), 'utf8')
const TRADE = /"trades\.get","request":\{"trade_id":"([^"]+)"/.exec(recorded)?.[1] ?? 'not recorded'

/** Signs in on a page that asks the engine nothing, then plays the day and pauses it, as it was recorded. */
const playedDay = async (page: Page) => {
  await page.goto('/#portfolio')
  await page.getByLabel('Password', { exact: true }).fill('a password of this test')
  await page.getByRole('button', { name: 'Sign In' }).click()
  const banner = page.getByRole('region', { name: 'Loaded day' })
  await banner.getByRole('button', { name: 'Play and events' }).click()
  const drawer = page.getByRole('dialog', { name: /Play and events/ })
  await drawer.getByRole('button', { name: 'Play', exact: true }).click()
  await expect(drawer).toContainText('· Playing')
  await drawer.getByRole('button', { name: 'Pause', exact: true }).click()
  await expect(drawer).toContainText('Standing still')
  await page.keyboard.press('Escape')
}
const panel = (page: Page, name: string) => page.locator('section, div').filter({ has: page.getByRole('heading', { level: 2, name }) }).last()

test('the figures of a played day count the dry run, and its trade opens with its orders, protection and receipt', async ({ page, engine }) => {
  await engine.play('trade-story')
  await playedDay(page)
  await page.goto('/#trade-center?tab=story')
  await expect(page.getByText('Book: Dry run')).toBeVisible()
  await expect(page.getByText('$116.70').first()).toBeVisible()

  await page.getByLabel('Search trades').fill(TRADE)
  await page.getByRole('button', { name: 'Search' }).click()
  await expect(page).toHaveURL(new RegExp(`trade=${TRADE}`))
  const journey = page.getByRole('list', { name: 'Trade journey' })
  // The gates that ended nothing stand folded behind their count, and open from the keyboard.
  await expect(journey.getByRole('region', { name: 'Sizing', exact: true })).toBeHidden()
  const folds = journey.locator('summary')
  await expect(folds.first()).toHaveText(/\d+ checks? (passed|not used)/)
  for (const fold of await folds.all()) {
    await fold.focus()
    await page.keyboard.press('Enter')
  }
  for (const stage of ['Scanner signal', 'Sizing', 'Trade planned', 'Entry order', 'Protection order', 'Receipt']) {
    await expect(journey.getByRole('region', { name: stage, exact: true })).toBeVisible()
  }
  await expect(journey.getByRole('region', { name: 'Entry order' })).toContainText('1 at $4.70')
  await expect(journey.getByRole('region', { name: 'Protection order' })).toContainText('5.90')
  await expect(journey.getByRole('region', { name: 'Receipt' })).toContainText('Final')
  await expect(panel(page, 'Market at the decision')).toContainText('VIX15.54')
  const steps = page.getByRole('list', { name: 'Trade steps' })
  await expect(steps.getByText(/Signal from/)).toBeVisible()
  await expect(steps.locator('time').first()).toHaveText(/^\d\d:\d\d:\d\d\.\d{3} ET$/)
  await expect(page.getByRole('table', { name: 'Changed by the engine' })).toContainText('So its size was rounded down to')
  await expect(page.getByRole('table', { name: 'Observed at the gates' })).toContainText('Sizing')
  // No id of the engine stands on the page.
  await expect(page.locator('main')).not.toContainText('SPXW:')

  await page.getByRole('button', { name: 'Study the charts' }).click()
  const study = page.getByRole('dialog', { name: /How trade/ })
  await expect(study).toContainText('fired on EMA crosses EMA')
  await page.keyboard.press('Escape')
  await expect(study).toBeHidden()
})

test('every tab, filter and story of the page can be used while the engine link is lost, and only the bar asks for the positions', async ({ page, engine }) => {
  test.slow()
  const replay = await engine.play('trade-story')
  const answers = replay.call.bind(replay)
  // The shell keeps one subscription of the window to a topic, so a second one would end the first.
  const followed = new Set<string>()
  const wrong: string[] = []
  replay.call = (command, request) => {
    const line = request as { op?: string; topics?: string[] }
    for (const topic of line.topics ?? []) {
      if (line.op === 'subscribe' && followed.has(topic)) wrong.push(topic)
      if (line.op === 'subscribe') followed.add(topic)
      else followed.delete(topic)
    }
    if (line.op?.startsWith('positions.') === true) wrong.push(line.op)
    return answers(command, request)
  }
  await playedDay(page)
  await page.goto('/#trade-center?tab=story')
  await expect(page.getByText('$116.70').first()).toBeVisible()
  await page.evaluate(() => { (window as unknown as { replaySilent: boolean }).replaySilent = true })
  await expect(page.locator('[data-link="lost"]')).toBeVisible({ timeout: 15_000 })

  // Nothing on the page sells, cancels or opens, so the lost link locks nothing of it.
  const main = page.locator('main')
  const tabs = main.getByRole('tablist', { name: 'Trade Story' })
  const isFree = async (): Promise<void> => {
    await expect(main.getByTitle('The engine link is lost.').and(main.locator('fieldset'))).toHaveCount(0)
    for (const one of await main.getByRole('group', { name: 'Filters' }).locator('input, select').all()) await expect(one).toBeEnabled()
  }
  for (const name of ['Decisions', 'Strike chart', 'Trade List', 'Story']) {
    await tabs.getByRole('tab', { name, exact: true }).click()
    await expect(tabs.getByRole('tab', { name, exact: true })).toHaveAttribute('aria-selected', 'true')
    await isFree()
  }
  await tabs.getByRole('tab', { name: 'Trade List', exact: true }).click()
  const filters = main.getByRole('group', { name: 'Filters' })
  await filters.getByLabel('Direction').selectOption('PUT')
  await expect(filters.getByLabel('Direction')).toHaveValue('PUT')
  await filters.getByRole('button', { name: '✕ Clear' }).click()
  await expect(filters.getByLabel('Direction')).toHaveValue('')

  await tabs.getByRole('tab', { name: 'Story', exact: true }).click()
  await page.getByLabel('Search trades').fill(TRADE)
  await page.getByRole('button', { name: 'Search' }).click()
  await expect(page).toHaveURL(new RegExp(`trade=${TRADE}`))
  await page.getByRole('button', { name: 'Study the charts' }).click()
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: '← Back to Story' }).click()
  await expect(page.getByLabel('Search trades')).toBeVisible()
  expect([...followed]).toEqual(expect.arrayContaining(['mode', 'positions', 'trades']))
  // The bar goes on with its topics, also the one that the page read too, when the page is left.
  await page.goto('/#positions')
  await expect.poll(() => [...followed]).not.toContain('trades')
  expect([...followed]).toEqual(expect.arrayContaining(['mode', 'positions', 'safety', 'system']))
  expect(wrong).toEqual([])
  // A filter that was not recorded has no answer, and that is no matter here.
  replay.misses.length = 0
})

test('a day without a trade shows each reason in words, and says where the market was not recorded', async ({ page, engine }) => {
  await engine.play('trade-story-no-trade')
  await playedDay(page)
  await page.goto('/#trade-center?tab=decisions')
  const log = page.getByRole('table').last()
  await expect(log).toContainText('This strike is not traded, because it did not pass the last check before an entry.')
  await expect(log).toContainText('No trade was made, because one contract can lose')
  await expect(page.locator('main')).not.toContainText(/VOG_NO_GO|SIZE_BELOW_ONE_CONTRACT|NO_TRADE|SUPPRESSED/)
  await log.getByRole('row').filter({ hasText: 'did not pass the last check' }).first().getByRole('button').first().click()
  const drawer = page.getByRole('dialog', { name: 'Decision' })
  await expect(drawer.getByRole('button', { name: 'Close' })).toBeFocused()
  await page.keyboard.press('Tab')
  await expect(drawer.getByRole('group', { name: 'Decision, contents' })).toBeFocused()
  await expect(drawer).toContainText('No record holds the market at this decision: it ended before an order was proposed.')
  await expect(drawer).toContainText('VIX—')
})
