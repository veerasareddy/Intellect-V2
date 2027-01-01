// The set-up list of 25 §2: a screen before the Dashboard, every line optional. Each line reads served state and
// opens the page where it is done. "Go to the Dashboard" sends `owner.finish_setup`; the tick on "Do not show this
// again" is `show_again: false`. The engine keeps the choice, and this page stores nothing of it (REQ-UI-056).
import { useEffect, useRef, useState } from 'react'
import type { Mode } from '@/contract/types'
import type { OwnerEngine } from '@/data/owner'
import type { StudioEngine } from '@/data/studioEngine'
import type { TopicCopy } from '@/data/topics'
import { useCopy } from '@/shared/useCopy'
import { useTemplatesInstalled } from './useTemplatesInstalled'
import styles from './SetupList.module.css'
interface SetupListProps {
  readonly engine: OwnerEngine
  readonly studio: StudioEngine | null
  readonly mode: TopicCopy<Mode>
  /** The list is left: by "Go to the Dashboard" once the engine accepted it, or through the link of a line. */
  readonly onLeave: () => void
}
const UNKNOWN = '—'
const done = (installed: boolean | null) => (installed === null ? UNKNOWN : installed ? 'Done' : 'Not done')
function Facts({ mode }: { readonly mode: TopicCopy<Mode> }) {
  const { data } = useCopy(mode)
  return (
    <dl className={styles.facts} aria-label="Where you stand">
      <div><dt>Environment</dt><dd>{data?.environment ?? UNKNOWN}</dd></div>
      <div><dt>Live Dry Run</dt><dd>{data === null ? UNKNOWN : data.dry_run.live ? 'ON' : 'OFF'}</dd></div>
    </dl>
  )
}
export function SetupList({ engine, studio, mode, onLeave }: SetupListProps) {
  const heading = useRef<HTMLHeadingElement>(null)
  const [hide, setHide] = useState(false)
  const [sending, setSending] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const installed = useTemplatesInstalled(studio)
  useEffect(() => { heading.current?.focus() }, [])
  const finish = () => {
    setSending(true)
    setProblem(null)
    void engine.finishSetup(!hide).then((answer) => {
      if (answer.kind === 'answer') { onLeave(); return }
      setSending(false)
      setProblem(answer.kind === 'refused' ? `${answer.refusal.message} (${answer.refusal.reason_code})` : answer.message)
    })
  }
  return (
    <section className={styles.screen} aria-labelledby="setup-heading">
      <h1 id="setup-heading" ref={heading} tabIndex={-1} className={styles.heading}>Set up Intellect</h1>
      <p className={styles.lede}>Every line is optional. A line you leave open stays where it opens.</p>
      <ul className={styles.lines}>
        <li className={styles.line}>
          <span className={styles.name}>Try a sample day</span>
          <span className={styles.what}>Opens the session player. A sample day can be played at any time.</span>
          <a className={styles.link} href="#player" onClick={onLeave}>Open the session player</a>
        </li>
        <li className={styles.line}>
          <span className={styles.name}>Install the starter templates</span>
          <span className={styles.what}>Opens the Studio. Each template you choose becomes a draft.</span>
          <span className={styles.state}>{done(installed)}</span>
          <a className={styles.link} href="#config?section=studio" onClick={onLeave}>Open the Studio</a>
        </li>
      </ul>
      <Facts mode={mode} />
      <label className={styles.tick}>
        <input type="checkbox" checked={hide} onChange={(event) => { setHide(event.target.checked) }} />
        Do not show this again
      </label>
      {problem === null ? null : <p className={styles.problem} role="alert">{problem}</p>}
      <button type="button" className={styles.go} disabled={sending} onClick={finish}>Go to the Dashboard</button>
    </section>
  )
}
