import styles from './RoleChip.module.css'

/** A small tinted tag for a broker's role. The colour says feed (cyan) or orders (gold); the text and tooltip say it too. */
export function RoleChip({ text, hue, title }: { text: string; hue: 'feed' | 'orders' | 'unknown'; title: string }) {
  return <span className={styles.chip} data-hue={hue} title={title}>{text}</span>
}
