import type { SymbolInfo } from '@/data/health'
import { currencyOf, useInstruments } from '@/data/instruments'
import { Panel } from '@/shared/Panel'
import { DeltaCard } from './DeltaCard'
import styles from './ChainPanel.module.css'

const FUTURES = ['ES', 'NQ']
const EQUITY = ['SPX', 'SPY', 'QQQ']

const marker = (symbol: string): string => (FUTURES.includes(symbol) ? '🟡' : EQUITY.includes(symbol) ? '🔵' : '🟢')

function Stats({ info }: { info: SymbolInfo }) {
  const stats: readonly (readonly [string, string])[] = [
    ['Strikes', `${String(info.strikes)}${info.strike_range ? ` (${info.strike_range})` : ''}`],
    ['Greeks', `${String(info.greeks_count)}${info.greeks_range ? ` (${info.greeks_range})` : ''}`],
    ['ATM', info.atm_band?.atm ? `${String(info.atm_band.atm)} ${info.atm_band.ready ? '✓' : '…'}` : '—'],
  ]
  return (
    <div className={styles.stats}>
      {stats.map(([k, v]) => <div key={k} className={styles.stat}><div className={styles.statKey}>{k}</div><div className={styles.statValue}>{v}</div></div>)}
    </div>
  )
}

function ChainBar({ symbol, chain }: { symbol: string; chain: SymbolInfo }) {
  const label = symbol === 'ES' && chain.front_month ? chain.front_month : symbol
  const optionsOn = symbol === 'ES' && chain.option_underlying && chain.option_underlying !== chain.front_month
  return (
    <div className={styles.bar}>
      <span>{label}</span>
      {optionsOn ? <span className={styles.underlying}>(opts: {chain.option_underlying})</span> : null}
      <span className={styles.meta}>{chain.trading_class ?? ''} · exp {chain.expiry ?? '—'}</span>
      <span className={styles.loaded} data-ok={chain.chain_loaded}>{chain.chain_loaded ? '✓ LOADED' : '✗ NO CHAIN'}</span>
    </div>
  )
}

export function ChainPanel({ symbol, info }: { symbol: string; info: SymbolInfo | undefined }) {
  const chain = info ?? { chain_loaded: false, greeks_count: 0, strikes: 0 }
  const currency = currencyOf(useInstruments().instruments, symbol)
  return (
    <Panel title={`${marker(symbol)} ${symbol} Options Chain`} headerRight={<span className={styles.class}>{chain.trading_class ?? ''}</span>} bodyClassName={styles.body}>
      <ChainBar symbol={symbol} chain={chain} />
      <Stats info={chain} />
      <div className={styles.cards}>
        <DeltaCard side="C" leg={chain.delta50?.C} info={chain} currency={currency} />
        <DeltaCard side="P" leg={chain.delta50?.P} info={chain} currency={currency} />
      </div>
    </Panel>
  )
}
