import { describe, expect, it } from 'vitest'
import { failureText } from './failureText'
describe('failureText', () => {
  it('names the reason code of a refusal, and says nothing changed when the engine cannot be reached', () => {
    expect(failureText({ kind: 'http', status: 404, message: 'Order is not working', reasonCode: 'ORDER_NOT_WORKING' })).toBe('Order is not working (ORDER_NOT_WORKING)')
    expect(failureText({ kind: 'http', status: 500, message: 'Server error' })).toBe('Server error')
    expect(failureText({ kind: 'network' })).toContain('Nothing was changed')
    expect(failureText({ kind: 'invalid', message: 'x' })).toContain('Check the list')
  })
})
