import { expect, test } from '@playwright/test'
import { PAGES } from '../src/app/route'
import { signIn } from './helpers'

test('every page is reachable from the sidebar and the console stays clean', async ({ page }) => {
  const problems: string[] = []
  page.on('pageerror', (error) => problems.push(error.message))
  page.on('console', (msg) => { if (msg.type() === 'error') problems.push(msg.text()) })

  await signIn(page)
  for (const { key, label } of PAGES) {
    await page.getByRole('navigation', { name: 'Pages' }).getByRole('button', { name: label }).click()
    await expect(page).toHaveURL(new RegExp(`#${key}$`))
    await expect(page.getByRole('heading', { level: 1, name: label })).toBeVisible()
  }
  expect(problems).toEqual([])
})

test('the old #health link opens the Dashboard', async ({ page }) => {
  await signIn(page)
  await page.goto('/#health')
  await expect(page.getByRole('heading', { level: 1, name: 'Dashboard' })).toBeVisible()
})
