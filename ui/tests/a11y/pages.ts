// The pages that have moved to the engine, each in the state a person meets it in, on the engine's
// recordings where one holds the state and on TEST MESSAGES where none can. A later screen task adds
// its page here.
import { readFileSync } from 'node:fs'
import { expect, type Locator, type Page } from '@playwright/test'
import { CONTRACT_VERSION } from '../../src/contract/version'
import { dashboardAfterTheDay, playedDay } from '../playedDay'
import { held, order, position } from '../../src/shared/positions/testData'
import { chain, ticket } from '../manualPage'
import { CALL_5990, openTicket } from '../manualTicket'
import { BUSY, openPositions } from '../positionsPage'
import type { test } from '../replay/engine'
import { buildTheScanner, make, upToThePreview } from '../studioBuilderPage'
import { IN_FORCE, numbered, rowsOf, signInToStudio, start as studioStart } from '../studioRecorded'

type Engine = Parameters<Parameters<typeof test>[2]>[0]['engine']

const version = { line: { op: 'system.version', request: {} }, answer: { build_version: '2.0.0', build_commit: 'c', contract_version: CONTRACT_VERSION }, events: [] }
const ready = (state: string) => ({ line: { op: 'system.status', request: {} }, answer: { data_state: 'READY', owner: { state, earlier_install: false, setup_due: false } }, events: [] })
const create = {
  line: { op: 'owner.create', request: { command_id: 'x', idempotency_key: 'x', body: { password: 'x', password_again: 'x' } } },
  answer: { command_id: 'x', recovery_code: 'K7MQ2XPTVB4HNC9RJ3FWD6YZ' },
  events: [],
}

const status = (answer: unknown) => ({ line: { op: 'system.status', request: {} }, answer, events: [] })

/** What the window shows before the app may show, each with a text that says it is there. */
export const STARTS = [
  { name: 'while the data is checked', shows: 'Checking your data', exchanges: [version, status({ data_state: 'CHECKING' })] },
  { name: 'while the data is updated', shows: 'Updating your data. Do not close Intellect.', exchanges: [version, status({ data_state: 'UPDATING' })] },
  {
    name: 'of an app that cannot start',
    shows: 'The app cannot start',
    exchanges: [version, status({ reason_code: 'PLATFORM_NOT_READY', message: 'Intellect is not ready yet', evidence: {} })],
  },
  {
    name: 'of two parts that do not match',
    shows: 'To fix this, install the app again.',
    exchanges: [{ ...version, answer: { ...version.answer, contract_version: 'another' } }],
  },
]

interface Moved {
  readonly name: string
  /** Opens the app and brings the page into its state. */
  readonly open: (page: Page, engine: Engine) => Promise<void>
  /** What the reference picture has in its middle, on a page that is scrolled. */
  readonly pictured?: (page: Page) => Locator
  /** Pairs of text colour and ground on an approved page that are too faint to read well and wait
      for the owner (CR-159): a change of a colour there is theirs to decide. Each pair has to be
      found still, so that its line goes when the page is changed; every other pair, and every other
      serious finding of axe, fails the run. */
  readonly faint?: readonly (readonly [text: string, ground: string])[]
  /** As `faint`, for a pair that axe can judge at some window sizes only: it is allowed and not asked for. */
  readonly faintAtSomeSizes?: readonly (readonly [text: string, ground: string])[]
}

/** Signs in on a recording of the player and opens its page. */
async function player(page: Page, engine: Engine, recording: string, shows: string) {
  await engine.play(recording)
  await page.goto('/')
  await page.getByLabel('Password', { exact: true }).fill('a password of this test')
  await page.getByRole('button', { name: 'Sign In' }).click()
  await expect(page.getByRole('navigation', { name: 'Pages' })).toBeVisible()
  await page.goto('/#player')
  await expect(page.getByText(shows).first()).toBeVisible()
}

