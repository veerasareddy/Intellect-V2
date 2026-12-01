import type { ReactNode } from 'react'
import styles from './Panel.module.css'

interface PanelProps {
  readonly title: string
  readonly headerRight?: ReactNode
  readonly className?: string | undefined
  readonly bodyClassName?: string | undefined
  readonly children: ReactNode
}

/** The standard card: navy gradient, gold hairline, gold uppercase title. */
export function Panel({ title, headerRight, className, bodyClassName, children }: PanelProps) {
  return (
    <section className={className ? `${styles.panel} ${className}` : styles.panel}>
      <header className={styles.header}>
        <h2 className={styles.title}>{title}</h2>
        {headerRight ? <span className={styles.right}>{headerRight}</span> : null}
      </header>
      <div className={bodyClassName ? `${styles.body} ${bodyClassName}` : styles.body}>{children}</div>
    </section>
  )
}
