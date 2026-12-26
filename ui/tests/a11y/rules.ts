// The rules of the accessibility checks (REQ-UI-044, REQ-TEST-010), in one place: for the whole pages
// in `a11y.spec.ts`, and for the parts of a page that has moved only in part.
import { expect, type Page } from '@playwright/test'

interface Violation { readonly id: string; readonly impact: string; readonly nodes: readonly Found[] }
/** `pair` is the text's colour and its ground, where the finding is about the two. */
interface Found { readonly html: string; readonly summary: string; readonly pair: string }

/** Elements that a person presses though the browser does not know them as controls. */
const ROLES = ['button', 'link', 'checkbox', 'radio', 'switch', 'tab', 'menuitem', 'option', 'combobox', 'slider']
  .map((role) => `[role="${role}"]`).join()
const NATIVE = 'button, input, select, textarea, a[href]'

/**
 * What `axe-core` finds wrong that is serious or worse, in the page or in the elements `within`
 * names. `axe` is the path of its script: each spec names it, so that the dead-code check sees that
 * the dependency is used.
 */
export async function seriousViolations(page: Page, axe: string, within?: string): Promise<Violation[]> {
  await page.addScriptTag({ path: axe })
  const found = await page.evaluate(async (include) => {
    interface Node { html: string; failureSummary: string; any: { data?: { fgColor?: string; bgColor?: string } }[] }
    interface Axe { run: (context: unknown) => Promise<{ violations: { id: string; impact: string; nodes: Node[] }[] }> }
    const { violations } = await (window as unknown as { axe: Axe }).axe.run(include === null ? document : { include: [[include]] })
    const pair = (node: Node) => `${String(node.any[0]?.data?.fgColor)} on ${String(node.any[0]?.data?.bgColor)}`
    return violations.map(({ id, impact, nodes }) => ({ id, impact, nodes: nodes.map((n) => ({ html: n.html.slice(0, 120), summary: n.failureSummary, pair: pair(n) })) }))
  }, within ?? null)
  return found.filter((one) => one.impact === 'serious' || one.impact === 'critical')
}

/** Marks each control that can be seen and gives how many there are and which can be pressed. */
export const controls = async (page: Page) => {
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

/** The texts that an ancestor cuts, or that are wider than their own box and say nothing of it. */
export const cutTexts = (page: Page, within = 'body') => page.evaluate((root) => {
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
  return [...document.querySelectorAll(root)].flatMap((part) => [...part.querySelectorAll<HTMLElement>('*')])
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
}, within)
