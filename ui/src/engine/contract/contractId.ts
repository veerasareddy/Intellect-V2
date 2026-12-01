// Canonical option identity (REQ-A-015, 05 §1 and §1b):
//   CLASS:UNDERLYING:YYYYMMDD:STRIKE:RIGHT        V2.0 US namespace, no prefix, permanently
//   MIC/CLASS:UNDERLYING:YYYYMMDD:STRIKE:RIGHT    every other market, always prefixed
// Broker identifiers are mappings, never identities. The text never depends on what else exists.
import type { Instrument } from './instrument'
import { fmtPx, parsePx, type Px } from './money'

export type Right = 'C' | 'P'

/** ISO 10383 market identifier code. */
export type MarketId = string

/** The typed identity of an option. `market` is null for the unprefixed V2.0 US namespace. */
export interface ContractKey {
  market: MarketId | null
  optionClass: string // listed product code: SPXW, SPY, EW, QN1
  underlying: string // InstrumentId, or ROOT.YYYYMM for a future: SPX, ES.202612
  expiry: string // YYYYMMDD in the market's exchange time zone
  strike: Px
  right: Right
}

export interface Contract extends ContractKey {
  /** The instrument root of the underlying ("ES" for "ES.202612"). Derived, never part of the identity. */
  symbol: string
}

export type ContractId = string

const ID = /^(?:([A-Z]{4})\/)?([A-Z0-9]{1,6}):([A-Z]{1,6}(?:\.\d{6})?):(\d{8}):(\d+(?:\.\d+)?):([CP])$/

export function formatStrike(strike: Px): string {
  return fmtPx(strike, 6).replace(/\.?0+$/, '')
}

export function formatContractId(c: ContractKey): ContractId {
  const prefix = c.market === null ? '' : `${c.market}/`
  return `${prefix}${c.optionClass}:${c.underlying}:${c.expiry}:${formatStrike(c.strike)}:${c.right}`
}

export function parseContractId(id: string): Contract {
  const m = ID.exec(id)
  if (!m) throw new TypeError(`invalid ContractId "${id}"`)
  const [, market, optionClass, underlying, expiry, strike, right] = m as unknown as [string, string | undefined, string, string, string, string, Right]
  return { market: market ?? null, optionClass, underlying, expiry, strike: parsePx(strike), right, symbol: underlying.split('.')[0] ?? underlying }
}

/** The identity of one strike of an instrument's series, built from the registry and never from strings. */
export function contractFor(inst: Pick<Instrument, 'optionClass' | 'underlying' | 'identityPrefix'>, expiry: string, strike: Px, right: Right): ContractId {
  return formatContractId({ market: inst.identityPrefix, optionClass: inst.optionClass, underlying: inst.underlying, expiry, strike, right })
}

/** Short display form: "SPX 5900C". */
export function contractShort(id: ContractId): string {
  const c = parseContractId(id)
  return `${c.symbol} ${formatStrike(c.strike)}${c.right}`
}

/** ExposureKey = venue:environment:account:ContractId (05 §1). Environment is part of the identity. */
export function exposureKey(venue: string, environment: 'paper' | 'live', account: string, contract: ContractId): string {
  return `${venue}:${environment}:${account}:${contract}`
}
