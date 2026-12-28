import { expect, type Page } from '@playwright/test'

/** Signs in on Portfolio, then plays the day and pauses it, as it was recorded. */
export const playedDay = async (page: Page): Promise<void> => {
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
/** The sign-in lands on the Dashboard. It is opened anew after the day was played, so that it asks what the recording holds then:
    another page is shown first, so that the Dashboard is left and not kept. */
export const dashboardAfterTheDay = async (page: Page): Promise<void> => {
  await page.goto('/#positions')
  await expect(page.getByRole('heading', { level: 1, name: /Positions Dashboard/ })).toBeVisible()
  await page.goto('/#dashboard')
  await expect(page.getByRole('heading', { level: 1, name: 'Dashboard' })).toBeVisible()
}
