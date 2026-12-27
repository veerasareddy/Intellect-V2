import { useId } from 'react'
import type { Statistics } from '@/contract/types'
import { signedWritten } from '@/shared/decimal'
import { growthGeometry } from '@/shared/growth'
import { Panel } from '@/shared/Panel'
import styles from './EquityCurve.module.css'

const WIDTH = 560
const HEIGHT = 140
const PAD = 6

/** Cumulative net result trade by trade, from nothing, as the engine adds it. The dashed line is zero. */
export function EquityCurve({ curve, currency }: { curve: Statistics['curve']; currency: string | null }) {
  const gradient = useId()
  const values = curve.map((p) => Number(p.total))
  const geometry = growthGeometry([0, ...values], WIDTH, HEIGHT, PAD)
  const last = curve[curve.length - 1]?.total ?? null
  const good = Number(last ?? 0) >= 0
  return (
    <Panel title="Cumulative P&L" headerRight={last === null ? null : <span className={styles.now} data-tone={good ? 'good' : 'bad'}>{signedWritten(last)} {currency}</span>}>
      {geometry ? (
        <svg className={styles.svg} viewBox={`0 0 ${String(WIDTH)} ${String(HEIGHT)}`} preserveAspectRatio="none" role="img" data-tone={good ? 'good' : 'bad'} aria-label={`Cumulative P&L over ${String(values.length)} closed trades`}>
          <defs><linearGradient id={gradient} x1="0" y1="0" x2="0" y2="1"><stop offset="0%" className={styles.stop} stopOpacity="0.28" /><stop offset="100%" className={styles.stop} stopOpacity="0" /></linearGradient></defs>
          <line className={styles.zero} x1={PAD} x2={WIDTH - PAD} y1={geometry.baseline} y2={geometry.baseline} />
          <polygon points={geometry.area} fill={`url(#${gradient})`} />
          <polyline className={styles.line} points={geometry.line} />
          <circle className={styles.dot} cx={geometry.last.x} cy={geometry.last.y} r="3.5" />
        </svg>
      ) : <p className={styles.empty}>The curve starts with the first counted trade.</p>}
      <div className={styles.foot}><span>start</span><span>{values.length} counted {values.length === 1 ? 'trade' : 'trades'}</span></div>
    </Panel>
  )
}