/** Trade Story on a recorded day, after the day was played and paused: by default the day with its one trade. */
async function tradeStory(page: Page, engine: Engine, tab: string, shows: string, recording = 'trade-story') {
  await engine.play(recording)
  await page.goto('/#portfolio')
  await page.getByLabel('Password', { exact: true }).fill('a password of this test')
  await page.getByRole('button', { name: 'Sign In' }).click()
  await page.getByRole('region', { name: 'Loaded day' }).getByRole('button', { name: 'Play and events' }).click()
  const drawer = page.getByRole('dialog', { name: /Play and events/ })
  await drawer.getByRole('button', { name: 'Play', exact: true }).click()
  await expect(drawer).toContainText('· Playing')
  await drawer.getByRole('button', { name: 'Pause', exact: true }).click()
  await expect(drawer).toContainText('Standing still')
  await page.keyboard.press('Escape')
  await page.goto(`/#trade-center?${tab}`)
  await expect(page.getByText(shows).first()).toBeVisible()
}

/** A page on the recorded day with its one trade, after the day was played and paused. */
async function tradeDay(page: Page, engine: Engine, route: string, shows: string) {
  await engine.play('trade-story')
  await playedDay(page)
  await page.goto(`/#${route}`)
  await expect(page.getByText(shows).first()).toBeVisible()
}

/** The one trade of the recorded day. A new recording can give it another id. */
const TRADE = /"trades\.get","request":\{"trade_id":"([^"]+)"/.exec(readFileSync(new URL('../fixtures/trade-story.json', import.meta.url), 'utf8'))?.[1] ?? 'not recorded'

