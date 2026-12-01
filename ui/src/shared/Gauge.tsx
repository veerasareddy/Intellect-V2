import styles from './Gauge.module.css'

interface GaugeProps {
  /** 0–100. */
  readonly percent: number
  readonly tone: 'good' | 'warn' | 'bad' | 'muted'
  readonly label: string
  readonly size?: 'wide' | 'small'
}

/** A horizontal bar on the native <progress> element, so it is accessible and needs no inline style. */
export function Gauge({ percent, tone, label, size = 'wide' }: GaugeProps) {
  return <progress className={styles.gauge} data-tone={tone} data-size={size} value={percent} max={100} aria-label={label} />
}
