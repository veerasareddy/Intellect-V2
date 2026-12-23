import { expect, test } from '@playwright/test'
import { changeStub, openLogin, signIn, stubApi } from './helpers'

test.describe('login', () => {
  test('shows the brand, the card and only true information', async ({ page }) => {
    await page.goto('/')
    await expect(page.getByRole('heading', { level: 1, name: 'INTELLECT' })).toBeVisible()
    await expect(page.getByText('Authenticate to access the trading terminal')).toBeVisible()
    await expect(page.getByText('Encrypted · Local Only')).toBeVisible()
    await expect(page.getByText('v2.0 · mock engine')).toBeVisible()
  })

  test('sign in stays disabled until both fields are filled', async ({ page }) => {
    await openLogin(page)
    const button = page.getByRole('button', { name: 'Sign In' })
    await expect(button).toBeDisabled()
    await page.getByLabel('Username', { exact: true }).fill('veera')
    await expect(button).toBeDisabled()
    await page.getByLabel('Password', { exact: true }).fill('x')
    await expect(button).toBeEnabled()
  })

  test('the password can be revealed and hidden', async ({ page }) => {
    await openLogin(page)
    const password = page.getByLabel('Password', { exact: true })
    await password.fill('hunter2')
    await expect(password).toHaveAttribute('type', 'password')
    await page.getByRole('button', { name: 'Show password' }).click()
    await expect(password).toHaveAttribute('type', 'text')
    await page.getByRole('button', { name: 'Hide password' }).click()
    await expect(password).toHaveAttribute('type', 'password')
  })

  test('preselects the open TWS port and lets the user choose', async ({ page }) => {
    await page.goto('/')
    const paper = page.getByRole('radio', { name: /PAPER/ })
    const live = page.getByRole('radio', { name: /LIVE/ })
    await expect(paper).toHaveAttribute('aria-checked', 'true')
    await expect(page.getByText('CONNECTED')).toBeVisible()
    await live.click()
    await expect(live).toHaveAttribute('aria-checked', 'true')
    await expect(paper).toHaveAttribute('aria-checked', 'false')
  })

  test('signs in, lands on the Dashboard, and keeps the session across a reload', async ({ page }) => {
    await signIn(page, 'veera')
    await expect(page).toHaveURL(/#dashboard$/)
    await expect(page.getByRole('heading', { level: 1, name: 'Dashboard' })).toBeVisible()
    await page.reload()
    await expect(page.getByRole('navigation', { name: 'Pages' })).toBeVisible()
  })

  test('signing out returns to the login page and forgets the session', async ({ page }) => {
    await signIn(page)
    await page.getByRole('button', { name: 'Sign out' }).click()
    await expect(page.getByLabel('Username', { exact: true })).toBeVisible()
    await page.reload()
    await expect(page.getByLabel('Username', { exact: true })).toBeVisible()
  })

  test('shows a reconnecting banner and blocks sign-in while the server is unreachable', async ({ page }) => {
    await stubApi(page, { '/api/auth/tws-status': 'offline' })
    await openLogin(page)
    await expect(page.getByText(/Reconnecting to server… \(attempt \d+\)/)).toBeVisible()
    await page.getByLabel('Username', { exact: true }).fill('veera')
    await page.getByLabel('Password', { exact: true }).fill('x')
    await expect(page.getByRole('button', { name: /Waiting for Server/ })).toBeDisabled()
  })

  test('says so, and still allows sign-in, when both TWS ports are closed', async ({ page }) => {
    await stubApi(page, { '/api/auth/tws-status': { json: { status: 'live', data: { paper: false, live: false } } } })
    await openLogin(page)
    await expect(page.getByText(/TWS is offline — you can still sign in/)).toBeVisible()
    await expect(page.getByText('OPTIONAL', { exact: true })).toBeVisible()
    await page.getByLabel('Username', { exact: true }).fill('veera')
    await page.getByLabel('Password', { exact: true }).fill('x')
    await expect(page.getByRole('button', { name: 'Sign In' })).toBeEnabled()
  })

  test('shows the server message and shakes on a rejected sign-in', async ({ page }) => {
    await stubApi(page, { '/api/auth/login': { status: 401, json: { detail: 'Invalid username or password' } } })
    await openLogin(page)
    await page.getByLabel('Username', { exact: true }).fill('veera')
    await page.getByLabel('Password', { exact: true }).fill('wrong')
    await page.getByRole('button', { name: 'Sign In' }).click()
    await expect(page.getByRole('alert')).toHaveText('Invalid username or password')
    await expect(page.getByLabel('Username', { exact: true })).toBeEnabled()
  })

  test('walks the environment-switch banner when the open TWS port changes', async ({ page }) => {
    const ports = (paper: boolean, live: boolean) => ({ json: { status: 'live', data: { paper, live } } })
    await stubApi(page, { '/api/auth/tws-status': ports(true, false) })
    await page.goto('/')
    await expect(page.getByText('TWS Open')).toBeVisible()
    await changeStub(page, '/api/auth/tws-status', ports(false, true))
    await expect(page.getByText('Switching Environment')).toBeVisible({ timeout: 10_000 })
    await expect(page.getByText('PAPER → LIVE')).toBeVisible()
    await expect(page.getByText('LIVE Environment Ready')).toBeVisible({ timeout: 10_000 })
  })
})
