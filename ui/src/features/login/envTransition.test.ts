import { describe, expect, it } from 'vitest'
import { INITIAL_TRANSITION, transitionReducer, type EnvTransition, type TransitionEvent } from './envTransition'

const run = (events: TransitionEvent[], from: EnvTransition = INITIAL_TRANSITION) =>
  events.reduce(transitionReducer, from)
const ports = (paper: boolean, live: boolean): TransitionEvent => ({ type: 'ports', ports: { paper, live } })

describe('environment transition', () => {
  it('stays quiet while ports are steady', () => {
    const state = run([ports(true, false), ports(true, false), ports(true, false)])
    expect(state.active).toBe(false)
  })

  it('does not start from the very first probe', () => {
    expect(run([ports(false, false)]).active).toBe(false)
  })

  it('starts detecting when the open port closes and nothing else opens', () => {
    const state = run([ports(true, false), ports(false, false)])
    expect(state).toMatchObject({ active: true, from: 'paper', to: 'live', phase: 'detecting' })
  })

  it('goes straight to connecting when the other port opens at once', () => {
    const state = run([ports(false, true), ports(true, false)])
    expect(state).toMatchObject({ active: true, from: 'live', to: 'paper', phase: 'connecting' })
  })

  it('advances from detecting to connecting when the target port opens', () => {
    const state = run([ports(true, false), ports(false, false), ports(false, true)])
    expect(state).toMatchObject({ from: 'paper', to: 'live', phase: 'connecting' })
  })

  it('walks connecting → ready → finished and remembers the ports', () => {
    const connecting = run([ports(true, false), ports(false, true)])
    const done = run([{ type: 'advance' }, { type: 'finish' }], connecting)
    expect(done.active).toBe(false)
    expect(done.seen).toEqual({ paper: false, live: true })
  })

  it('treats a lost server as an environment switch when a port was open', () => {
    const state = run([ports(false, true), { type: 'server-lost' }])
    expect(state).toMatchObject({ active: true, from: 'live', to: 'paper', phase: 'detecting' })
  })

  it('ignores a lost server when no port was ever seen open', () => {
    expect(run([{ type: 'server-lost' }]).active).toBe(false)
  })

  it('moves to connecting when the server returns during detection', () => {
    const state = run([ports(true, false), { type: 'server-lost' }, { type: 'server-back' }])
    expect(state.phase).toBe('connecting')
  })

  it('ignores advance and finish when they do not apply', () => {
    expect(run([{ type: 'advance' }, { type: 'finish' }])).toEqual(INITIAL_TRANSITION)
  })
})
