// M1-82: the list of the Studio inside the app, on the engine's recordings. T-STU-031: nothing a
// page does by itself makes a paused strategy trade.
import { expect, type Locator, type Page } from '@playwright/test'
import type { DefinitionRow } from '../src/contract/types'
import { test as replayed } from './replay/engine'
import {
  after, at, between, DRAFTS, IN_FORCE, list, newRow, NOT_READABLE, numbered, query, recorded, rowsOf, screen,
  settingsRead, signInToStudio, start, studio, typed, type Exchange,
} from './studioRecorded'

/** Every recording here is put together from several, so its messages are numbered anew. */
const test = replayed.extend({
  engine: async ({ engine }, provide) => {
    await provide({ play: (recording, options) => engine.play(typeof recording === 'string' ? recording : numbered((recording as { exchanges: Exchange[] }).exchanges), options) })
  },
})

const BOTH = 'SPX calls and puts from the two option price scanners'
const CALLS = "SPX calls when the option's price turns up (2 minutes)"
const PUTS = "SPX puts when the option's price turns up (2 minutes)"

const SCANNER = { id: 'spx_oss_call_2m' }
const STRATEGY = { id: 'spx_oss_2m' }
const RUNNING = rowsOf(IN_FORCE)
const PAUSE = at(IN_FORCE, 'studio.pause', STRATEGY)
const RESUME = at(IN_FORCE, 'studio.resume', STRATEGY)
const PAUSED = after(RUNNING, PAUSE)
/** The engine's own words for this refusal (`crates/core/src/reason.rs`). */
const LOADED_WORDS = 'This cannot be changed while a session is played. Leave the session first, or quit the app and open it again'
const loaded = { reason_code: 'SESSION_LOADED', message: LOADED_WORDS, evidence: {} }
/** TEST MESSAGE: a recorded command with another answer and no message. */
const answered = (command: Exchange, answer: unknown = command.answer): Exchange => ({ line: command.line, answer, events: [] })
/** TEST MESSAGE: a definition with no version, where the recording holds no detail of it. */
const detail = (row: DefinitionRow) => query('studio.definition', { id: row.id }, { ...row, body: null, versions: [], history: [] })
const RECORDED_STRATEGY = at(IN_FORCE, 'studio.definition', STRATEGY)

const rowNamed = (rows: readonly DefinitionRow[], id: string): DefinitionRow => {
  const row = rows.find((r) => r.id === id)
  if (row === undefined) throw new Error(`no row ${id}`)
  return row
}
const item = (page: Page, name: string) => studio(page).getByRole('list').getByRole('listitem').filter({ hasText: name })
const tab = (page: Page, name: RegExp) => studio(page).getByRole('tab', { name })
const open = async (page: Page, name: string) => { await item(page, name).getByRole('button', { name: new RegExp(name.slice(0, 12)) }).click() }
const article = (page: Page) => studio(page).getByRole('article')
const more = async (page: Page, action: string) => {
  await article(page).getByText('More', { exact: true }).click()
  await article(page).getByRole('button', { name: action }).click()
}
const result = (page: Page, text: string) => studio(page).locator('[role="status"], [role="alert"]').filter({ hasText: text })
/** To the Dashboard and back to the Studio, which is shown again. */
const leaveAndReturn = async (page: Page) => {
  await page.getByRole('navigation', { name: 'Pages' }).getByRole('button', { name: 'Dashboard' }).click()
  await expect(studio(page)).toHaveCount(0)
  await page.goto('/#config?section=studio')
}

test('a test that names an exchange the recording does not hold fails', () => {
  expect(() => at(IN_FORCE, 'studio.nothing')).toThrow('0 recorded')
  expect(() => at(IN_FORCE, 'studio.definition', { id: 'spx_oss_call_2M' })).toThrow('0 recorded')
  expect(() => at(IN_FORCE, 'studio.pause', STRATEGY, 2)).toThrow('2 recorded')
})

