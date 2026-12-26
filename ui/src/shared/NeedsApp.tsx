import { Panel } from './Panel'
import styles from './NeedsApp.module.css'

/** In a plain browser there is no engine behind the page, so this part shows no figure at all. */
export function NeedsApp({ title }: { readonly title: string }) {
  return (
    <Panel title={title}>
      <p className={styles.note} role="status">This part needs the Intellect app. Open Intellect on your computer to see its prices and figures.</p>
    </Panel>
  )
}
