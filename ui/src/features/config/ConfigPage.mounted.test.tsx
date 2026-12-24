// @vitest-environment jsdom
// The mounted Config page, in a browser and inside the app: which value `backups.keep` shows, where
// a save of it goes, and what is said about it. The other settings stay with the page's own data.
import { act, type ReactNode } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest'
import type { Answer, TopicEvent } from '@/data/bridge'
import type { ConfigEngine } from '@/data/configEngine'
import type { SettingField, Settings } from '@/data/settings'
import type { Shell } from '@/shared/shell'
import type { ConfigOutcome, ConfigSection, ConfigSnapshot } from '@/contract/types'

const h = vi.hoisted(() => ({
  engine: null as ConfigEngine | null,
  review: vi.fn(),
  apply: vi.fn(),
  read: vi.fn(),
  fetch: vi.fn(),
}))
vi.mock('@/data/configEngine', async (original) => ({ ...(await original<object>()), configEngine: () => h.engine }))
vi.mock('@/shared/download', () => ({ downloadText: () => undefined }))
vi.mock('@/data/settings', () => ({
  fetchSettings: h.fetch,
  fetchHistory: () => Promise.resolve({ ok: true, data: { versions: [{ version: 1, saved_at: '2026-01-01T00:00:00Z', note: '', changes: 0, current: false, changed: [] }] } }),
  fetchBundle: () => Promise.resolve({ ok: true, data: { format: 'f', config_version: 1, exported_at: '', checksum: 'abc', values: {} } }),
  restoreVersion: () => Promise.resolve({ ok: true, data: { version: 2 } }),
  reviewChanges: h.review,
  applyChanges: h.apply,
  readBundle: h.read,
}))

Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
HTMLDialogElement.prototype.showModal = function showModal() { this.open = true }
HTMLDialogElement.prototype.close = function close() { this.open = false }

const field = (id: string, label: string, value: string): SettingField => ({
  id, template: id, section: 'system', item: null, item_label: null, item_kind: null, label, help: '', row_label: label, kind: 'number', unit: '', basic: true,
  value, default: '14', default_text: '14', min: null, max: null, range: '3–90', options: null, activation: 'HOT', activation_text: 'At once', req: '',
})
const settings: Settings = {
  generated_at: '2026-01-01T00:00:00Z', environment: 'paper', versions: { saved: 1, effective: 1, open_trades: [], saved_at: '2026-01-01T00:00:00Z' }, restart_pending: [],
  groups: [{ key: 'system', label: 'System', sections: [{ key: 'system', label: 'System & profile', icon: 'x', summary: '', total: 2 }] }],
  fields: [field('backups.keep', 'Backups kept', '11'), field('owner.session_hours', 'Stay signed in for', '5'), field('owner.display_name', 'Your name', '1')],
}
const shell: Shell = { current: 'config', items: [], params: new URLSearchParams(), go: () => undefined, username: 'o', signOut: () => undefined }
/** The page's own check: every change is fine, unless a test says which one is not. */
const reviewed = (errors: Readonly<Record<string, string>> = {}) => (changes: Record<string, unknown>) => Promise.resolve({
  ok: true,
  data: { can_apply: Object.keys(errors).length === 0, effects: {}, rows: Object.entries(changes).map(([id, to]) => ({ id, label: id, item_label: null, section: 'system', from: '5', to, activation_text: 'At once', error: errors[id] ?? null })) },
})

type Event = TopicEvent<ConfigSnapshot, ConfigOutcome>
const ok = <T,>(data: T): Answer<T> => ({ kind: 'answer', data })
const holds = (value: number): Answer<ConfigSection> => ok({ version: 1, values: { 'backups.keep': value }, waiting: [] })
const down: Answer<never> = { kind: 'bridge_error', message: 'ipc down' }
const applied: Event = { kind: 'delta', data: { state: 'APPLIED', version: 2, applied_ts_ns: 1, waiting: [] } }
const rejected: Event = { kind: 'delta', data: { state: 'REJECTED', reason_code: 'CONFIG_VALIDATION_FAILED', evidence: { problems: [{ field: 'backups.keep', problem: '2 is outside the bounds 3 to 90' }] } } }
const reason = '2 is outside the bounds 3 to 90 (CONFIG_VALIDATION_FAILED)'

