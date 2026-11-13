/**
 * Regression: with the server unreachable, the Manual page claimed the BROKER
 * was disconnected and trading not ready (2026-10-26). See serverReachability.ts.
 */
import { describe, it, expect, beforeEach } from 'vitest'
import { renderToStaticMarkup } from 'react-dom/server'
import {
  reportServerOk,
  reportServerFail,
  getServerReachability,
  _resetServerReachability,
} from '../live/serverReachability'
import { SafetyBar } from '../components/manual-orders/SafetyBar'

const disconnected = { killSwitch: false, brokerConnected: false, dryRun: false, ready: false, environment: 'paper' }

beforeEach(() => { _resetServerReachability() })

describe('server reachability', () => {
  it('one failed probe is a blip, two mean unreachable', () => {
    reportServerFail()
    expect(getServerReachability().reachable).toBe(true)
    reportServerFail()
    expect(getServerReachability().reachable).toBe(false)
  })
  it('the first answer makes it reachable again', () => {
    reportServerFail(); reportServerFail()
    reportServerOk(123)
    expect(getServerReachability()).toMatchObject({ reachable: true, consecutiveFailures: 0, lastOkAt: 123 })
  })
})

describe('SafetyBar', () => {
  it('says the server is unreachable instead of claiming the broker is down', () => {
    const html = renderToStaticMarkup(<SafetyBar status={disconnected} serverReachable={false} />)
    expect(html).toContain('SERVER UNREACHABLE')
    expect(html).not.toContain('>DISCONNECTED<')
    expect(html).not.toContain('NOT READY')
  })
  it('still reports a real broker disconnect when the server answers', () => {
    const html = renderToStaticMarkup(<SafetyBar status={disconnected} serverReachable />)
    expect(html).toContain('>DISCONNECTED<')
    expect(html).not.toContain('SERVER UNREACHABLE')
  })
})
