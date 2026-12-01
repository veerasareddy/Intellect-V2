import { expect, test } from '@playwright/test'
import { PAGES } from '../src/app/route'
import { signIn } from './helpers'

// REQ-UI-005: while the data is simulated, this exact notice is permanent on every screen.
const NOTICE = 'SIMULATED DATA — NO LIVE TRADING / NO MESSAGES SENT'

test.describe('simulated-data notice', () => {
  test('is shown on the login page', async ({ page }) => {
    await page.goto('/')
    await expect(page.getByRole('note', { name: 'Simulated data notice' })).toHaveText(NOTICE)
  })

  test('is shown on every page after sign-in, and after a reload', async ({ page }) => {
    await signIn(page)
    const notice = page.getByRole('note', { name: 'Simulated data notice' })
    for (const { key } of PAGES) {
      await page.goto(`/#${key}`)
      await expect(notice).toHaveText(NOTICE)
    }
    await page.reload()
    await expect(notice).toHaveText(NOTICE)
  })

  test('cannot be dismissed, and stays after switching the dry-run mode', async ({ page }) => {
    await signIn(page)
    const notice = page.getByRole('note', { name: 'Simulated data notice' })
    await expect(notice.getByRole('button')).toHaveCount(0)
    await page.getByRole('button', { name: /Enable Dry Run/ }).click()
    await expect(page.getByText(/DRY RUN ACTIVE/)).toBeVisible()
    await expect(notice).toBeVisible()
  })

  test('never offers or announces real orders on mock data', async ({ page }) => {
    await signIn(page)
    await expect(page.getByText('LIVE — REAL ORDERS', { exact: false })).toHaveCount(0)
    await expect(page.getByRole('button', { name: /Go Live/ })).toHaveCount(0)
    await expect(page.getByText(/SIMULATED LIVE — NO REAL ORDERS/)).toBeVisible()
    await page.getByRole('button', { name: /Enable Dry Run/ }).click()
    await expect(page.getByRole('button', { name: /Simulate Live Mode/ })).toBeVisible()
  })

  test('does not cover the sidebar, the header or the control bar', async ({ page }) => {
    await signIn(page)
    const banner = await page.getByRole('note', { name: 'Simulated data notice' }).boundingBox()
    const sidebar = await page.getByRole('navigation', { name: 'Pages' }).boundingBox()
    const controls = await page.getByRole('button', { name: 'Restart system' }).boundingBox()
    expect(banner).not.toBeNull()
    const bottom = (banner?.y ?? 0) + (banner?.height ?? 0)
    expect(sidebar?.y ?? 0).toBeGreaterThanOrEqual(bottom - 1)
    expect(controls?.y ?? 0).toBeGreaterThanOrEqual(bottom)
  })
})
