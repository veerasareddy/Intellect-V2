// REQ-UI-044 and REQ-TEST-010 for the half of the Manual page that has moved to the engine: the tabs
// with the fill state of the history, the VIX ring, the chart and the chain, and the large chart of a
// strike. The whole page joins `a11y/pages.ts` with M1-80, which moves the ticket and the positions.
import { fileURLToPath } from 'node:url'
import { expect, type Page } from '@playwright/test'
import { controls, cutTexts, seriousViolations } from './a11y/rules'
import { signIn } from './helpers'
import { test } from './replay/engine'

const AXE = fileURLToPath(new URL('../node_modules/axe-core/axe.min.js', import.meta.url))
const MOVED = '[data-moved]'
/**
 * The greys of the chart's own look on the dark ground of the large chart, 3.9 to 1 and 2.6 to 1: the
 * toolbar, the figures of Moxy, and the line of the zone. They are the screen's own and stay; a test
 * says when one is gone.
 */
const FAINT = ['#64748b on #0a1120', '#475569 on #0a1120']

/** Marks the parts that M1-79 moved, so that the checks look at them alone. */
const markMoved = (page: Page): Promise<number> => page.evaluate(() => {
  const under = (heading: RegExp) => [...document.querySelectorAll('h2')].find((h) => heading.test(h.textContent))?.closest('section')
  const parts = [under(/^Chart$/), under(/option chain$/), document.querySelector('[role="tablist"][aria-label="Instruments"]'), document.querySelector('[role="img"][aria-label^="VIX "]'), document.querySelector('dialog[open], [role="dialog"]')]
  return parts.filter((part) => part && (part.setAttribute('data-moved', ''), true)).length
})

/** What hangs over the side of the window, among the controls of the parts. */
const overTheSide = (page: Page): Promise<string[]> => page.evaluate((moved) => [...document.querySelectorAll(moved)]
  .flatMap((part) => [part, ...part.querySelectorAll('button, input, select, output')])
  .filter((one) => { const box = one.getBoundingClientRect(); return box.width > 0 && (box.left < 0 || box.right > window.innerWidth) })
  .map((one) => one.outerHTML.slice(0, 120)), MOVED)

/** The controls inside the parts that Tab never reaches. While a dialog is open, its own alone can be. */
async function unreached(page: Page): Promise<string[]> {
  const { count, usable } = await controls(page)
  const inside = await page.evaluate((moved) => {
    const part = document.querySelector('dialog[open], [role="dialog"]') === null ? moved : 'dialog[open], [role="dialog"]'
    return [...document.querySelectorAll<HTMLElement>('[data-walk]')].filter((one) => one.closest(part)).map((one) => one.dataset.walk ?? '')
  }, MOVED)
  const wanted = usable.filter((index) => inside.includes(index))
  expect(wanted.length).toBeGreaterThan(0)
  const reached = new Set<string>()
  for (let press = 0; press < count * 2 + 5 && wanted.some((index) => !reached.has(index)); press += 1) {
    await page.keyboard.press('Tab')
    reached.add(await page.evaluate(() => (document.activeElement as HTMLElement | null)?.dataset.walk ?? ''))
  }
  return wanted.filter((index) => !reached.has(index))
}

async function check(page: Page, parts: number, faint: readonly string[] = []): Promise<void> {
  await page.evaluate(async () => {
    await document.fonts.ready
    await Promise.all(document.getAnimations().filter((a) => a.effect?.getTiming().iterations !== Infinity).map((a) => a.finished))
  })
  expect(await markMoved(page)).toBe(parts)
  const serious = await seriousViolations(page, AXE, MOVED)
  const found = serious.flatMap((one) => (one.id === 'color-contrast' ? one.nodes : []))
  expect(serious.filter((one) => one.id !== 'color-contrast')).toEqual([])
  expect(found.filter((node) => !faint.includes(node.pair))).toEqual([])
  expect(faint.filter((pair) => !found.some((node) => node.pair === pair)), 'no longer found').toEqual([])
  expect(await overTheSide(page)).toEqual([])
  expect(await cutTexts(page, MOVED)).toEqual([])
  expect(await unreached(page)).toEqual([])
}

for (const [width, height] of [[1440, 900], [1280, 800]] as const) {
  test.describe(`at ${String(width)} pixels`, () => {
    test.use({ viewport: { width, height } })
    test.beforeEach(async ({ page, engine }) => {
      await engine.play('sample-day-afternoon')
      await signIn(page)
      await page.getByRole('navigation', { name: 'Pages' }).getByRole('button', { name: 'Manual' }).click()
      await expect(page.getByRole('grid', { name: 'SPX option chain' })).toBeVisible()
      await expect(page.getByRole('img', { name: 'Candles, 209 bars' })).toBeVisible()
      await expect(page.getByRole('img', { name: /^VIX 15\.51/ })).toBeVisible()
    })

    test('the tabs, the VIX, the chart and the chain meet the rules of the pages that have moved', async ({ page }) => {
      await check(page, 4)
    })

    test('so does the large chart of a strike', async ({ page }) => {
      await page.getByRole('button', { name: 'Open the chart of SPX 5990 Call' }).click()
      await expect(page.getByRole('dialog', { name: 'Strike chart' }).getByRole('img', { name: 'Candles, 104 bars' })).toBeVisible()
      await check(page, 5, FAINT)
    })
  })
}