test.describe('the list', () => {
  test('shows what the engine holds, with no figure of the mock and no error', async ({ page, engine }) => {
    const problems: string[] = []
    page.on('pageerror', (error) => problems.push(error.message))
    page.on('console', (msg) => { if (msg.type() === 'error') problems.push(msg.text()) })
    await engine.play({ exchanges: start(RUNNING) })
    await signInToStudio(page)
    await expect(tab(page, /Scanners/)).toContainText('2')
    await expect(tab(page, /Strategies/)).toContainText('1')
    await expect(studio(page).getByRole('list', { name: 'Scanners' }).getByRole('listitem')).toHaveCount(2)
    await expect(studio(page).getByRole('switch', { name: `Pause ${CALLS}` })).toBeChecked()
    await expect(item(page, CALLS)).toContainText('calls on SPX · 1 condition · looks at option strikes')
    await expect(studio(page)).not.toContainText(/epoch|of 200|quota/i)
    await tab(page, /Strategies/).click()
    await expect(item(page, BOTH)).toContainText('DRY RUN ONLY')
    await studio(page).getByRole('button', { name: 'Archived' }).click()
    await expect(studio(page).getByRole('list')).toContainText('Nothing matches. Clear the search or choose All.')
    expect(problems).toEqual([])
  })

  test('says the next step when there is nothing yet', async ({ page, engine }) => {
    await engine.play({ exchanges: start([]) })
    await signInToStudio(page)
    await expect(studio(page).getByRole('list')).toContainText('No scanners yet. Press + New scanner to make your first one, blank or from a template.')
  })

  test('says why the list could not be loaded, and asks again when told to', async ({ page, engine }) => {
    const refused: Exchange = { line: { op: 'subscribe', topics: ['studio'] }, answer: loaded, events: [] }
    const exchanges = [...start(RUNNING).filter((one) => !(one.line.topics ?? []).includes('studio')), refused]
    await engine.play({ exchanges })
    await signInToStudio(page).catch(() => undefined)
    await expect(studio(page).getByRole('alert')).toContainText(`Your scanners and strategies could not be loaded. ${LOADED_WORDS}`)
    await expect(studio(page).getByRole('button', { name: 'Try again' })).toBeVisible()
  })

  test('shows what the engine says is wrong with a definition, and reads every row again after a new name', async ({ page, engine }) => {
    const rows = rowsOf(NOT_READABLE)
    const rename = at(NOT_READABLE, 'studio.rename', SCANNER)
    const real = at(NOT_READABLE, 'studio.definition', SCANNER)
    await engine.play({ exchanges: [...start(rows), real, rename, list(after(rows, rename)), real] })
    await signInToStudio(page)
    await expect(item(page, CALLS)).toContainText('This version was written by another version of the app')
    await expect(item(page, PUTS)).not.toContainText('another version of the app')
    await open(page, CALLS)
    await article(page).getByText('More', { exact: true }).click()
    await article(page).getByLabel('Name').fill('SPX calls')
    await article(page).getByRole('button', { name: 'Rename' }).click()
    await expect(studio(page).getByRole('article', { name: 'SPX calls' })).toBeVisible()
    await expect(result(page, 'Renamed. The name is the only thing that changed.')).toBeVisible()
    await expect(article(page)).toContainText('This version was written by another version of the app')
  })

  test('marks a line break and an invisible sign in a name, and shows the id where two names are alike', async ({ page, engine }) => {
    const rows = RUNNING.map((row) => (row.kind === 'SCANNER' ? { ...row, name: 'SPX\ncalls‮' } : row))
    await engine.play({ exchanges: start(rows) })
    await signInToStudio(page)
    const first = item(page, 'spx_oss_call_2m')
    await expect(first.getByRole('img', { name: 'line break' })).toBeVisible()
    await expect(first.getByRole('img', { name: 'invisible sign' })).toBeVisible()
    await expect(first.getByRole('switch', { name: 'Pause SPX [line break] calls [invisible sign]' })).toBeVisible()
    await expect(item(page, 'spx_oss_put_2m')).toContainText('id spx_oss_put_2m')
  })
})

