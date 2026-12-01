import { Fragment } from 'react'
import type { HealthSnapshot, SymbolInfo } from '@/data/health'
import { Panel } from '@/shared/Panel'
import { formatPrice } from '../logic/format'
import { orderSymbols } from '../logic/prices'
import { priceAge } from '../logic/priceAge'
import styles from './PricesPanel.module.css'

const SCROLL_ABOVE = 10

const HUE: Readonly<Record<string, string>> = { ES: 'gold', NQ: 'gold', VIX: 'amber', IWM: 'orange', TQQQ: 'red', GLD: 'amber' }

/** VIX is coloured by what the level means; every other price is plain. */
function valueTone(symbol: string, value: number | null | undefined): string {
  if (value == null) return 'none'
  if (symbol !== 'VIX') return 'plain'
  return value > 25 ? 'bad' : value > 20 ? 'warn' : 'good'
}

function rowLabel(symbol: string, es: SymbolInfo | undefined): string {
  if (symbol === 'ES' && es?.front_month) return es.front_month
  return symbol === 'ES' || symbol === 'NQ' ? `/${symbol}` : symbol
}

function PriceRow({ symbol, data }: { symbol: string; data: HealthSnapshot['data'] }) {
  const value = data.prices[symbol]
  const age = priceAge(data.prices_meta?.[symbol])
  const es = data.symbols.ES
  const underlying = symbol === 'ES' && es?.option_underlying && es.option_underlying !== es.front_month ? es.option_underlying : null
  return (
    <Fragment>
      <tr>
        <td className={styles.symbol} data-hue={HUE[symbol] ?? 'default'}>{rowLabel(symbol, es)}</td>
        <td className={styles.value} data-tone={valueTone(symbol, value)}>{formatPrice(value)}</td>
        <td className={styles.age} data-tone={age.tone} title={age.title}>{age.text}</td>
      </tr>
      {underlying ? (
        <tr className={styles.underlying}>
          <td>└ 0DTE opts: {underlying}</td><td>(see chain ATM)</td><td />
        </tr>
      ) : null}
    </Fragment>
  )
}

export function PricesPanel({ data }: { data: HealthSnapshot['data'] }) {
  const symbols = orderSymbols(Object.keys(data.prices))
  return (
    <Panel title="📈 Prices">
      <div className={symbols.length > SCROLL_ABOVE ? styles.scroll : undefined}>
        <table className={styles.table}>
          <thead>
            <tr><th>SYMBOL</th><th>PRICE</th><th title="Time since this symbol's last real market-data tick">AGE</th></tr>
          </thead>
          <tbody>{symbols.map((symbol) => <PriceRow key={symbol} symbol={symbol} data={data} />)}</tbody>
        </table>
      </div>
    </Panel>
  )
}
