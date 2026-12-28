// The Config page inside the app, on the engine's recordings (`fixtures/config-*.json`, `fixtures/settings-*.json`).
import { expect, type Page } from '@playwright/test'
export const nav = (page: Page) => page.getByRole('navigation', { name: 'Settings sections' })
export const reviewButton = (page: Page) => page.getByRole('button', { name: /^Review & save/ })
export const change = (page: Page, name = 'Review & save') => page.getByRole('dialog', { name })
export const receipt = (page: Page) => page.getByRole('region', { name: 'Applied changes' })
/** Signs in and opens the Config page; the recording of the test gives the engine's answers. */
export async function openConfig(page: Page, section?: RegExp): Promise<void> {
  await page.goto('/')
  await page.getByLabel('Password', { exact: true }).fill('a password of this test')
  await page.getByRole('button', { name: 'Sign In' }).click()
  await page.getByRole('navigation', { name: 'Pages' }).waitFor()
  await page.goto('/#config')
  await expect(nav(page)).toBeVisible()
  await expect(page.getByText('Version 1')).toBeVisible()
  if (section !== undefined) await nav(page).getByRole('button', { name: section }).click()
}
/** Types a value into the setting of this name, and presses Review & save. */
export async function review(page: Page, label: string, value: string): Promise<void> {
  await page.getByLabel(label, { exact: true }).fill(value)
  await reviewButton(page).click()
}