test.describe('switching', () => {
  test('pauses and resumes at the engine’s word', async ({ page, engine }) => {
    await engine.play({ exchanges: [...start(RUNNING), PAUSE, list(PAUSED), RESUME, list(RUNNING)] })
    await signInToStudio(page)
    await tab(page, /Strategies/).click()
    await studio(page).getByRole('switch', { name: `Pause ${BOTH}` }).click()
    await expect(item(page, BOTH).getByRole('status')).toHaveText('Paused.')
    await expect(item(page, BOTH).getByText('Paused', { exact: true })).toBeVisible()
    // The focus stays on the switch that was pressed.
    await expect(studio(page).getByRole('switch', { name: `Resume ${BOTH}` })).toBeFocused()
    await studio(page).getByRole('switch', { name: `Resume ${BOTH}` }).click()
    await expect(item(page, BOTH).getByRole('status')).toHaveText('Resumed.')
    await expect(item(page, BOTH).getByText('Active', { exact: true })).toBeVisible()
  })

  test('leaves a paused strategy paused while the engine has not answered, and sends one press only', async ({ page, engine }) => {
    let give: () => void = () => undefined
    const held = new Promise<void>((resolve) => { give = resolve })
    await engine.play({ exchanges: [...start(PAUSED), RESUME, list(RUNNING)] }, { before: (command) => (command === 'studio_resume' ? held : undefined) })
    await signInToStudio(page)
    await tab(page, /Strategies/).click()
    const button = studio(page).getByRole('switch', { name: `Resume ${BOTH}` })
    await button.click()
    await expect(button).toBeDisabled()
    // It says that it takes no press, and stays where the keyboard can reach it.
    await expect(button).toHaveAttribute('aria-disabled', 'true')
    await expect(button).not.toHaveAttribute('disabled')
    await expect(button).toBeFocused()
    await expect(item(page, BOTH).getByRole('status')).toHaveText('Waiting for Intellect…')
    await button.click({ force: true })
    await expect(button).not.toBeChecked()
    await expect(item(page, BOTH).getByText('Paused', { exact: true })).toBeVisible()
    give()
    await expect(item(page, BOTH).getByText('Active', { exact: true })).toBeVisible()
  })

  test('keeps the focus on the switch of a row that moves down the list', async ({ page, engine }) => {
    const calls = rowNamed(RUNNING, 'spx_oss_call_2m')
    const recorded = PAUSE.line.request as object
    const message = PAUSE.events[0]
    if (message === undefined) throw new Error('the recorded pause has no message')
    // TEST MESSAGE: the recorded pause of the strategy, as one of the first scanner.
    const pause: Exchange = {
      line: { op: 'studio.pause', request: { ...recorded, body: { id: calls.id, version: calls.version } } },
      answer: PAUSE.answer,
      events: [{ ...message, data: { ...message.data, id: calls.id, kind: calls.kind, name: calls.name, version: calls.version } }],
    }
    await engine.play({ exchanges: [...start(RUNNING), pause, list(RUNNING.map((row) => (row.id === calls.id ? { ...row, state: 'PAUSED' as const } : row)))] })
    await signInToStudio(page)
    const rows = studio(page).getByRole('list', { name: 'Scanners' }).getByRole('listitem')
    await expect(rows.first()).toContainText(CALLS)
    await studio(page).getByRole('switch', { name: `Pause ${CALLS}` }).click()
    await expect(rows.last()).toContainText(CALLS)
    await expect(studio(page).getByRole('switch', { name: `Resume ${CALLS}` })).toBeFocused()
  })

  test('cannot make a paused strategy active: refused, it stays paused and the engine’s words stand', async ({ page, engine }) => {
    await engine.play({ exchanges: [...start(PAUSED), answered(RESUME, loaded), list(PAUSED)] })
    await signInToStudio(page)
    await tab(page, /Strategies/).click()
    await studio(page).getByRole('switch', { name: `Resume ${BOTH}` }).click()
    await expect(item(page, BOTH).getByRole('alert')).toHaveText(new RegExp(LOADED_WORDS))
    await expect(studio(page).getByRole('switch', { name: `Resume ${BOTH}` })).not.toBeChecked()
    await expect(item(page, BOTH).getByText('Paused', { exact: true })).toBeVisible()
  })

  test('keeps a refusal at its row through other tabs and pages, until it is closed', async ({ page, engine }) => {
    // The settings are read again on the way back.
    await engine.play({ exchanges: [...start(PAUSED), answered(RESUME, loaded), list(PAUSED), ...settingsRead()] })
    await signInToStudio(page)
    await tab(page, /Strategies/).click()
    await studio(page).getByRole('switch', { name: `Resume ${BOTH}` }).click()
    await expect(item(page, BOTH).getByRole('alert')).toContainText(LOADED_WORDS)
    // Where its row is not on the screen, it stands above the list with the name.
    await tab(page, /Scanners/).click()
    await expect(result(page, `${BOTH}: ${LOADED_WORDS}`)).toBeVisible()
    await tab(page, /Strategies/).click()
    await expect(studio(page).getByRole('alert')).toHaveCount(1)
    await leaveAndReturn(page)
    await tab(page, /Strategies/).click()
    await expect(item(page, BOTH).getByRole('alert')).toContainText(LOADED_WORDS)
    await item(page, BOTH).getByRole('button', { name: 'Close this message' }).click()
    await expect(studio(page).getByRole('alert')).toHaveCount(0)
  })

  test('cannot make it active by a yes alone: with no message of the topic it says so after 30 seconds', async ({ page, engine }) => {
    await page.clock.install()
    await engine.play({ exchanges: [...start(PAUSED), answered(RESUME), list(PAUSED)] })
    await signInToStudio(page)
    await tab(page, /Strategies/).click()
    const button = studio(page).getByRole('switch', { name: `Resume ${BOTH}` })
    await button.click()
    await page.clock.runFor(20_000)
    await expect(button).toBeDisabled()
    await expect(item(page, BOTH).getByText('Paused', { exact: true })).toBeVisible()
    await page.clock.runFor(11_000)
    await expect(result(page, 'Intellect has not confirmed this.')).toBeVisible()
    await expect(button).toBeEnabled()
    await expect(button).not.toBeChecked()
  })

  test('takes no press while its list may be old', async ({ page, engine }) => {
    const rename = at(NOT_READABLE, 'studio.rename', SCANNER)
    const rows = rowsOf(NOT_READABLE)
    const real = at(NOT_READABLE, 'studio.definition', SCANNER)
    const resync: Exchange = { line: { op: 'resync', topic: 'studio' } as Exchange['line'], answer: null, events: [] }
    // The first of the two messages is lost on the way, so the second shows the gap.
    const calls: string[] = []
    const other = detail(rowNamed(rows, 'spx_oss_put_2m'))
    await engine.play({ exchanges: [...start(rows), real, rename, list(after(rows, rename)), real, other, resync] }, { loseChange: 1, before: (command) => { calls.push(command); return undefined } })
    /** Every way of pressing a control that says it takes none: it still has the focus and the mouse. */
    const press = async (control: Locator) => {
      await control.click({ force: true })
      await control.focus()
      await page.keyboard.press('Enter')
      await page.keyboard.press('Space')
    }
    await signInToStudio(page)
    await open(page, CALLS)
    await article(page).getByText('More', { exact: true }).click()
    await article(page).getByLabel('Name').fill('SPX calls')
    await article(page).getByRole('button', { name: 'Rename' }).click()
    await expect(studio(page).getByRole('alert').filter({ hasText: 'This list may be old. Changes were missed on the way.' })).toBeVisible()
    await expect(article(page).getByRole('button', { name: 'Duplicate' })).toBeDisabled()
    await studio(page).getByRole('button', { name: /All scanners/ }).click()
    await expect(studio(page).getByRole('switch').first()).toBeDisabled()
    await expect(studio(page).getByRole('button', { name: '+ New scanner' })).toBeDisabled()
    // Nothing of the other scanner waits, so only the control itself holds its press back.
    const toggleOther = studio(page).getByRole('switch', { name: `Pause ${PUTS}` })
    await expect(toggleOther).toBeDisabled()
    await press(toggleOther)
    await open(page, PUTS)
    const pause = article(page).getByRole('button', { name: 'Pause' })
    await expect(pause).toBeDisabled()
    await press(pause)
    expect(calls.filter((c) => c === 'studio_pause' || c === 'studio_resume')).toEqual([])
  })

  test('brings a refusal under the last row of a long list into view', async ({ page, engine }) => {
    const one = rowNamed(RUNNING, 'spx_oss_call_2m')
    // TEST MESSAGE: sixteen scanners, and the refusal of a pause of the last.
    const rows = Array.from({ length: 16 }, (_, i) => ({ ...one, id: `sc_${String(i)}`, name: `Scanner number ${String(i + 10)}` }))
    const pause: Exchange = { line: { op: 'studio.pause', request: { ...(PAUSE.line.request as object), body: { id: 'sc_15', version: one.version } } }, answer: loaded, events: [] }
    await engine.play({ exchanges: [...start(rows), pause, list(rows)] })
    await signInToStudio(page)
    const last = studio(page).getByRole('switch', { name: 'Pause Scanner number 25' })
    // The row stands at the very bottom of the window when it is pressed.
    await last.evaluate((button) => { button.closest('li')?.scrollIntoView({ block: 'end' }) })
    await last.click()
    await expect(item(page, 'Scanner number 25').getByRole('alert')).toBeInViewport({ ratio: 0.95 })
  })
})

