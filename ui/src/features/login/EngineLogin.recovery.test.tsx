// @vitest-environment jsdom
// The way back in with the recovery code (21 §5, M1-108): the code and a new password, and no session after it.
import { act } from 'react'
import { createRoot } from 'react-dom/client'
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { Accepted, SystemStatus } from '@/contract/types'
import type { Answer } from '@/data/bridge'
import type { OwnerEngine } from '@/data/owner'
import { EngineLogin } from './EngineLogin'
Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
const ends: (() => void)[] = []
afterEach(() => { ends.splice(0).forEach((end) => { end() }) })
const present: SystemStatus = { data_state: 'READY', owner: { state: 'PRESENT', earlier_install: false, setup_due: false } }
const accepted: Answer<Accepted> = { kind: 'answer', data: { command_id: 'c' } }
const WORDS = 'That recovery code is not right.'
const wrong: Answer<Accepted> = { kind: 'refused', refusal: { reason_code: 'SIGN_IN_REFUSED', message: WORDS, evidence: {} } }
async function mount(data: SystemStatus, recover: () => Promise<Answer<Accepted>> = () => Promise.resolve(accepted)) {
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null) // the backdrop; jsdom draws nothing
  const recovering = vi.fn(recover)
  const onSignedIn = vi.fn()
  const engine = {
    status: () => Promise.resolve({ kind: 'answer', data }),
    version: () => new Promise<never>(() => undefined),
    recover: recovering,
  } as unknown as OwnerEngine
  const container = document.body.appendChild(document.createElement('div'))
  const root = createRoot(container)
  ends.push(() => { act(() => { root.unmount() }); container.remove() })
  await act(async () => { root.render(<EngineLogin engine={engine} notice={null} leaving={null} onSignedIn={onSignedIn} />); await Promise.resolve() })
  return { container, recovering, onSignedIn }
}
async function type(view: ParentNode, id: string, value: string) {
  const field = view.querySelector<HTMLInputElement>(`#${id}`)
  if (field === null) throw new Error(`no field ${id}`)
  await act(async () => {
    // Past React's own setter, which would hide the change from it.
    Reflect.set(HTMLInputElement.prototype, 'value', value, field)
    field.dispatchEvent(new Event('input', { bubbles: true }))
    await Promise.resolve()
  })
}
const button = (view: ParentNode, name: string) =>
  Array.from(view.querySelectorAll('button')).find((one) => one.textContent === name)
const press = (view: ParentNode, name: string) =>
  act(async () => { button(view, name)?.click(); await Promise.resolve() })
const fill = async (view: ParentNode) => {
  await type(view, 'recovery-code', 'ABCD-EFGH')
  await type(view, 'password', 'a new password, long enough')
  await type(view, 'password-again', 'a new password, long enough')
}
const submit = (view: ParentNode) =>
  act(async () => { view.querySelector('form')?.requestSubmit(); await Promise.resolve() })
const FORGOT = 'Forgot your password?'
describe('the way back in on the sign-in card', () => {
  it.each([
    ['no owner', { data_state: 'READY' } satisfies SystemStatus, false],
    ['a first run', { data_state: 'READY', owner: { state: 'NONE', earlier_install: false, setup_due: false } } satisfies SystemStatus, false],
    ['a stored sign-in that is gone', { data_state: 'READY', owner: { state: 'SECRET_MISSING', earlier_install: false, setup_due: false } } satisfies SystemStatus, false],
    ['an owner', present, true],
  ])('is offered for %s: %s', async (_name, data, offered) => {
    const { container } = await mount(data)
    expect(button(container, FORGOT) !== undefined).toBe(offered)
  })
  it('asks for the code and the new password twice, and for no password', async () => {
    const { container } = await mount(present)
    await press(container, FORGOT)
    const ids = Array.from(container.querySelectorAll('input'), (field) => field.id)
    expect(ids).toEqual(['recovery-code', 'password', 'password-again'])
    expect(container.textContent).toContain('Type the recovery code you wrote down')
    expect(button(container, 'Set New Password')?.disabled).toBe(true)
    await type(container, 'recovery-code', 'ABCD-EFGH')
    await type(container, 'password', 'a new password, long enough')
    expect(button(container, 'Set New Password')?.disabled).toBe(true)
    await type(container, 'password-again', 'a new password, long enough')
    expect(button(container, 'Set New Password')?.disabled).toBe(false)
  })
  it('sends the code and both passwords, opens no session and goes back to the sign-in with a word of it', async () => {
    const { container, recovering, onSignedIn } = await mount(present)
    await press(container, FORGOT)
    await fill(container)
    await submit(container)
    expect(recovering).toHaveBeenCalledTimes(1)
    expect(recovering).toHaveBeenCalledWith('ABCD-EFGH', 'a new password, long enough', 'a new password, long enough')
    expect(onSignedIn).not.toHaveBeenCalled()
    expect(Array.from(container.querySelectorAll('input'), (field) => [field.id, field.value])).toEqual([['password', '']])
    expect(container.textContent).toContain('Your password is changed. Type the new one, then press Sign In.')
    expect(button(container, 'Sign In')).toBeDefined()
  })
  it('says what the engine said when it refuses, empties the fields and stays', async () => {
    const { container, onSignedIn } = await mount(present, () => Promise.resolve(wrong))
    await press(container, FORGOT)
    await fill(container)
    await submit(container)
    expect(container.querySelector('[role="alert"]')?.textContent).toBe(WORDS)
    expect(Array.from(container.querySelectorAll('input'), (field) => field.value)).toEqual(['', '', ''])
    expect(button(container, 'Set New Password')).toBeDefined()
    expect(onSignedIn).not.toHaveBeenCalled()
  })
  it('sends a recovery once, however often the button is pressed while it has no answer', async () => {
    const { container, recovering } = await mount(present, () => new Promise<never>(() => undefined))
    await press(container, FORGOT)
    await fill(container)
    await submit(container)
    await submit(container)
    expect(recovering).toHaveBeenCalledTimes(1)
    expect(button(container, 'Back to sign in')?.disabled).toBe(true)
  })
  it('goes back to the password with "Back to sign in", and sends nothing', async () => {
    const { container, recovering } = await mount(present)
    await press(container, FORGOT)
    await press(container, 'Back to sign in')
    expect(Array.from(container.querySelectorAll('input'), (field) => field.id)).toEqual(['password'])
    expect(container.textContent).not.toContain('Your password is changed')
    expect(recovering).not.toHaveBeenCalled()
  })
})
