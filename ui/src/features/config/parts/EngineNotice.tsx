import { CommandBanner } from '@/shared/CommandBanner'
import type { Save } from '../logic/keep'
import styles from '../ConfigPage.module.css'

interface Props { readonly label: string; readonly value: string; readonly save: Save | null; readonly onClose: () => void }

/** What became of the last save of the setting the engine holds. Saved only when it said so. */
export function EngineNotice({ label, value, save, onClose }: Props) {
  if (save === null) return null
  const problem = (words: string) => <CommandBanner banner={{ kind: 'error', text: `${label}: ${words}` }} onClose={onClose} />
  switch (save.kind) {
    case 'sending':
      return <p className={styles.loading} role="status">{label}: sending {save.sent} to the engine…</p>
    case 'waiting':
      return <p className={styles.loading} role="status">{label}: the engine has received {save.sent} and has not confirmed yet that it is saved.</p>
    case 'applied':
      return <CommandBanner banner={{ kind: 'ok', text: `${label}: ${save.sent} was saved by the engine (its version ${String(save.version)}).` }} onClose={onClose} />
    case 'unconfirmed':
      return problem(`it is not known whether ${save.sent} was saved. The engine’s value now: ${value}. ${save.reason}`)
    case 'refused':
      return problem(`${save.sent} was refused by the engine. ${save.reason}`)
    case 'unsent':
      return problem(`this save of “${save.sent}” changed nothing. ${save.reason}`)
  }
}