test.describe('one definition', () => {
  test('pauses from inside, shows the history, and opens the builder only when asked', async ({ page, engine }) => {
    const row = rowNamed(PAUSED, 'spx_oss_2m')
    await engine.play({ exchanges: [...start(RUNNING), RECORDED_STRATEGY, PAUSE, list(PAUSED), detail(row)] })
    await signInToStudio(page)
    await tab(page, /Strategies/).click()
    await open(page, BOTH)
    // Until it is opened the page reads neither the catalogue nor the draft for it.
    await expect(article(page).getByRole('button', { name: 'Edit the rules' })).toHaveAttribute('aria-expanded', 'false')
    await expect(article(page).getByRole('region', { name: 'Builder' })).toHaveCount(0)
    await expect(article(page).getByRole('heading', { name: BOTH })).toBeFocused()
    await expect(article(page)).toContainText('Runs with simulated orders only. Live use needs your approval of this version.')
    // A strategy that is on shows no number of trades, which nothing would keep true.
    await expect(article(page)).not.toContainText('Open trades')
    await article(page).getByText(/^History/).click()
    await expect(article(page).getByRole('list', { name: 'Versions' }).getByRole('listitem').first()).toContainText(/Version \d+ · .+ ET/)
    await article(page).getByRole('button', { name: 'Pause' }).click()
    await expect(article(page).locator('header').getByRole('status')).toHaveText('Paused.')
    await expect(article(page).getByRole('button', { name: 'Resume' })).toBeFocused()
    await expect(article(page)).toContainText('Open trades: 0 · DRY RUN ONLY')
    await studio(page).getByRole('button', { name: /All strategies/ }).click()
    await expect(item(page, BOTH).getByRole('button', { name: /SPX calls/ })).toBeFocused()
  })

  test('takes one press only from inside, and shows a refusal beside its buttons and nowhere else', async ({ page, engine }) => {
    let give: () => void = () => undefined
    const held = new Promise<void>((resolve) => { give = resolve })
    const calls: string[] = []
    const scanner = rowNamed(PAUSED, 'spx_oss_call_2m')
    await engine.play(
      { exchanges: [...start(PAUSED), detail(rowNamed(PAUSED, 'spx_oss_2m')), answered(RESUME, loaded), list(PAUSED), detail(rowNamed(PAUSED, 'spx_oss_2m')), detail(scanner)] },
      { before: (command) => { calls.push(command); return command === 'studio_resume' ? held : undefined } },
    )
    await signInToStudio(page)
    await tab(page, /Strategies/).click()
    await open(page, BOTH)
    const button = article(page).getByRole('button', { name: 'Resume' })
    await button.click()
    await expect(button).toBeDisabled()
    await button.click({ force: true })
    give()
    await expect(article(page).locator('header').getByRole('alert')).toContainText(LOADED_WORDS)
    expect(calls.filter((c) => c === 'studio_resume')).toHaveLength(1)
    await studio(page).getByRole('button', { name: /All strategies/ }).click()
    await tab(page, /Scanners/).click()
    await open(page, CALLS)
    await expect(article(page).getByRole('heading', { name: CALLS })).toBeVisible()
    await expect(article(page).getByRole('alert')).toHaveCount(0)
  })

  test('lets a later read of the history win over an earlier one that comes back after it', async ({ page, engine }) => {
    let give: () => void = () => undefined
    const held = new Promise<void>((resolve) => { give = resolve })
    let reads = 0
    await engine.play(
      { exchanges: [...start(RUNNING), RECORDED_STRATEGY, PAUSE, list(PAUSED), detail(rowNamed(PAUSED, 'spx_oss_2m'))] },
      { before: (command) => (command === 'studio_definition' && reads++ === 0 ? held : undefined) },
    )
    await signInToStudio(page)
    await tab(page, /Strategies/).click()
    await open(page, BOTH)
    await article(page).getByRole('button', { name: 'Pause' }).click()
    await expect(article(page).getByText('History (not applied yet)')).toBeVisible()
    give()
    // TEST: nothing to wait for but time, since the late answer must change nothing.
    await page.waitForTimeout(300)
    await expect(article(page).getByText('History (not applied yet)')).toBeVisible()
  })

  test('words each step of the history as it was', async ({ page, engine }) => {
    const real = RECORDED_STRATEGY.answer as { history: { at: string }[] }
    const at0 = real.history[0]?.at ?? ''
    // TEST MESSAGE: a pause and a resume in the history.
    const stepped = { ...RECORDED_STRATEGY, answer: { ...real, history: [{ event: 'PAUSED', at: at0 }, { event: 'RESUMED', at: at0 }] } }
    await engine.play({ exchanges: [...start(RUNNING), stepped] })
    await signInToStudio(page)
    await tab(page, /Strategies/).click()
    await open(page, BOTH)
    await article(page).getByText(/^History/).click()
    await expect(article(page).getByRole('list', { name: 'What happened' }).getByRole('listitem')).toHaveText([/^Paused · .+ ET$/, /^Resumed · .+ ET$/])
  })

  test('closes the More menu with Escape and keeps the focus on it', async ({ page, engine }) => {
    await engine.play({ exchanges: [...start(RUNNING), RECORDED_STRATEGY] })
    await signInToStudio(page)
    await tab(page, /Strategies/).click()
    await open(page, BOTH)
    await article(page).getByText('More', { exact: true }).click()
    await article(page).getByLabel('Name').focus()
    await page.keyboard.press('Escape')
    await expect(article(page).getByRole('button', { name: 'Duplicate' })).toBeHidden()
    await expect(article(page).locator('summary').filter({ hasText: 'More' })).toBeFocused()
  })

  test('keeps the buttons and the state in view beside a long name of one word', async ({ page, engine }) => {
    await page.setViewportSize({ width: 1024, height: 700 })
    const rows = RUNNING.map((row) => (row.id === 'spx_oss_2m' ? { ...row, name: 'W'.repeat(60) } : row))
    await engine.play({ exchanges: [...start(rows), detail(rowNamed(rows, 'spx_oss_2m'))] })
    await signInToStudio(page)
    await tab(page, /Strategies/).click()
    await expect(item(page, 'WWWW').getByText('Active', { exact: true })).toBeInViewport({ ratio: 1 })
    await open(page, 'WWWWWWWWWWWW')
    await expect(article(page).getByRole('button', { name: 'Pause' })).toBeInViewport({ ratio: 1 })
    await expect(article(page).getByText('More', { exact: true })).toBeInViewport({ ratio: 1 })
    // The name breaks inside the word and does not run under the buttons.
    const name = await article(page).getByRole('heading', { level: 3 }).boundingBox()
    const pause = await article(page).getByRole('button', { name: 'Pause' }).boundingBox()
    expect((name?.x ?? 0) + (name?.width ?? Infinity)).toBeLessThanOrEqual(pause?.x ?? 0)
  })

  test('duplicates, opens the copy, and offers no duplicate of an archived one', async ({ page, engine }) => {
    const all = (at(DRAFTS, 'studio.definitions', {}, 1).answer as { definitions: DefinitionRow[] }).definitions
    const rows = all.filter((r) => r.id !== 'sc_m0nzdqak')
    const copy = at(DRAFTS, 'studio.duplicate', SCANNER)
    const made = newRow(copy, { sentence: 'calls on SPX' })
    // TEST MESSAGE: an archived one beside them (the recording's own has the id of the copy).
    const archived: DefinitionRow = { ...rowNamed(all, 'sc_m0nzdqak'), id: 'sc_archived', name: 'SPX calls, slower' }
    await engine.play({ exchanges: [...start([...rows, archived]), detail(rowNamed(rows, 'spx_oss_call_2m')), copy, list([...rows, archived, made]), detail(rowNamed(rows, 'spx_oss_call_2m')), detail(made), detail(archived)] })
    await signInToStudio(page)
    await open(page, CALLS)
    await more(page, 'Duplicate')
    await expect(studio(page).getByRole('article', { name: `${CALLS} (copy)` })).toBeVisible()
    await studio(page).getByRole('button', { name: /All scanners/ }).click()
    await open(page, 'SPX calls, slower')
    await expect(article(page).getByRole('button', { name: 'Restore…' })).toBeVisible()
    await expect(article(page).getByRole('button', { name: 'Duplicate' })).toHaveCount(0)
    await expect(article(page).getByText('More', { exact: true })).toHaveCount(0)
  })
})

