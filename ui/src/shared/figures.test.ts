import { describe, expect, it } from 'vitest'
import type { Venue } from '@/contract/types'
import { amountSign, brokerConnected, amountText, noBrokerLinked, priceNumber, priceWritten, profitText, toneOfSign, venueName, winText } from './figures'

const usd = (amount: string) => ({ amount, currency: 'USD' })

describe('the figures of the engine', () => {
  it('writes an amount with its currency, and "—" for none', () => {
    expect(amountText(usd('116.70211'))).toBe('+$116.70')
    expect(amountText(usd('-40'), false)).toBe('-$40.00')
    expect(amountText(null)).toBe('—')
    expect([amountSign(usd('-1')), amountSign(usd('0')), amountSign(null)]).toEqual([-1, 0, null])
    expect([toneOfSign(1), toneOfSign(-1), toneOfSign(0), toneOfSign(null)]).toEqual(['good', 'bad', 'muted', 'muted'])
  })
  it('keeps every decimal of a price that says something, and reads no word as a number', () => {
    expect(priceWritten('5.875', 'USD')).toBe('$5.875')
    expect(priceWritten('4.7000', 'USD')).toBe('$4.70')
    expect(priceWritten('4.7', null)).toBe('4.70')
    expect(priceWritten('MKT', 'USD')).toBe('—')
    expect(priceWritten(null, 'USD')).toBe('—')
    expect([priceNumber('-1.5'), priceNumber('1,5'), priceNumber('')]).toEqual([-1.5, null, null])
  })
  it('writes a win rate from a share, and says why a profit factor has no value', () => {
    expect(winText('0.6667')).toBe('66.7%')
    expect(winText(null)).toBe('—')
    expect(profitText({ profit_factor: '2.719', avg_win: usd('1'), avg_loss: usd('-1') })).toBe('2.72')
    expect(profitText({ profit_factor: null, avg_win: usd('1'), avg_loss: null })).toBe('no losses')
    expect(profitText({ profit_factor: null, avg_win: null, avg_loss: null })).toBe('—')
    expect(profitText(null)).toBe('—')
    expect(profitText({ profit_factor: null, avg_win: usd('1'), avg_loss: usd('-1') })).toBe('—')
    expect(venueName('tastytrade')).toBe('Tastytrade')
  })
  it('is connected when a broker is, and never because of the simulator', () => {
    const venue = (id: Venue['id'], state: Venue['state']): Venue => ({ id, state, accounts: [] })
    expect(brokerConnected([])).toBe(false)
    expect(brokerConnected([venue('sim', 'READY')])).toBe(false)
    expect(brokerConnected([venue('ibkr', null), venue('tastytrade', 'READY')])).toBe(true)
    expect(brokerConnected([venue('ibkr', 'DOWN'), venue('sim', 'READY')])).toBe(false)
  })
  it('says that no broker is linked only when neither broker has a state, whatever the simulator does', () => {
    const venue = (id: Venue['id'], state: Venue['state']): Venue => ({ id, state, accounts: [] })
    expect(noBrokerLinked([venue('ibkr', null), venue('tastytrade', null)])).toBe(true)
    expect(noBrokerLinked([venue('ibkr', null), venue('tastytrade', null), venue('sim', 'READY')])).toBe(true)
    expect(noBrokerLinked([venue('ibkr', 'DOWN'), venue('tastytrade', null)])).toBe(false)
    expect(noBrokerLinked([venue('ibkr', null), venue('tastytrade', 'READY')])).toBe(false)
  })
})
