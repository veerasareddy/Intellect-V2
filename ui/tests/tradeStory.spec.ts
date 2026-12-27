import { expect, test, type Page } from '@playwright/test'
import { signIn } from './helpers'
const tabs = (page: Page) => page.getByRole('tablist', { name: 'Trade Story' })
const open = async (page: Page, tab: string): Promise<void> => { await page.goto(`/#trade-center?tab=${tab}`); await expect(page.getByRole('heading', { level: 1, name: /Trade Story/ })).toBeVisible() }

test.describe('trade story', () => {
  test('tabs switch and the address follows, so a link opens the same view', async ({ page }) => {
    await signIn(page)
    await open(page, 'story')
    await tabs(page).getByRole('tab', { name: 'Trade List' }).click()
    await expect(page).toHaveURL(/#trade-center\?tab=trades/)
    await expect(page.getByRole('heading', { level: 2, name: 'Trade List' })).toBeVisible()
    await page.goto('/#trade-center?tab=decisions')
    await expect(tabs(page).getByRole('tab', { name: 'Decisions' })).toHaveAttribute('aria-selected', 'true')
    await expect(page.getByRole('heading', { level: 2, name: 'Decisions' })).toBeVisible()
  })

  test('in a browser, where there is no engine, no tab of records shows a trade, a figure or a decision', async ({ page }) => {
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    page.on('console', (msg) => { if (msg.type() === 'error') problems.push(msg.text()) })
    await signIn(page)
    for (const tab of ['story', 'trades', 'decisions']) {
      await open(page, tab)
      await expect(page.getByRole('status').filter({ hasText: 'needs the Intellect app' })).toBeVisible()
      await expect(page.getByRole('table')).toHaveCount(0)
      await expect(page.getByText(/\$\d/)).toHaveCount(0)
    }
    expect(problems).toEqual([])
  })

  test('a link to one trade shows nothing of it in a browser, and Back returns to the Story', async ({ page }) => {
    await signIn(page)
    await page.goto('/#trade-center?tab=story&trade=S1')
    await expect(page.getByRole('status').filter({ hasText: 'needs the Intellect app' })).toBeVisible()
    await expect(page.getByRole('heading', { level: 2, name: 'The journey' })).toHaveCount(0)
    await page.getByRole('button', { name: /Back to Story/ }).click()
    await expect(page).not.toHaveURL(/trade=/)
    await expect(page.getByRole('heading', { level: 2, name: 'Story' })).toBeVisible()
  })

  test('has four tabs: the Active and Compare tabs are gone, and an old link to either opens the Story', async ({ page }) => {
    await signIn(page)
    await open(page, 'story')
    await expect(tabs(page).getByRole('tab')).toHaveText(['Story', 'Trade List', 'Decisions', 'Strike chart'])
    for (const old of ['live', 'compare']) {
      await page.goto(`/#trade-center?tab=${old}`)
      await expect(tabs(page).getByRole('tab', { name: 'Story' })).toHaveAttribute('aria-selected', 'true')
    }
  })
})
