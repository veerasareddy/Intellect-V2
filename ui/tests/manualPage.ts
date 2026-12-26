// What the browser tests of the Manual page's upper half share: opening it on a recording, its
// parts, and a recording with some answers changed, for a state that the sample day does not reach.
import { readFileSync } from 'node:fs'
import { expect, type Page } from '@playwright/test'
import { signIn } from './helpers'
import type { test } from './replay/engine'

type Engine = Parameters<Parameters<typeof test>[2]>[0]['engine']
type Options = Parameters<Engine['play']>[1]

export interface Exchange { line: { op: string; request: Record<string, unknown> }; answer: Record<string, unknown> }
export interface Recording { exchanges: Exchange[] }

export const recordingOf = (state: string): Recording => JSON.parse(readFileSync(new URL(`./fixtures/sample-day-${state}.json`, import.meta.url), 'utf8')) as Recording

/** The afternoon with each answer to `op` changed. */
export function changed(op: string, change: (answer: Record<string, unknown>, request: Record<string, unknown>) => void): Recording {
  const recording = recordingOf('afternoon')
  for (const one of recording.exchanges) if (one.line.op === op) change(one.answer, one.line.request)
  return recording
}

export async function open(page: Page, engine: Engine, recording: string | object = 'sample-day-afternoon', options?: Options): Promise<void> {
  await engine.play(recording, options)
  await signIn(page)
  await page.getByRole('navigation', { name: 'Pages' }).getByRole('button', { name: 'Manual' }).click()
  await expect(page.getByRole('heading', { level: 1, name: /Manual Orders/ })).toBeVisible()
}

const section = (page: Page, name: string | RegExp) => page.getByRole('heading', { level: 2, name, exact: typeof name === 'string' }).locator('xpath=ancestor::section[1]')
export const chain = (page: Page) => section(page, /option chain$/)
export const chart = (page: Page) => section(page, 'Chart')
export const ticket = (page: Page) => section(page, 'Order ticket')
export const tabs = (page: Page) => page.getByRole('tablist', { name: 'Instruments' })
export const large = (page: Page) => page.getByRole('dialog', { name: 'Strike chart' })
export const strikeRow = (page: Page, strike: number) => chain(page).locator(`[data-strike="${String(strike)}"]`)
