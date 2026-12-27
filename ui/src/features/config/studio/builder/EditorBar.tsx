import { useState } from 'react'
import { ConfirmDialog } from '@/shared/ConfirmDialog'
import { useCommandLock } from '@/shared/locks'
import type { Result } from '../lifecycle'
import type { Publishing } from '../publish/usePublish'
import type { SaveState } from './useDraft'
import styles from './Builder.module.css'
interface Props {
  /** The definition has been applied before, so there is a running version to go back to. */
  readonly running: boolean
  /** Something has been changed beside it. */
  readonly edited: boolean
  readonly state: SaveState
  readonly onDone: () => void
  readonly discard: () => Promise<Result>
  readonly onDiscarded: (result: Result) => void
  /** Preview and Apply for the draft on screen. */
  readonly publish: Publishing
}
function Problem({ text }: { text: string | null }) { return text === null ? null : <p className={styles.stepIssue} role="alert">{text}</p> }
/** What is saved and how to leave: changes are saved by themselves as a draft; Preview shows what the draft would have done on recorded bars; Apply makes a previewed draft the next version; Done closes the editor; Discard throws the changes away and goes back to what runs. */
export function EditorBar({ running, edited, state, onDone, discard, onDiscarded, publish }: Props) {
  const [asking, setAsking] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const text = !running ? 'Saved automatically as a draft. It runs nothing until it is applied.' : edited ? 'Your changes are saved automatically as a draft beside what runs. What runs is unchanged until they are applied.' : 'No changes yet. Anything you change is saved automatically.'
  const lock = useCommandLock()
  const go = (): void => {
    setAsking(false)
    void discard().then((r) => { if (r.ok) onDiscarded(r); else setProblem(r.text) })
  }
  return (
    <footer className={styles.editorBar} aria-label="Save and close">
      <div>
        <p>{text}</p>
        {publish.hint !== null && (edited || !running) ? <small>{publish.hint}</small> : null}
        <Problem text={problem ?? publish.problem} />
      </div>
      <div className={styles.barActions}>
        {running && edited ? <button type="button" className={styles.discard} {...lock(state === 'saving')}onClick={() => { setAsking(true) }}>Discard changes</button> : null}
        <button type="button" className={styles.preview} disabled={!publish.canPreview} onClick={publish.runPreview}>{publish.busy === 'preview' ? 'Previewing…' : 'Preview'}</button>
        <button type="button" className={styles.apply} {...lock(!publish.canApply, publish.hint ?? undefined)}onClick={publish.apply}>{publish.busy === 'apply' ? 'Applying…' : 'Apply'}</button>
        <button type="button" className={styles.done} disabled={state === 'saving'} onClick={onDone}>Done</button>
      </div>
      <ConfirmDialog open={asking} title="Discard your changes?" message="The draft beside what runs is deleted and the editor goes back to the running version. What runs is not touched." confirmLabel="Discard changes" danger onConfirm={go} onCancel={() => { setAsking(false) }} />
    </footer>
  )
}
