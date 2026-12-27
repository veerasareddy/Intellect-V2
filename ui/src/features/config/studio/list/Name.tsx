import type { DefinitionRow } from '@/contract/types'
import styles from '../Studio.module.css'
import { nameParts, STATE_HINTS, STATE_WORDS } from './logic/view'

/** A name on one line: a line break or a sign that nobody can see is shown as a mark that says so. */
export function Name({ name }: { readonly name: string }) {
  return nameParts(name).map((part, i) => (part.mark === null
    ? part.text
    : <span key={i} role="img" aria-label={part.mark} title={part.mark}>{part.text}</span>))
}

/** The state in words, never by colour alone. */
export function State({ state }: { readonly state: DefinitionRow['state'] }) {
  return <span className={styles.badge} data-state={state} title={STATE_HINTS[state]}>{STATE_WORDS[state]}</span>
}