test.describe('what still runs', () => {
  /** TEST MESSAGE: the paused strategy with trades it still finishes, and drafts beside two scanners. */
  const finishing = PAUSED.map((row) => (row.id === 'spx_oss_2m' ? { ...row, open_trades: 2 } : row))

  test('is told at the row and in the detail, and read anew when the detail is opened and while it lasts', async ({ page, engine }) => {
    let reads = 0
    await page.clock.install()
    await engine.play({ exchanges: [...start(finishing), detail(rowNamed(finishing, 'spx_oss_2m'))] }, { before: (command) => { if (command === 'studio_definitions') reads += 1; return undefined } })
    await signInToStudio(page)
    await tab(page, /Strategies/).click()
    await expect(item(page, BOTH)).toContainText('Finishing 2 open trades')
    const first = reads
    await page.clock.runFor(31_000)
    await expect.poll(() => reads).toBeGreaterThan(first)
    await open(page, BOTH)
    await expect(article(page)).toContainText('Finishing 2 open trades · DRY RUN ONLY')
    await expect.poll(() => reads).toBeGreaterThan(first + 1)
  })

  test('is read anew when the page is shown again, and not every half minute when nothing finishes', async ({ page, engine }) => {
    let reads = 0
    await page.clock.install()
    await engine.play({ exchanges: start(PAUSED) }, { before: (command) => { if (command === 'studio_definitions') reads += 1; return undefined } })
    await signInToStudio(page)
    await tab(page, /Strategies/).click()
    const first = reads
    await page.clock.runFor(95_000)
    expect(reads).toBe(first)
    await leaveAndReturn(page)
    await expect.poll(() => reads).toBeGreaterThan(first)
  })

  test('says which row has a draft waiting beside it', async ({ page, engine }) => {
    const rows = RUNNING.map((row) => (row.id === 'spx_oss_call_2m' ? { ...row, draft_version: 2 } : row))
    await engine.play({ exchanges: start(rows) })
    await signInToStudio(page)
    await expect(item(page, CALLS)).toContainText('Edited draft')
    await expect(item(page, PUTS)).not.toContainText('Edited draft')
  })
})

