import { describe, expect, it } from 'vitest'
import { failureMessage } from './useLoginForm'
import { suggestedEnvironment } from './useServerProbe'

describe('failureMessage', () => {
  it('uses the server message when there is one', () => {
    expect(failureMessage({ kind: 'http', status: 401, message: 'Account locked' })).toBe('Account locked')
  })

  it('falls back to the standard message for an empty one', () => {
    expect(failureMessage({ kind: 'http', status: 401, message: ' ' })).toBe('Invalid username or password')
  })

  it('explains an unreachable server', () => {
    expect(failureMessage({ kind: 'network' })).toBe('Cannot reach server. Check the application is running.')
  })
})

describe('suggestedEnvironment', () => {
  it('prefers the only open TWS port', () => {
    expect(suggestedEnvironment({ tws: { paper: true, live: false }, activeEnvironment: 'live' })).toBe('paper')
    expect(suggestedEnvironment({ tws: { paper: false, live: true }, activeEnvironment: 'paper' })).toBe('live')
  })

  it('uses the server environment when both or neither port is open', () => {
    expect(suggestedEnvironment({ tws: { paper: true, live: true }, activeEnvironment: 'live' })).toBe('live')
    expect(suggestedEnvironment({ tws: { paper: false, live: false }, activeEnvironment: 'paper' })).toBe('paper')
    expect(suggestedEnvironment({ tws: null, activeEnvironment: null })).toBeNull()
  })
})
