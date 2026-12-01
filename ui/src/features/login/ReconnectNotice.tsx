import { Notice } from './Notice'
import styles from './ReconnectNotice.module.css'

export function ReconnectNotice({ attempt }: { attempt: number }) {
  return (
    <Notice tone="warn" icon="spinner" spin>
      <strong>Reconnecting to server… (attempt {attempt})</strong>
      <div className={styles.more}>System is restarting — this page will automatically recover when the server is back online.</div>
      <div className={styles.track}><div className={styles.bar} /></div>
    </Notice>
  )
}