function fakeEngine() {
  let listener: (event: Event) => void = () => undefined
  const engine = {
    value: 20,
    read: vi.fn(() => Promise.resolve(holds(engine.value))),
    saveDraft: vi.fn<ConfigEngine['saveDraft']>(() => Promise.resolve(ok({ draft_hash: 'h', command_id: 'a' }))),
    apply: vi.fn<ConfigEngine['apply']>(() => Promise.resolve(ok({ command_id: 'b' }))),
    watch: vi.fn<ConfigEngine['watch']>((next) => {
      listener = next
      return () => Promise.resolve()
    }),
    push: (event: Event) => act(async () => { listener(event); await Promise.resolve() }),
    /** The topic is in step. */
    snapshot: () => engine.push({ kind: 'snapshot', data: { version: 1, waiting: [] } }),
  }
  return engine
}

let container: HTMLElement
let root: Root
// The first load of the page takes seconds on a busy machine; no test should pay for it.
beforeAll(async () => { await import('./ConfigPage') }, 60_000)
beforeEach(() => {
  vi.resetModules() // the store lives as long as the module does
  h.engine = null
  h.review.mockReset().mockImplementation(reviewed())
  h.apply.mockReset().mockResolvedValue({ ok: true, data: { version: 12, at: '2026-01-01T15:00:00Z' } })
  h.read.mockReset()
  h.fetch.mockReset().mockResolvedValue({ ok: true, data: settings })
  container = document.body.appendChild(document.createElement('div'))
  root = createRoot(container)
})
afterEach(() => {
  act(() => { root.unmount() })
  container.remove()
})

const settle = () => act(async () => { await new Promise((resolve) => { setTimeout(resolve) }) })
const show = (node: ReactNode) => { act(() => { root.render(node) }) }
async function mount() {
  // Both are imported after the reset, so that the page reads the context that is provided here.
  const [{ ConfigPage }, { ShellContext }] = await Promise.all([import('./ConfigPage'), import('@/shared/shell')])
  show(<ShellContext.Provider value={shell}><ConfigPage /></ShellContext.Provider>)
  await settle()
}
async function inside() {
  const engine = fakeEngine()
  h.engine = engine
  await mount()
  await engine.snapshot()
  return engine
}

const input = (label: string) => {
  const found = container.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)
  if (!found) throw new Error(`no input ${label}`)
  return found
}
const keep = () => input('Backups kept')
const button = (name: RegExp, within: ParentNode = container) => [...within.querySelectorAll('button')].find((b) => name.test(b.textContent))
const press = async (name: RegExp, within?: ParentNode) => {
  const found = button(name, within)
  if (!found) throw new Error(`no button ${String(name)}`)
  act(() => { found.click() })
  await settle()
}
function type(element: HTMLInputElement | HTMLTextAreaElement, value: string) {
  const prototype = element instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype
  act(() => {
    Object.getOwnPropertyDescriptor(prototype, 'value')?.set?.call(element, value)
    element.dispatchEvent(new window.Event('input', { bubbles: true }))
  })
}
const text = () => container.textContent
const rowElement = () => keep().closest<HTMLElement>('[data-edited]') ?? container
const row = () => rowElement().textContent
const dialog = () => container.querySelector<HTMLDialogElement>('[aria-labelledby="review-title"]')
const review = () => dialog()?.textContent ?? ''
const note = () => dialog()?.querySelector('input') ?? null
/** What is said as a problem, and what as news. */
const said = (role: 'alert' | 'status') => [...container.querySelectorAll(`[role="${role}"]`)].map((e) => e.textContent).join('|')
/** The line under the row that says where its value stands, with the tone it is shown in. */
const rowNote = () => rowElement().querySelector('[role="status"]')?.className ?? ''
const escape = () => { act(() => { dialog()?.dispatchEvent(new window.Event('cancel', { cancelable: true })) }) }
async function save(value: string) {
  type(keep(), value)
  await press(/^Review & save/)
  await press(/^Save and apply/)
}
/** A bundle that holds another value of the setting and of one more. */
async function load(value: string) {
  h.read.mockResolvedValue({ ok: true, data: { changes: { 'backups.keep': value, 'owner.session_hours': '7' }, skipped: [], count: 2 } })
  await press(/^Import$/)
  const bundle = container.querySelector('textarea')
  if (!bundle) throw new Error('no bundle text')
  type(bundle, '{}')
  await press(/^Read the bundle/)
}
async function restoreAndExport() {
  await press(/^Export$/)
  const exported = text()
  await press(/^History$/)
  const history = text()
  await press(/^Restore$/, container.querySelector('[aria-labelledby="history-title"]') ?? container)
  const confirm = [...container.querySelectorAll('dialog')].find((d) => d.textContent.includes('Restore version 1?'))
  await press(/^Restore$/, confirm)
  return { exported, history, restored: text() }
}

