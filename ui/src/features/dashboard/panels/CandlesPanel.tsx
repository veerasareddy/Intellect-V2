import type { CandleStatus } from '@/data/health'
import { useInstruments } from '@/data/instruments'
import { Panel } from '@/shared/Panel'
import { candleFreshness, groupCandles } from '../logic/candles'
import { formatAge } from '../logic/format'
import styles from './CandlesPanel.module.css'

function Row({ row }: { row: CandleStatus }) {
  const age = formatAge(row.age_sec)
  return (
    <li className={styles.row}>
      <span className={styles.timeframe}><span className={styles.dot} data-state={candleFreshness(row)} />{row.timeframe}</span>
      <span className={styles.numbers}>
        <span className={styles.bars} data-empty={row.bars === 0}>{row.bars}</span>
        {age ? <span className={styles.age}>{age}</span> : null}
      </span>
    </li>
  )
}

export function CandlesPanel({ candles }: { candles: readonly CandleStatus[] }) {
  const { instruments } = useInstruments()
  const groups = groupCandles(candles, instruments.filter((i) => i.scannable).map((i) => i.symbol))
  return (
    <Panel title="🕯️ Candles" headerRight={<span className={styles.live}><span />WS LIVE</span>} bodyClassName={styles.body}>
      {groups.length === 0 ? <div className={styles.empty}>No candle data</div> : (
        <div className={styles.grid}>
          {groups.map((group) => (
            <section key={group.symbol}>
              <h3 className={styles.symbol}>{group.symbol}</h3>
              <ul className={styles.list}>{group.rows.map((row) => <Row key={row.timeframe} row={row} />)}</ul>
            </section>
          ))}
        </div>
      )}
    </Panel>
  )
}
