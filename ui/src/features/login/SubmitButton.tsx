import { Icon } from '@/shared/Icon'
import styles from './SubmitButton.module.css'

interface SubmitButtonProps {
  readonly disabled: boolean
  readonly submitting: boolean
  readonly welcome: boolean
  readonly serverOffline: boolean
}

function Waiting({ label }: { label: string }) {
  return <span className={styles.row}><Icon name="spinner" size={13} strokeWidth={2.5} className={styles.spin} />{label}</span>
}

export function SubmitButton({ disabled, submitting, welcome, serverOffline }: SubmitButtonProps) {
  return (
    <button type="submit" className={styles.button} disabled={disabled}>
      {submitting ? <Waiting label="Authenticating..." />
        : welcome ? '✓  Welcome'
        : serverOffline ? <Waiting label="Waiting for Server…" />
        : 'Sign In'}
    </button>
  )
}
