import type { HealthSnapshot } from '@/data/health'
import { useInstruments } from '@/data/instruments'
import { Panel } from '@/shared/Panel'
import { useCssVar } from '@/shared/useCssVar'
import { formatPrice } from '../logic/format'
import { Sparkline } from './Sparkline'
import styles from './InstrumentPanel.module.css'

const FALLBACK: Readonly<Record<string, { color: string; description: string }>> = {
  ES: { color: '#c9a84c', description: 'ES Futures (CME)' },
  SPX: { color: '#60a5fa', description: 'SPX Index (CBOE)' },
  NQ: { color: '#3b82f6', description: 'NQ Futures (CME)' },
  SPY: { color: '#8b5cf6', description: 'SPY ETF (ARCA)' },
  QQQ: { color: '#ec4899', description: 'QQQ ETF (NASDAQ)' },
  IWM: { color: '#f97316', description: 'IWM Russell 2000 ETF (ARCA)' },
}

export function InstrumentPanel({ data }: { data: HealthSnapshot['data'] }) {
  const { instruments } = useInstruments()
  const symbol = data.instrument.configured_trade ?? data.instrument.primary_trade
  const registry = instruments.find((i) => i.symbol === symbol)
  const meta = registry
    ? { color: registry.color, description: `${registry.symbol} ${registry.name} (${registry.exchange})` }
    : (FALLBACK[symbol] ?? { color: '#c9a84c', description: symbol })

  const price = data.prices[symbol] ?? data.prices.ES ?? 0
  const symbolRef = useCssVar<HTMLDivElement>('--accent', meta.color)
  const open = data.es_2m_closes[0] ?? price
  const changePct = open > 0 ? ((price - open) / open) * 100 : 0
  const scanners = data.strategy_scanners.filter((s) => s.toUpperCase().startsWith(`${symbol}_`) || s.toUpperCase().includes(`${symbol}-`)).length

  return (
    <Panel title="🎯 Trading Instrument" bodyClassName={styles.body}>
      <div className={styles.grid}>
        <div className={styles.info}>
          <div ref={symbolRef} className={styles.symbol}>{symbol}</div>
          <div className={styles.description}>{meta.description}</div>
          <div className={styles.price}>{formatPrice(price)}</div>
          {changePct !== 0 ? <div className={styles.change} data-up={price >= open}>{price >= open ? '▲' : '▼'} {Math.abs(changePct).toFixed(2)}%</div> : null}
          <div className={styles.description}>{scanners} scanners</div>
        </div>
        <div className={styles.chart}>
          <div className={styles.chartHead}><span>{symbol} 2m trend</span><span>{data.es_2m_closes.length} bars</span></div>
          <div className={styles.canvas}>
            {data.es_2m_closes.length > 0 ? <Sparkline values={data.es_2m_closes} timestamps={data.es_2m_timestamps} /> : <div className={styles.none}>No chart data</div>}
          </div>
        </div>
      </div>
    </Panel>
  )
}
