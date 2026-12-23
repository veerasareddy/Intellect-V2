import { expect, type Page } from '@playwright/test'

/** Opens the login page and waits for its boot step to focus Username; typing before that can land in the wrong box. */
export async function openLogin(page: Page): Promise<void> {
  await page.goto('/')
  await expect(page.getByLabel('Username', { exact: true })).toBeFocused()
}

/** Signs in through the real login form (the mock backend accepts any credentials). */
export async function signIn(page: Page, username = 'veera'): Promise<void> {
  await openLogin(page)
  await page.getByLabel('Username', { exact: true }).fill(username)
  await page.getByLabel('Password', { exact: true }).fill('secret')
  await page.getByRole('button', { name: 'Sign In' }).click()
  await expect(page.getByRole('navigation', { name: 'Pages' })).toBeVisible()
}

export type StubReply = 'offline' | 'passthrough' | { readonly status?: number; readonly json: unknown }
type StubTable = Record<string, StubReply>
interface StubWindow { __stubs: StubTable; fetch: typeof window.fetch }

/**
 * The mock backend answers /api calls inside the page, so Playwright's own request routing never
 * sees them. This puts a thin layer in front of it: a path with a stub gets the stubbed reply
 * ('offline' makes the call fail like a dead server); every other path falls through to the mock.
 */
export async function stubApi(page: Page, initial: StubTable): Promise<void> {
  await page.addInitScript((routes: StubTable) => {
    const w = window as unknown as StubWindow
    w.__stubs = routes
    let inner = w.fetch
    const pathOf = (input: RequestInfo | URL): string =>
      new URL(typeof input === 'string' ? input : input instanceof URL ? input.href : input.url, window.location.href).pathname
    Object.defineProperty(w, 'fetch', {
      configurable: true,
      get: () => (input: RequestInfo | URL, init?: RequestInit): Promise<Response> => {
        const stub = w.__stubs[pathOf(input)]
        if (stub === 'offline') return Promise.reject(new TypeError('stubbed: server offline'))
        if (stub && stub !== 'passthrough') return Promise.resolve(new Response(JSON.stringify(stub.json), { status: stub.status ?? 200 }))
        return inner(input, init)
      },
      set: (value: typeof window.fetch) => { inner = value },
    })
  }, initial)
}

/** Changes one stub while the page is running. */
export async function changeStub(page: Page, path: string, reply: StubReply): Promise<void> {
  await page.evaluate(([p, r]) => { (window as unknown as StubWindow).__stubs[p] = r }, [path, reply] as const)
}
/** Reads one API answer as the page sees it, so a test can change it and put it back as a stub. */
export async function readApi<T>(page: Page, path: string): Promise<T> {
  return page.evaluate(async (p) => (await window.fetch(p)).json() as Promise<T>, path)
}
