// Canonical option identity (REQ-A-015): SYMBOL:YYYYMMDD:STRIKE:RIGHT.
// Broker identifiers are mappings, never identities.
import { fmtPx, parsePx, type Px } from './money'

export type Right = 'C' | 'P'

export interface Contract {
  symbol: string
  expiry: string // YYYYMMDD, exchange time zone
  strike: Px
  right: Right
}

export type ContractId = string

const ID = /^([A-Z]{1,6}):(\d{8}):(\d+(?:\.\d+)?):([CP])$/

export function formatStrike(strike: Px): string {
  return fmtPx(strike, 6).replace(/\.?0+$/, '')
}

export function formatContractId(c: Contract): ContractId {
  return `${c.symbol}:${c.expiry}:${formatStrike(c.strike)}:${c.right}`
}

export function parseContractId(id: string): Contract {
  const m = ID.exec(id)
  if (!m) throw new TypeError(`invalid ContractId "${id}"`)
  const [, symbol, expiry, strike, right] = m as unknown as [string, string, string, string, Right]
  return { symbol, expiry, strike: parsePx(strike), right }
}

/** Short display form: "SPX 5900C". */
export function contractShort(id: ContractId): string {
  const c = parseContractId(id)
  return `${c.symbol} ${formatStrike(c.strike)}${c.right}`
}

/** ExposureKey = venue:account:ContractId (05-canonical-identities). */
export function exposureKey(venue: string, account: string, contract: ContractId): string {
  return `${venue}:${account}:${contract}`
}