test('asks again when Try again is pressed', async ({ page, engine }) => {
  const refused: Exchange = { line: { op: 'subscribe', topics: ['studio'] }, answer: loaded, events: [] }
  const off: Exchange = { line: { op: 'unsubscribe', topics: ['studio'] }, answer: null, events: [] }
  const calls: string[] = []
  const exchanges = [...start(RUNNING).filter((one) => !(one.line.topics ?? []).includes('studio')), refused, off]
  await engine.play({ exchanges }, { before: (command) => { calls.push(command); return undefined } })
  await signInToStudio(page).catch(() => undefined)
  await expect(studio(page).getByRole('button', { name: 'Try again' })).toBeVisible()
  const first = calls.filter((c) => c === 'subscribe').length
  await studio(page).getByRole('button', { name: 'Try again' }).click()
  await expect.poll(() => calls.filter((c) => c === 'subscribe').length).toBeGreaterThan(first)
})

test.describe('archive and restore', () => {
  const scanner = rowNamed(RUNNING, 'spx_oss_call_2m')

  test('shows the strategies that listen to a scanner and offers no archive of it', async ({ page, engine }) => {
    await engine.play({ exchanges: [...start(RUNNING), at(IN_FORCE, 'studio.definition', SCANNER), at(IN_FORCE, 'studio.archive_impact', SCANNER)] })
    await signInToStudio(page)
    await open(page, CALLS)
    await more(page, 'Archive…')
    const dialog = page.getByRole('dialog', { name: `Archive ${CALLS}?` })
    await expect(dialog).toContainText(`These strategies listen to it: ${BOTH} (Active).`)
    await expect(dialog).toContainText('Kept for you: every version, 0 decisions and 0 trades.')
    await expect(dialog).not.toContainText(/alert/i)
    await expect(dialog.getByRole('button', { name: 'Archive', exact: true })).toHaveCount(0)
    await expect(dialog).toContainText('Archive them first.')
    await dialog.getByRole('button', { name: 'Close' }).click()
    await expect(dialog).toHaveCount(0)
    await expect(article(page).getByRole('button', { name: 'Archive…' })).toBeFocused()
  })

  test('offers no archive before the engine has said what it affects', async ({ page, engine }) => {
    let give: () => void = () => undefined
    const held = new Promise<void>((resolve) => { give = resolve })
    await engine.play({ exchanges: [...start(RUNNING), RECORDED_STRATEGY, at(IN_FORCE, 'studio.archive_impact', STRATEGY)] }, { before: (command) => (command === 'studio_archive_impact' ? held : undefined) })
    await signInToStudio(page)
    await tab(page, /Strategies/).click()
    await open(page, BOTH)
    await more(page, 'Archive…')
    const dialog = page.getByRole('dialog')
    await expect(dialog).toContainText('Asking Intellect what this affects…')
    await expect(dialog.getByRole('button', { name: 'Archive', exact: true })).toHaveCount(0)
    give()
    await expect(dialog.getByRole('button', { name: 'Archive', exact: true })).toBeVisible()
  })

  test('shows the engine’s own refusal when an archive that was offered is refused', async ({ page, engine }) => {
    const impact = at(IN_FORCE, 'studio.archive_impact', SCANNER)
    // TEST MESSAGE: nothing listened when the dialog asked; the engine then refuses as recorded.
    const free = { ...impact, answer: { ...(impact.answer as object), referenced_by: [] } }
    const refusal = at(IN_FORCE, 'studio.archive', SCANNER)
    const real = at(IN_FORCE, 'studio.definition', SCANNER)
    await engine.play({ exchanges: [...start(RUNNING), real, free, refusal, list(RUNNING), real] })
    await signInToStudio(page)
    await open(page, CALLS)
    await more(page, 'Archive…')
    await page.getByRole('dialog').getByRole('button', { name: 'Archive', exact: true }).click()
    await expect(result(page, (refusal.answer as { message: string }).message)).toBeVisible()
    await expect(article(page).getByText('Active', { exact: true })).toBeVisible()
  })

  test('archives a strategy after showing what it affects', async ({ page, engine }) => {
    const archive = at(IN_FORCE, 'studio.archive', STRATEGY)
    const gone = after(RUNNING, archive)
    await engine.play({ exchanges: [...start(RUNNING), RECORDED_STRATEGY, at(IN_FORCE, 'studio.archive_impact', STRATEGY), archive, list(gone), detail(rowNamed(gone, 'spx_oss_2m'))] })
    await signInToStudio(page)
    await tab(page, /Strategies/).click()
    await open(page, BOTH)
    await more(page, 'Archive…')
    const dialog = page.getByRole('dialog')
    await expect(dialog).toContainText('The definition stops at once and its history stays.')
    await expect(dialog).toContainText('An entry that is not filled yet is cancelled.')
    await expect(dialog).toContainText('0 open trades and 0 working orders now.')
    await dialog.getByRole('button', { name: 'Archive', exact: true }).click()
    await expect(result(page, 'Archived. Its history stays.')).toBeVisible()
    await expect(article(page).getByText('Archived', { exact: true })).toBeVisible()
    await expect(article(page).getByRole('button', { name: 'Pause' })).toHaveCount(0)
  })

  test('restores with the password, which is let go of after each answer', async ({ page, engine }) => {
    const rows = (at(IN_FORCE, 'studio.definitions', {}, 1).answer as { definitions: DefinitionRow[] }).definitions
    // Three restores of it are recorded: with no password, with a wrong one and with the right one.
    const wrong = typed(at(IN_FORCE, 'studio.restore', SCANNER, 1), 'not the password')
    const right = typed(at(IN_FORCE, 'studio.restore', SCANNER, 2), 'the password')
    const back = after(rows, right)
    const old = detail(rowNamed(rows, scanner.id))
    await engine.play({ exchanges: [...start(rows), old, { ...wrong, events: [] }, list(rows), old, right, list(back), detail(rowNamed(back, scanner.id))] })
    await signInToStudio(page)
    await open(page, CALLS)
    await article(page).getByRole('button', { name: 'Restore…' }).click()
    const dialog = page.getByRole('dialog', { name: `Restore ${CALLS}?` })
    const field = dialog.getByLabel('Your password')
    await expect(field).toHaveAttribute('type', 'password')
    await dialog.getByRole('button', { name: 'Cancel' }).click()
    await expect(article(page).getByRole('button', { name: 'Restore…' })).toBeFocused()
    await article(page).getByRole('button', { name: 'Restore…' }).click()
    await field.fill('not the password')
    await dialog.getByRole('button', { name: 'Restore' }).click()
    await expect(dialog.getByRole('alert')).toContainText((wrong.answer as { message: string }).message)
    await expect(field).toHaveValue('')
    await expect(dialog.getByRole('button', { name: 'Restore' })).toBeDisabled()
    await field.fill('the password')
    await dialog.getByRole('button', { name: 'Restore' }).click()
    await expect(dialog).toHaveCount(0)
    await expect(article(page).getByText('Draft', { exact: true })).toBeVisible()
    // The button that opened the dialog is gone with the archive: the focus goes to the name.
    await expect(article(page).getByRole('heading', { level: 3 })).toBeFocused()
  })
})

