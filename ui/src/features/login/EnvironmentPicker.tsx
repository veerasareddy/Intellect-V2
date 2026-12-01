import { Icon } from '@/shared/Icon'
import { ENVIRONMENTS, type Environment } from '@/data/environment'
import styles from './EnvironmentPicker.module.css'

const CARD: Record<Environment, { title: string; emoji: string; detail: string }> = {
  paper: { title: 'PAPER', emoji: '📋', detail: 'IBKR · Port 7497 · Virtual' },
  live: { title: 'LIVE', emoji: '⚡', detail: 'IBKR · Port 7496 · Real Money' },
}

const portLabel = (open: boolean | null): string => (open === null ? 'Detecting' : open ? 'TWS Open' : 'TWS Offline')

interface PickerProps {
  readonly selected: Environment
  readonly ports: { readonly paper: boolean; readonly live: boolean } | null
  readonly heading: string
  readonly disabled: boolean
  readonly onPick: (environment: Environment) => void
}

export function EnvironmentPicker({ selected, ports, heading, disabled, onPick }: PickerProps) {
  return (
    <fieldset className={styles.picker} disabled={disabled}>
      <legend className={styles.legend}>
        <span className={styles.legendTitle}><Icon name="cloud" size={8} strokeWidth={2.5} /> IBKR TWS Connection</span>
        <span className={styles.heading} data-heading={heading}>{heading}</span>
      </legend>
      <div className={styles.cards} role="radiogroup" aria-label="Environment">
        {ENVIRONMENTS.map((env) => {
          const open = ports === null ? null : ports[env]
          return (
            <button key={env} type="button" role="radio" aria-checked={selected === env}
              className={styles.card} data-env={env} data-selected={selected === env}
              onClick={() => { onPick(env) }}>
              <span className={styles.port} data-open={String(open)}>
                <span className={styles.portDot} />{portLabel(open)}
              </span>
              <span className={styles.emoji}>{CARD[env].emoji}</span>
              <span className={styles.title}>{CARD[env].title}</span>
              <span className={styles.detail}>{CARD[env].detail}</span>
              {env === 'live' && <span className={styles.warning}>REAL CAPITAL</span>}
            </button>
          )
        })}
      </div>
      <p className={styles.hint}>Optional — system works with DXFeed data when TWS is offline</p>
    </fieldset>
  )
}
