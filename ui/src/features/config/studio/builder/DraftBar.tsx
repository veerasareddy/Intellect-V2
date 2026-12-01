import type { SaveState } from './useDraft'
import styles from './Builder.module.css'
const SAVE_TEXT: Readonly<Record<SaveState, string>> = { saved: 'Saved', saving: 'Saving…', failed: 'Not saved' }
/** The line above an editor: its title, whether the draft is saved, and Undo. */
export function DraftBar({ title, state, canUndo, onUndo }: { readonly title: string; readonly state: SaveState; readonly canUndo: boolean; readonly onUndo: () => void }) {
  return (
    <header className={styles.bar}>
      <h4>{title}</h4>
      <span className={styles.saved} data-state={state} role="status">{SAVE_TEXT[state]}</span>
      <button type="button" className={styles.undo} disabled={!canUndo} onClick={onUndo}>↶ Undo</button>
    </header>
  )
}