test.describe('a new definition', () => {
  const templates = at(DRAFTS, 'studio.templates')

  test('makes a blank scanner and opens it', async ({ page, engine }) => {
    const create = at(DRAFTS, 'studio.create', { kind: 'SCANNER' })
    const made = newRow(create)
    await engine.play({ exchanges: [...start([]), templates, create, list([made]), detail(made)] })
    await signInToStudio(page)
    await studio(page).getByRole('button', { name: '+ New scanner' }).click()
    const dialog = page.getByRole('dialog', { name: 'New scanner' })
    await dialog.getByLabel('Name').fill('My scanner')
    await dialog.getByRole('button', { name: 'Create draft' }).click()
    await expect(studio(page).getByRole('article', { name: 'My scanner' })).toContainText('Empty draft: nothing to run yet')
    await expect(article(page).getByRole('button', { name: /Pause|Resume/ })).toHaveCount(0)
  })

  test('opens nothing later for a create whose dialog was closed, and gives the focus back', async ({ page, engine }) => {
    let give: () => void = () => undefined
    const held = new Promise<void>((resolve) => { give = resolve })
    const create = at(DRAFTS, 'studio.create', { kind: 'SCANNER' })
    const made = newRow(create)
    await engine.play({ exchanges: [...start([]), templates, create, list([made])] }, { before: (command) => (command === 'studio_create' ? held : undefined) })
    await signInToStudio(page)
    const button = studio(page).getByRole('button', { name: '+ New scanner' })
    await button.click()
    const dialog = page.getByRole('dialog', { name: 'New scanner' })
    await dialog.getByLabel('Name').fill('My scanner')
    await dialog.getByRole('button', { name: 'Create draft' }).click()
    await dialog.getByRole('button', { name: 'Cancel' }).click()
    await expect(dialog).toHaveCount(0)
    give()
    await expect(item(page, 'My scanner')).toBeVisible()
    await expect(result(page, 'Draft created. It runs nothing.')).toBeVisible()
    // TEST: an opening would come at once after the row; give it time to show.
    await page.waitForTimeout(500)
    await expect(article(page)).toHaveCount(0)
  })

  test('gives the focus back to the button that opened it', async ({ page, engine }) => {
    await engine.play({ exchanges: [...start([]), templates] })
    await signInToStudio(page)
    const button = studio(page).getByRole('button', { name: '+ New scanner' })
    await button.click()
    await page.keyboard.press('Escape')
    await expect(button).toBeFocused()
  })

  test('makes a scanner from a template', async ({ page, engine }) => {
    const create = at(DRAFTS, 'studio.create', { template: 'spx_oss_call_2m' })
    const made = newRow(create)
    await engine.play({ exchanges: [...start([]), templates, create, list([made]), detail(made)] })
    await signInToStudio(page)
    await studio(page).getByRole('button', { name: '+ New scanner' }).click()
    const dialog = page.getByRole('dialog', { name: 'New scanner' })
    await dialog.getByLabel('Start from').selectOption('spx_oss_call_2m')
    await expect(dialog).toContainText('needs prices of SPX')
    await dialog.getByRole('button', { name: 'Create draft' }).click()
    await expect(studio(page).getByRole('article', { name: CALLS })).toBeVisible()
  })

  test('offers no create of a strategy template whose scanners are not made, and names them', async ({ page, engine }) => {
    await engine.play({ exchanges: [...start([]), templates] })
    await signInToStudio(page)
    await tab(page, /Strategies/).click()
    await studio(page).getByRole('button', { name: '+ New strategy' }).click()
    const dialog = page.getByRole('dialog', { name: 'New strategy' })
    await expect(dialog.getByRole('button', { name: 'Create draft' })).toBeVisible()
    await dialog.getByLabel('Start from').selectOption('spx_oss_2m')
    await expect(dialog).toContainText(`Make its scanners first: ${CALLS} and ${PUTS}.`)
    await expect(dialog.getByRole('button', { name: 'Create draft' })).toHaveCount(0)
    await dialog.getByRole('button', { name: 'New scanner' }).click()
    await expect(page.getByRole('dialog', { name: 'New scanner' }).getByLabel('Name')).toBeVisible()
    await expect(tab(page, /Scanners/)).toHaveAttribute('aria-selected', 'true')
  })

  test('creates a strategy from a template whose scanners are there', async ({ page, engine }) => {
    const later = at(DRAFTS, 'studio.templates', {}, 1)
    // The first create of this template is the refused one, before its scanners were made.
    const create = at(DRAFTS, 'studio.create', { template: 'spx_oss_2m' }, 1)
    const made = newRow(create)
    await engine.play({ exchanges: [...start([]), later, create, list([made]), detail(made)] })
    await signInToStudio(page)
    await tab(page, /Strategies/).click()
    await studio(page).getByRole('button', { name: '+ New strategy' }).click()
    const dialog = page.getByRole('dialog', { name: 'New strategy' })
    await dialog.getByLabel('Start from').selectOption('spx_oss_2m')
    await expect(dialog).not.toContainText('Make its scanners first')
    await dialog.getByRole('button', { name: 'Create draft' }).click()
    await expect(studio(page).getByRole('article', { name: made.name })).toBeVisible()
  })

  test('shows the engine’s words in the dialog when it refuses, and stays open', async ({ page, engine }) => {
    const create = answered(at(DRAFTS, 'studio.create', { kind: 'SCANNER' }), loaded)
    await engine.play({ exchanges: [...start([]), templates, create, list([])] })
    await signInToStudio(page)
    await studio(page).getByRole('button', { name: '+ New scanner' }).click()
    const dialog = page.getByRole('dialog', { name: 'New scanner' })
    await dialog.getByLabel('Name').fill('My scanner')
    await dialog.getByRole('button', { name: 'Create draft' }).click()
    await expect(dialog.getByRole('alert')).toContainText(LOADED_WORDS)
  })
})