describe('in a browser', () => {
  it('is the page as it was: the value and the save are the page’s own', async () => {
    await mount()
    expect(keep().value).toBe('11')
    expect(keep().disabled).toBe(false)
    type(keep(), '15')
    await press(/^Review & save/)
    expect(note()).not.toBeNull()
    await press(/^Save and apply/)
    expect(h.review).toHaveBeenCalledWith({ 'backups.keep': '15' })
    expect(h.apply).toHaveBeenCalledWith({ 'backups.keep': '15' }, '')
    expect(text()).toContain('✓ Saved as version 12, confirmed by the engine at')
    expect(text()).not.toContain('is not part of it')
    expect(text()).not.toContain('engine,')
    expect(row()).not.toContain('the engine')
    expect(row()).not.toContain('No backups are made yet')
  })

  it('takes a bundle, restores, exports and lists the history without a word of the engine', async () => {
    await mount()
    await load('25')
    expect(keep().value).toBe('25')
    expect(text()).toContain('Read 2 changes from the bundle. Review & save to apply them.')
    const { exported, history, restored } = await restoreAndExport()
    for (const seen of [exported, history, restored]) expect(seen).not.toMatch(/Backups kept (was|is)|Changes of Backups kept/)
    expect(restored).toContain('Your unsaved edits are still here.')
  })
})

describe('inside the app: the value', () => {
  it('shows “—”, not the page’s value, until the engine gives one', async () => {
    const engine = fakeEngine()
    let give: (answer: Answer<ConfigSection>) => void = () => undefined
    engine.read.mockImplementation(() => new Promise((resolve) => { give = resolve }))
    h.engine = engine
    await mount()
    expect(keep().value).toBe('—')
    expect(keep().disabled).toBe(true)
    expect(row()).toContain('Reading the value from the engine…')
    expect(rowNote()).toContain('why')
    expect(row()).not.toContain('Use the default')
    expect(button(/^Try again/)).toBeUndefined()
    expect(input('Stay signed in for').disabled).toBe(false)
    expect(input('Stay signed in for').value).toBe('5')
    await act(async () => { give(holds(20)); await Promise.resolve() })
    expect(keep().value).toBe('20')
    expect(keep().disabled).toBe(false)
    expect(row()).not.toContain('Reading')
    expect(row()).toContain('Use the default')
    expect(row()).toContain('The engine holds 20. No backups are made yet.')
    expect(rowNote()).toContain('why')
  })

  it('names the value the engine holds under a typed one, and never says that one is saved', async () => {
    await inside()
    type(keep(), '15')
    expect(row()).toContain('The engine holds 20. No backups are made yet.')
    expect(row()).not.toMatch(/saved/i)
  })

  it('says why the value is missing, or may be old, and offers to try again', async () => {
    const engine = await inside()
    await engine.push({ kind: 'stale' })
    expect(row()).toContain('This value may be out of date. Changes were missed on the way.')
    expect(rowNote()).toContain('warn')
    expect(keep().disabled).toBe(false)
    engine.read.mockResolvedValue(down)
    await engine.snapshot()
    expect(keep().value).toBe('—')
    expect(keep().disabled).toBe(true)
    expect(row()).toContain('The engine’s value is not known. ipc down')
    await engine.push({ kind: 'stale' })
    expect(row()).toContain('The engine’s value is not known. ipc down')
    engine.read.mockResolvedValue(holds(21))
    await press(/^Try again/, rowElement())
    expect(keep().value).toBe('21')
  })

  it('offers to try again after a failed subscription, and follows the topic anew', async () => {
    const engine = await inside()
    await engine.push(down)
    await press(/^Try again/, rowElement())
    expect(engine.watch).toHaveBeenCalledTimes(2)
  })

  it('keeps Undo while the row is locked, so that no edit is stuck', async () => {
    const engine = await inside()
    type(keep(), '15')
    engine.read.mockResolvedValue(down)
    await engine.snapshot()
    expect(keep().disabled).toBe(true)
    await press(/^Review & save/)
    expect(review()).toContain('Backups kept—15At once')
    escape()
    await press(/^Undo$/, rowElement())
    expect(text()).toContain('No unsaved edits')
  })

  it('ends an edit when the engine holds that value, and then has nothing left to save', async () => {
    const engine = await inside()
    type(keep(), '15')
    await press(/^Review & save/)
    engine.value = 15
    await engine.snapshot()
    await settle()
    expect(text()).toContain('No unsaved edits')
    expect(review()).toContain('Nothing is left to save.')
    expect(button(/^Save and apply/)?.disabled).toBe(true)
  })
})

