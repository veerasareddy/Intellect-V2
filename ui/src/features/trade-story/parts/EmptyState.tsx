import styles from './EmptyState.module.css'
export function EmptyState({ icon, title, text }: { icon: string; title: string; text: string }) {
  return (
    <div className={styles.box}>
      <div className={styles.icon} aria-hidden="true">{icon}</div>
      <div className={styles.title}>{title}</div>
      <div className={styles.text}>{text}</div>
    </div>
  )
}