/** A sign-out and the next sign-in as recorded, with the end of the Studio's topic among it. */
function signedInAgain(): Exchange[] {
  const session = recorded('sign-in-and-out')
  const off: Exchange = { line: { op: 'unsubscribe', topics: ['studio'] }, answer: null, events: [] }
  // The topics end after the sign-out, before the app asks who it is again.
  return [...between(session, ['session.logout'], ['system.version', {}, 1]), off, ...between(session, ['system.version', {}, 1], ['subscribe', { topics: ['config'] }, 1])]
}

test('while a day is loaded, a change is refused in the engine’s words, which name the way out', async ({ page, engine }) => {
  // The loaded day as recorded; the refusal is a TEST MESSAGE, no recording holds one of the Studio.
  const day = between(recorded('player-day'), ['system.version'], ['player.control'])
  // The state of the engine is the loaded day's own, as the day was recorded.
  const shown = screen(PAUSED).filter((one) => (one.line as { op: string }).op !== 'system.status')
  await engine.play({ exchanges: [...day, ...shown, answered(RESUME, { reason_code: 'SESSION_LOADED', message: LOADED_WORDS, evidence: { operation: 'studio.resume', session: 'sample-day' } }), list(PAUSED)] })
  await signInToStudio(page)
  await tab(page, /Strategies/).click()
  await studio(page).getByRole('switch', { name: `Resume ${BOTH}` }).click()
  await expect(item(page, BOTH).getByRole('alert')).toContainText(LOADED_WORDS)
  await expect(page.getByRole('button', { name: 'Leave', exact: true }).first()).toBeVisible()
  await expect(item(page, BOTH).getByText('Paused', { exact: true })).toBeVisible()
})

test('subscribes anew after a sign-out and a new sign-in', async ({ page, engine }) => {
  await engine.play({ exchanges: [...start(RUNNING), ...signedInAgain(), ...screen(PAUSED)] })
  await signInToStudio(page)
  await page.getByRole('navigation', { name: 'Pages' }).getByRole('button', { name: 'Dashboard' }).click()
  await page.getByRole('button', { name: 'Sign out' }).click()
  await page.getByLabel('Password', { exact: true }).fill('a password of this test')
  await page.getByRole('button', { name: 'Sign In' }).click()
  await page.getByRole('navigation', { name: 'Pages' }).getByRole('button', { name: /Config/ }).click()
  await page.getByRole('navigation', { name: 'Settings sections' }).getByRole('button', { name: /Studio/ }).click()
  await tab(page, /Strategies/).click()
  await expect(item(page, BOTH).getByText('Paused', { exact: true })).toBeVisible()
})

test('shows no row of the session before while the new one has none yet', async ({ page, engine }) => {
  // TEST MESSAGE: the second subscription is refused.
  const refused: Exchange = { line: { op: 'subscribe', topics: ['studio'] }, answer: loaded, events: [] }
  const second = screen(PAUSED).filter((one) => !(one.line.topics ?? []).includes('studio') && one.line.op !== 'studio.definitions')
  await engine.play({ exchanges: [...start(RUNNING), ...signedInAgain(), ...second, refused] })
  await signInToStudio(page)
  await page.getByRole('navigation', { name: 'Pages' }).getByRole('button', { name: 'Dashboard' }).click()
  await page.getByRole('button', { name: 'Sign out' }).click()
  await page.getByLabel('Password', { exact: true }).fill('a password of this test')
  await page.getByRole('button', { name: 'Sign In' }).click()
  await page.getByRole('navigation', { name: 'Pages' }).getByRole('button', { name: /Config/ }).click()
  await page.getByRole('navigation', { name: 'Settings sections' }).getByRole('button', { name: /Studio/ }).click()
  await expect(studio(page).getByRole('alert')).toContainText('Your scanners and strategies could not be loaded.')
  await expect(studio(page).getByRole('list')).toHaveCount(0)
})

test('keeps the examples in a browser without the app',async ({ page }) => {
  await page.goto('/')
  await page.getByLabel('Password', { exact: true }).fill('secret')
  await page.getByRole('button', { name: 'Sign In' }).click()
  await page.getByRole('navigation', { name: 'Pages' }).waitFor()
  await page.goto('/#config?section=studio')
  await expect(studio(page).getByRole('list', { name: 'Scanners' }).getByRole('listitem')).toHaveCount(4)
  await expect(page.getByText('SIMULATED DATA')).toBeVisible()
  await expect(studio(page)).not.toContainText('Edit the rules')
})