describe('inside the app: a save', () => {
  it('goes to the engine only, and is said to be saved only after the engine said so', async () => {
    const engine = await inside()
    type(keep(), '15')
    await press(/^Review & save/)
    expect(review()).toContain('Backups kept is saved by the engine.')
    expect(review()).not.toContain('checks this value')
    expect(review()).toContain('Backups kept2015At once')
    expect(note()).toBeNull()
    await press(/^Save and apply/)
    expect(dialog()?.open).toBe(false)
    expect(h.review).not.toHaveBeenCalled()
    expect(h.apply).not.toHaveBeenCalled()
    expect(engine.saveDraft).toHaveBeenCalledWith(15)
    expect(engine.apply).toHaveBeenCalledWith('h')
    expect(said('status')).toContain('Backups kept: the engine has received 15 and has not confirmed yet that it is saved.')
    expect(text()).not.toContain('was saved by the engine')
    expect(text()).not.toContain('✓ Saved')
    expect(keep().value).toBe('15')
    expect(keep().disabled).toBe(true)
    expect(row()).toContain('Locked while the engine answers for the last save.')
    expect(button(/^Undo$/, rowElement())).toBeDefined()
    expect(text()).toContain('1 unsaved edit')
    engine.value = 16 // what the engine holds is what is shown, whatever was typed
    await engine.push(applied)
    await settle()
    expect(said('status')).toContain('Backups kept: 15 was saved by the engine (its version 2).')
    expect(text()).not.toContain('holds 15')
    expect(said('alert')).toBe('')
    expect(keep().value).toBe('16')
    expect(text()).toContain('No unsaved edits')
    await press(/^✕$/)
    expect(text()).not.toContain('was saved by the engine')
  })

  it('takes the applied edit away also when the value cannot be read again', async () => {
    const engine = await inside()
    await save('15')
    engine.read.mockResolvedValue(down)
    await engine.push(applied)
    await settle()
    expect(text()).toContain('No unsaved edits')
  })

  it('shows a refusal with its reason on the row and above, and keeps the edit until it changes', async () => {
    const engine = await inside()
    await save('2')
    expect(engine.saveDraft).toHaveBeenCalledWith(2)
    await engine.push(rejected)
    expect(said('alert')).toContain(`Backups kept: 2 was refused by the engine. ${reason}`)
    expect(row()).toContain(reason)
    expect(keep().value).toBe('2')
    expect(keep().getAttribute('aria-invalid')).toBe('true')
    type(keep(), '30')
    expect(text()).not.toContain('refused by the engine')
    expect(row()).not.toContain(reason)
  })

  it('puts the refusal away with Undo', async () => {
    const engine = await inside()
    await save('2')
    await engine.push(rejected)
    await press(/^Undo$/, rowElement())
    expect(text()).not.toContain('refused by the engine')
  })

  it('keeps the refusal when something else is typed or saved', async () => {
    const engine = await inside()
    await save('2')
    await engine.push(rejected)
    type(input('Stay signed in for'), '7')
    expect(text()).toContain('refused by the engine')
    expect(row()).toContain('outside the bounds')
    await press(/^Undo$/, rowElement())
    await save('15')
    await engine.push(applied)
    await settle()
    type(input('Stay signed in for'), '8')
    await press(/^Review & save/)
    await press(/^Save and apply/)
    expect(text()).toContain('15 was saved by the engine')
  })

  it('shows a bridge error and applies nothing', async () => {
    const engine = await inside()
    engine.saveDraft.mockResolvedValue(down)
    await save('15')
    expect(said('alert')).toContain('Backups kept: this save of “15” changed nothing. Nothing was applied: ipc down')
    expect(row()).not.toContain('ipc down')
    expect(keep().getAttribute('aria-invalid')).toBe('false')
    expect(engine.apply).not.toHaveBeenCalled()
    expect(keep().value).toBe('15')
    expect(text()).toContain('1 unsaved edit')
    await press(/^✕$/)
    expect(text()).not.toContain('changed nothing')
  })

  it('names an empty field as “” when it sends nothing', async () => {
    const engine = await inside()
    await save('')
    expect(said('alert')).toContain('Backups kept: this save of “” changed nothing. Nothing was sent: “” is not a whole number.')
    expect(engine.saveDraft).not.toHaveBeenCalled()
  })

  it('says that it is not known whether it was saved, beside the engine’s value', async () => {
    const engine = await inside()
    engine.apply.mockResolvedValue(down)
    await save('15')
    expect(said('alert')).toContain('Backups kept: it is not known whether 15 was saved. The engine’s value now: 20. ipc down')
    expect(text()).not.toContain('was saved by the engine')
    expect(text()).not.toContain('✓')
    engine.read.mockResolvedValue(down)
    await engine.snapshot()
    expect(said('alert')).toContain('it is not known whether 15 was saved. The engine’s value now: —.')
    await press(/^✕$/)
    expect(text()).not.toContain('it is not known')
  })

  it('keeps what was typed after a save that was not confirmed, when its outcome comes late', async () => {
    const engine = await inside()
    engine.apply.mockResolvedValue(down)
    await save('15')
    type(keep(), '30')
    await engine.push(applied)
    await settle()
    expect(text()).toContain('15 was saved by the engine')
    expect(keep().value).toBe('30')
    expect(text()).toContain('1 unsaved edit')
  })

  it('marks the row with a late refusal only while the edit is what was sent', async () => {
    const engine = await inside()
    engine.apply.mockResolvedValue(down)
    await save('2')
    type(keep(), '30')
    await engine.push(rejected)
    expect(text()).toContain('2 was refused by the engine')
    expect(row()).not.toContain(reason)
    expect(keep().getAttribute('aria-invalid')).toBe('false')
  })

  it('follows the topic once and keeps the notice when the page is left and opened again', async () => {
    const engine = await inside()
    engine.saveDraft.mockImplementation(() => new Promise(() => undefined))
    await save('15')
    expect(said('status')).toContain('Backups kept: sending 15 to the engine…')
    act(() => { root.unmount() })
    root = createRoot(container)
    await mount()
    expect(engine.watch).toHaveBeenCalledTimes(1)
    expect(said('status')).toContain('Backups kept: sending 15 to the engine…')
  })

  it('takes no second save while the first waits', async () => {
    const engine = await inside()
    await save('15')
    await press(/^Review & save/)
    expect(review()).toContain('The last save of Backups kept still waits for the engine.')
    expect(button(/^Save and apply/)?.disabled).toBe(true)
    expect(engine.saveDraft).toHaveBeenCalledTimes(1)
  })
})