export const PAGES: readonly Moved[] = [
  { name: 'trade-story', open: (page, engine) => tradeStory(page, engine, 'tab=story', 'Book: Dry run') },
  { name: 'trade-story-trade', open: (page, engine) => tradeStory(page, engine, `tab=story&trade=${TRADE}`, 'Every step, to the millisecond') },
  { name: 'trade-story-decisions', open: (page, engine) => tradeStory(page, engine, 'tab=decisions', 'did not pass the last check', 'trade-story-no-trade') },
  { name: 'trade-story-list', open: (page, engine) => tradeStory(page, engine, 'tab=trades', '1 shown · 1 loaded') },
  {
    name: 'dashboard',
    open: async (page, engine) => {
      await engine.play('dashboard')
      await playedDay(page)
      await dashboardAfterTheDay(page)
      await expect(page.getByText('SPX 6015 Call')).toBeVisible()
    },
  },
  { name: 'portfolio', open: (page, engine) => tradeDay(page, engine, 'portfolio-risk', 'TRADE LOG (1)'), pictured: (page) => page.getByText('TRADE LOG (1)') },
  { name: 'analytics', open: (page, engine) => tradeDay(page, engine, 'review', 'Strategy performance'), pictured: (page) => page.getByText('Strategy performance') },
  { name: 'sample-day', open:(page, engine) => player(page, engine, 'player-load', 'Starting capital in US dollars') },
  { name: 'sample-day-loaded', open: (page, engine) => player(page, engine, 'player-day', '$25,000.00') },
  {
    name: 'sign-in',
    open: async (page, engine) => {
      await engine.play({ exchanges: [version, ready('PRESENT')] })
      await page.goto('/')
      await page.getByLabel('Password', { exact: true }).fill('a password of this test')
    },
  },
  {
    name: 'first-start',
    open: async (page, engine) => {
      await engine.play({ exchanges: [version, ready('NONE')] })
      await page.goto('/')
      await page.getByLabel('New password', { exact: true }).fill('a password of this test')
      await page.getByLabel('Type it again').fill('a password of this test')
    },
  },
  {
    name: 'recovery-code',
    open: async (page, engine) => {
      await engine.play({ exchanges: [version, ready('NONE'), create, ready('PRESENT')] })
      await page.goto('/')
      await page.getByLabel('New password', { exact: true }).fill('a password of this test')
      await page.getByLabel('Type it again').fill('a password of this test')
      await page.getByRole('button', { name: 'Create Password' }).click()
      await expect(page.getByRole('status', { name: 'Recovery code' })).toBeVisible()
    },
  },
  {
    name: 'set-up-list',
    open: async (page, engine) => {
      await engine.play('setup-list-ticked')
      await page.goto('/')
      await page.getByLabel('Password', { exact: true }).fill('a password of this test')
      await page.getByRole('button', { name: 'Sign In' }).click()
      await expect(page.getByRole('region', { name: 'Set up Intellect' })).toBeVisible()
    },
  },
  {
    name: 'options',
    open: async (page, engine) => {
      await engine.play('sample-day-afternoon')
      await page.goto('/')
      await page.getByLabel('Password', { exact: true }).fill('a password of this test')
      await page.getByRole('button', { name: 'Sign In' }).click()
      await page.getByRole('navigation', { name: 'Pages' }).getByRole('button', { name: 'Options' }).click()
      await expect(page.getByRole('region', { name: "Today's signal" })).toBeVisible()
    },
  },
  {
    // TEST MESSAGES: no recording holds a position yet.
    name: 'positions',
    // The approved table's own colours: the small grey lines and headings, 2.4 to 3.9 to 1, and the
    // red of "Sell" and of a bad badge on its red tint, 4.4 to 1.
    faint: [['#475569', '#0d1526'], ['#64748b', '#0c1423'], ['#ef4444', '#241a29']],
    open: async (page, engine) => {
      await openPositions(page, engine, BUSY)
      await expect(page.getByRole('region', { name: 'Working orders' })).toContainText('no position yet')
    },
  },
  {
    // The whole page with a checked ticket, a position and its sell order. TEST MESSAGES for the ticket
    // and the strip; the chain and the chart are the engine's recording.
    name: 'manual',
    // The approved small grey (CR-159): the word "Spreads" of the line at the foot, and the line
    // under the bid on its green tint.
    faint: [['#64748b', '#0c1423']],
    faintAtSomeSizes: [['#64748b', '#0c1e24']],
    pictured: (page) => page.getByRole('heading', { name: 'Manual Orders' }),
    open: async (page, engine) => {
      await openTicket(page, engine, { positions: held([position()]), orders: [order()] })
      await chain(page).getByRole('button', { name: CALL_5990 }).click()
      await ticket(page).getByRole('button', { name: '25%' }).click()
      await expect(ticket(page).locator('button[data-tone]')).toHaveText(/^BUY 1 SPX 5990 Call/)
      await expect(page.getByRole('table', { name: 'Working orders on SPX' })).toBeVisible()
      // The click on "25%" scrolls the ticket's fields; the picture shows them from the top, under the ticket's name.
      await ticket(page).evaluate((panel) => { for (const one of panel.querySelectorAll('*')) one.scrollTop = 0 })
    },
  },
  {
    name: 'config-backups',
    // Grey on the dark panels, 3.3 to 4.0 to 1, in the section list and in the rows' small lines.
    faint: [['#64748b', '#0b1424'], ['#64748b', '#1e2328'], ['#64748b', '#0a1120']],
    open: async (page, engine) => {
      await engine.play('config-apply')
      await page.goto('/')
      await page.getByLabel('Password', { exact: true }).fill('a password of this test')
      await page.getByRole('button', { name: 'Sign In' }).click()
      await page.getByRole('navigation', { name: 'Pages' }).waitFor()
      await page.goto('/#config')
      await page.getByRole('navigation', { name: 'Settings sections' }).getByRole('button', { name: /^Updates & Backups/ }).click()
      await expect(page.getByLabel('Backups kept', { exact: true })).toHaveValue('14')
    },
    pictured: (page) => page.getByLabel('Backups kept', { exact: true }),
  },
  {
    name: 'config-studio',
    // The approved grey (CR-159): the choices of Show and the rows' "Edit"; and the small line of the
    // Studio in the section list, whose ground axe cannot tell at 1440 (it calls it "incomplete").
    faint: [['#64748b', '#090f1c'], ['#64748b', '#0b1424']],
    faintAtSomeSizes: [['#64748b', '#1e2328']],
    open: async (page, engine) => {
      await engine.play(numbered(studioStart(rowsOf(IN_FORCE))))
      await signInToStudio(page)
      await expect(page.getByRole('list', { name: 'Scanners' }).getByRole('listitem')).toHaveCount(2)
    },
  },
  {
    // A blank scanner built in the builder, saved, checked and previewed (M1-83). The builder has no
    // faint text of its own: these are the approved greys (CR-159) of the section list, of the id
    // beside the name and of the history's line, as on config-studio.
    name: 'config-studio-builder',
    faint: [['#64748b', '#0b1424']],
    faintAtSomeSizes: [['#64748b', '#1e2328']],
    open: async (page, engine) => {
      await engine.play('studio-builder')
      await signInToStudio(page)
      const scanner = await make(page, 'scanner', 'My scanner')
      await buildTheScanner(scanner)
      await upToThePreview(scanner, 'sc_4ngb76ey 22')
    },
    pictured: (page) => page.getByRole('region', { name: 'Preview result' }),
  },
]
