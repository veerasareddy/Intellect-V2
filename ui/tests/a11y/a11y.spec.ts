// REQ-UI-044 and REQ-TEST-010 for the pages that have moved: every control has a name and is reached
// by the keyboard, nothing hangs over the side of the window, and the page looks as its reference
// picture shows it. `playwright.config.ts` runs these at 1440 and 1280 pixels and at the smallest
// window.
import { fileURLToPath } from 'node:url'
import { expect, type Page } from '@playwright/test'
import { test } from '../replay/engine'
import { PAGES } from './pages'

const AXE = fileURLToPath(new URL('../../node_modules/axe-core/axe.min.js', import.meta.url))

interface Violation { readonly id: string; readonly impact: string; readonly nodes: readonly Found[] }
/** `pair` is the text's colour and its ground, where the finding is about the two. */
interface Found { readonly html: string; readonly summary: string; readonly pair: string }

/** Elements that a person presses though the browser does not know them as controls. */
const ROLES = ['button', 'link', 'checkbox', 'radio', 'switch', 'tab', 'menuitem', 'option', 'combobox', 'slider']
  .map((role) => `[role="${role}"]`).join()
const NATIVE = 'button, input, select, textarea, a[href]'

/** What `axe-core` finds wrong with the page as it stands. */
async function violations(page: Page): Promise<Violation[]> {
  await page.addScriptTag({ path: AXE })
  return page.evaluate(async () => {
    interface Node { html: string; failureSummary: string; any: { data?: { fgColor?: string; bgColor?: string } }[] }
    interface Axe { run: () => Promise<{ violations: { id: string; impact: string; nodes: Node[] }[] }> }
    const { violations } = await (window as unknown as { axe: Axe }).axe.run()
    const pair = (node: Node) => `${String(node.any[0]?.data?.fgColor)} on ${String(node.any[0]?.data?.bgColor)}`
    return violations.map(({ id, impact, nodes }) => ({ id, impact, nodes: nodes.map((n) => ({ html: n.html.slice(0, 120), summary: n.failureSummary, pair: pair(n) })) }))
  })
}

/** Marks each control that can be seen and gives how many there are and which can be pressed. */
const controls = async (page: Page) => {
  const mark = () => page.evaluate(({ native, roles }) => {
    const seen = [...document.querySelectorAll<HTMLElement>(`${native}, [tabindex], ${roles}`)]
      .filter((one) => one.checkVisibility({ opacityProperty: true, visibilityProperty: true }))
    seen.forEach((one, index) => { one.dataset.walk = String(index) })
    // A control that is left out of the Tab order is the fault this looks for, so it still counts.
    const usable = seen.flatMap((one, index) =>
      (one.matches(':disabled') || (one.tabIndex < 0 && !one.matches(`${native}, ${roles}`)) ? [] : [String(index)]))
    return { count: seen.length, usable }
  }, { native: NATIVE, roles: ROLES })
  // A page that is still fading in shows nothing yet.
  await expect.poll(async () => (await mark()).usable.length).toBeGreaterThan(0)
  return mark()
}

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

/** The texts that an ancestor cuts, or that are wider than their own box and say nothing of it. */
const cutTexts = (page: Page) => page.evaluate(() => {
  const cuts = (value: string) => value === 'hidden' || value === 'clip'
  const scrolls = (value: string) => value === 'auto' || value === 'scroll'
  const cutBy = (one: HTMLElement, box: DOMRect) => {
    // A box that scrolls brings its content back, so what lies above it cannot cut that side.
    let across = true
    let down = true
    for (let above = one.parentElement; above; above = above.parentElement) {
      const style = getComputedStyle(above)
      const edge = above.getBoundingClientRect()
      if (across && cuts(style.overflowX) && (box.left < edge.left - 1 || box.right > edge.right + 1)) return true
      if (down && cuts(style.overflowY) && (box.top < edge.top - 1 || box.bottom > edge.bottom + 1)) return true
      across &&= !scrolls(style.overflowX)
      down &&= !scrolls(style.overflowY)
    }
    return false
  }
  return [...document.querySelectorAll<HTMLElement>('body *')]
    .filter((one) => [...one.childNodes].some((node) => node.nodeType === Node.TEXT_NODE && node.textContent?.trim() !== ''))
    // What is hidden from a reader is ornament, and may run off the edge.
    .filter((one) => !one.closest('[aria-hidden="true"]') && one.checkVisibility({ opacityProperty: true, visibilityProperty: true }))
    .filter((one) => {
      const box = one.getBoundingClientRect()
      const style = getComputedStyle(one)
      const own = cuts(style.overflowX) && style.textOverflow !== 'ellipsis' && one.scrollWidth > one.clientWidth + 1
      return box.width > 1 && (own || cutBy(one, box))
    })
    .map((one) => one.outerHTML.slice(0, 120))
})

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
      const serious = (await violations(page)).filter((one) => one.impact === 'serious' || one.impact === 'critical')
      const faint = (moved.faint ?? []).map(([text, ground]) => `${text} on ${ground}`)
      const found = serious.flatMap((one) => (one.id === 'color-contrast' ? one.nodes : []))
      expect(serious.filter((one) => one.id !== 'color-contrast')).toEqual([])
      expect(found.filter((node) => !faint.includes(node.pair))).toEqual([])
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
