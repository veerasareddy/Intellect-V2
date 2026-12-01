import { stageMeta } from '../logic/stages'
import styles from './StageChip.module.css'
export function StageChip({ stage }: { stage: string }) {
  const meta = stageMeta(stage)
  return <span className={styles.chip} data-tone={meta.tone}>{meta.label}</span>
}