describe('inside the app: a save with other settings', () => {
  it('sends each part to its own side, and no receipt speaks for the engine’s', async () => {
    const engine = await inside()
    type(input('Stay signed in for'), '7')
    type(input('Your name'), '2')
    type(keep(), '2')
    await press(/^Review & save/)
    expect(h.review).toHaveBeenLastCalledWith({ 'owner.session_hours': '7', 'owner.display_name': '2' })
    expect(review()).toContain('2 changes, saved together as one new version.')
    expect(review()).toContain('Backups kept is saved by the engine on its own, after them: one can be saved and the other refused. The engine checks this value only when it is saved.')
    expect(note()).not.toBeNull()
    await press(/^Save and apply/)
    expect(h.apply).toHaveBeenCalledWith({ 'owner.session_hours': '7', 'owner.display_name': '2' }, '')
    expect(h.fetch).toHaveBeenCalledTimes(2) // the receipt has the page read its settings again
    await engine.push(rejected)
    expect(text()).toContain('✓ Saved as version 12. Backups kept is not part of it')
    expect(text()).not.toContain('confirmed by the engine at')
    expect(text()).toContain('2 was refused by the engine.')
    expect(text()).toContain('1 unsaved edit')
    expect(keep().value).toBe('2')
  })

  it('sends nothing to the engine when the page’s own part is refused', async () => {
    const engine = await inside()
    h.apply.mockResolvedValue({ ok: false, failure: { kind: 'network' } })
    type(input('Stay signed in for'), '7')
    await save('15')
    expect(engine.saveDraft).not.toHaveBeenCalled()
  })

  it('does not close on Escape while the page’s own part is saving', async () => {
    await inside()
    h.apply.mockReturnValue(new Promise(() => undefined))
    type(input('Stay signed in for'), '7')
    await save('15')
    escape()
    expect(dialog()?.open).toBe(true)
  })

  it('keeps Save blocked after the page’s own part was refused', async () => {
    await inside()
    h.apply.mockResolvedValue({ ok: false, failure: { kind: 'http', status: 422, message: 'Refused', evidence: { errors: { 'owner.session_hours': 'too long' } } } })
    type(input('Stay signed in for'), '7')
    await save('15')
    expect(review()).toContain('too long')
    expect(button(/^Save and apply/)?.disabled).toBe(true)
  })

  it('clears the old problems and banner and closes the review once it is saved', async () => {
    await inside()
    h.review.mockImplementationOnce(reviewed({ 'owner.session_hours': 'too long' }))
    await load('25')
    await press(/^Review & save/)
    expect(button(/^Save and apply/)?.disabled).toBe(true)
    escape()
    expect(dialog()?.open).toBe(false)
    expect(input('Stay signed in for').closest('[data-edited]')?.textContent).toContain('too long')
    expect(text()).toContain('from the bundle')
    await press(/^Review & save/)
    await press(/^Save and apply/)
    expect(dialog()?.open).toBe(false)
    expect(text()).not.toContain('too long')
    expect(text()).not.toContain('from the bundle')
  })

  it('does not read the page’s settings again when the engine alone saves', async () => {
    await inside()
    await save('15')
    expect(h.fetch).toHaveBeenCalledTimes(1)
  })

  it('takes the older receipt away when the engine alone saves', async () => {
    await inside()
    type(input('Stay signed in for'), '7')
    await press(/^Review & save/)
    await press(/^Save and apply/)
    expect(text()).toContain('✓ Saved as version 12, confirmed by the engine at')
    expect(text()).not.toContain('is not part of it')
    await save('15')
    expect(text()).not.toContain('✓ Saved as version 12')
  })
})

