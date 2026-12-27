// REQ-UI-044 and REQ-TEST-010 for the pages that have moved: every control has a name and is reached
// by the keyboard, nothing hangs over the side of the window, and the page looks as its reference
// picture shows it. `playwright.config.ts` runs these at 1440 and 1280 pixels and at the smallest
// window.
import { fileURLToPath } from 'node:url'
import { expect, type Page } from '@playwright/test'
import { test } from '../replay/engine'
import { PAGES, STARTS } from './pages'
import { controls, cutTexts, seriousViolations } from './rules'

const AXE = fileURLToPath(new URL('../../node_modules/axe-core/axe.min.js', import.meta.url))

/** Waits until the page and the card have faded in and the fonts are there. */
async function settled(page: Page) {
  await controls(page)
  // The mouse still lies where it clicked last, and what lies under it has another colour.
  await page.mouse.move(0, 0)
  await page.evaluate(async () => {
    await document.fonts.ready
    await Promise.all(document.getAnimations().filter((a) => a.effect?.getTiming().iterations !== Infinity).map((a) => a.finished))
  })
}

for (const moved of PAGES) {
  test.describe(moved.name, () => {
    test.beforeEach(async ({ page, engine }) => {
      await page.clock.setFixedTime(new Date('2026-01-05T15:00:00Z'))
      await moved.open(page, engine)
    })

    test('every control has a name', async ({ page }) => {
      const { count } = await controls(page)
      for (let index = 0; index < count; index += 1) {
        const one = page.locator(`[data-walk="${String(index)}"]`)
        await expect(one, await one.evaluate((node) => node.outerHTML.slice(0, 120))).toHaveAccessibleName(/\S/)
      }
    })

    test('the keyboard reaches every control', async ({ page }) => {
      const { count, usable } = await controls(page)
      const reached = new Set<string>()
      for (let press = 0; press < count * 2 + 5; press += 1) {
        await page.keyboard.press('Tab')
        reached.add(await page.evaluate(() => (document.activeElement as HTMLElement | null)?.dataset.walk ?? ''))
      }
      expect(usable.filter((index) => !reached.has(index))).toEqual([])
    })

    test('nothing hangs over the side of the window', async ({ page }) => {
      await settled(page)
      const over = await page.evaluate(() => [...document.querySelectorAll<HTMLElement>('button, input, select, textarea, a[href], output')]
        .filter((one) => {
          const box = one.getBoundingClientRect()
          return box.width > 0 && (box.left < 0 || box.right > window.innerWidth)
        })
        .map((one) => one.outerHTML.slice(0, 120)))
      expect(over).toEqual([])
      expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true)
      expect(await cutTexts(page)).toEqual([])
    })

    test('has no serious finding of axe', async ({ page }) => {
      // So that colours are the ones a person reads.
      await settled(page)
      const serious = await seriousViolations(page, AXE)
      const named = (pairs: typeof moved.faint = []) => pairs.map(([text, ground]) => `${text} on ${ground}`)
      const faint = named(moved.faint)
      const allowed = [...faint, ...named(moved.faintAtSomeSizes)]
      const found = serious.flatMap((one) => (one.id === 'color-contrast' ? one.nodes : []))
      expect(serious.filter((one) => one.id !== 'color-contrast')).toEqual([])
      expect(found.filter((node) => !allowed.includes(node.pair))).toEqual([])
      expect(faint.filter((pair) => !found.some((node) => node.pair === pair)), 'no longer found').toEqual([])
    })

    // Fonts differ between the systems, so the reference pictures are those of Linux, made by GitHub. A page
    // without one fails there, and its picture is in the run's artifact: look at it, then commit it.
    test('looks as its reference picture', async ({ page }) => {
      test.skip(process.platform !== 'linux', 'the reference pictures are made on Linux')
      const name = `${moved.name}.png`
      const still = { animations: 'disabled' } as const
      await settled(page)
      await page.addStyleTag({ path: fileURLToPath(new URL('still.css', import.meta.url)) })
      // How far a click has scrolled the page depends on its timing.
      await moved.pictured?.(page).evaluate((one) => { one.scrollIntoView({ block: 'center', behavior: 'instant' }) })
      await expect(page).toHaveScreenshot(name, still)
    })
  })
}

// The start screens hold nothing to press and have no reference picture: what there is to check is
// what a person reads there.
for (const start of STARTS) {
  test(`the start screen ${start.name} has no serious finding of axe`, async ({ page, engine }) => {
    await engine.play({ exchanges: start.exchanges })
    await page.goto('/')
    await expect(page.getByText(start.shows)).toBeVisible()
    await page.evaluate(() => document.fonts.ready)
    expect(await seriousViolations(page, AXE)).toEqual([])
  })
}

test('the sign-in card is used with the keyboard alone', async ({ page, engine }) => {
  await engine.play('config-apply')
  await page.goto('/')
  await expect(page.getByLabel('Password', { exact: true })).toBeFocused()
  await page.keyboard.type('a password of this test')
  await page.keyboard.press('Enter')
  await expect(page.getByRole('navigation', { name: 'Pages' })).toBeVisible()
})
