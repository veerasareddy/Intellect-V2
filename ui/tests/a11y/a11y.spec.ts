// REQ-UI-044 and REQ-TEST-010 for the pages that have moved: every control has a name and is reached
// by the keyboard, nothing hangs over the side of the window, and the page looks as its reference
// picture shows it. `playwright.config.ts` runs these at 1440 and 1280 pixels and at the smallest
// window.
import { existsSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { expect, type Page } from '@playwright/test'
import { test } from '../replay/engine'
import { PAGES } from './pages'

const AXE = fileURLToPath(new URL('../../node_modules/axe-core/axe.min.js', import.meta.url))

interface Violation { readonly id: string; readonly impact: string; readonly nodes: readonly { readonly html: string; readonly summary: string }[] }

/** What `axe-core` finds wrong with the page as it stands. */
async function violations(page: Page): Promise<Violation[]> {
  await page.addScriptTag({ path: AXE })
  return page.evaluate(async () => {
    interface Node { html: string; failureSummary: string }
    interface Axe { run: () => Promise<{ violations: { id: string; impact: string; nodes: Node[] }[] }> }
    const { violations } = await (window as unknown as { axe: Axe }).axe.run()
    return violations.map(({ id, impact, nodes }) => ({ id, impact, nodes: nodes.map((n) => ({ html: n.html.slice(0, 120), summary: n.failureSummary })) }))
  })
}

/** Marks each control that can be seen and gives how many there are and which can be pressed. */
const controls = async (page: Page) => {
  const mark = () => page.evaluate(() => {
    const seen = [...document.querySelectorAll<HTMLElement>('button, input, select, textarea, a[href], [tabindex]')]
      .filter((one) => one.checkVisibility({ opacityProperty: true, visibilityProperty: true }))
    seen.forEach((one, index) => { one.dataset.walk = String(index) })
    // A control that is left out of the Tab order is the fault this looks for, so it still counts.
    const usable = seen.flatMap((one, index) =>
      (one.matches(':disabled') || (one.tabIndex < 0 && !one.matches('button, input, select, textarea, a[href]')) ? [] : [String(index)]))
    return { count: seen.length, usable }
  })
  // A page that is still fading in shows nothing yet.
  await expect.poll(async () => (await mark()).usable.length).toBeGreaterThan(0)
  return mark()
}

/** Waits until the page and the card have faded in and the fonts are there. */
async function settled(page: Page) {
  await controls(page)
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
    })

    test('has no serious finding of axe', async ({ page }) => {
      // So that colours are the ones a person reads.
      await settled(page)
      const serious = (await violations(page)).filter((one) => one.impact === 'serious' || one.impact === 'critical')
      const waits = moved.waits ?? []
      expect(serious.filter((one) => !waits.includes(one.id))).toEqual([])
      expect(serious.map((one) => one.id)).toEqual(waits)
    })

    // Fonts differ between the systems, so the reference pictures are those of Linux, made by GitHub.
    test('looks as its reference picture', async ({ page }, info) => {
      test.skip(process.platform !== 'linux', 'the reference pictures are made on Linux')
      const name = `${moved.name}.png`
      const still = { animations: 'disabled' } as const
      await settled(page)
      await page.addStyleTag({ path: fileURLToPath(new URL('still.css', import.meta.url)) })
      if (!existsSync(info.snapshotPath(name))) {
        await page.screenshot({ ...still, path: info.outputPath(name) })
        test.skip(true, 'no reference picture yet: the one made here is in test-results')
      }
      await expect(page).toHaveScreenshot(name, still)
    })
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