describe('inside the app: what the page’s own tools do not cover', () => {
  it('leaves the setting out of a bundle, says so, and keeps what was typed', async () => {
    await inside()
    type(keep(), '15')
    await load('25')
    expect(keep().value).toBe('15')
    expect(input('Stay signed in for').value).toBe('7')
    expect(text()).toContain('Read 1 changes from the bundle. Review & save to apply them. Backups kept is not taken from a bundle.')
  })

  it('says so at export, in the history and after a restore', async () => {
    await inside()
    const { exported, history, restored } = await restoreAndExport()
    expect(exported).toContain('with its checksum abc. Its value for Backups kept is not the engine’s.')
    expect(history).toContain('Open a version to see what it changed. Changes of Backups kept are not listed here.')
    expect(restored).toContain('Your unsaved edits are still here. Backups kept was not changed.')
  })
})

describe('a locked control', () => {
  it.each(['toggle', 'select'] as const)('cannot be changed: %s', async (kind) => {
    const { Control } = await import('./parts/Control')
    const changed = vi.fn()
    show(<Control f={{ ...field('a.b', 'A', 'x'), kind, options: [{ value: 'x', label: 'X' }] }} value="x" invalid={false} disabled onChange={changed} />)
    expect(container.querySelector<HTMLButtonElement>('button, select')?.disabled).toBe(true)
  })
})
