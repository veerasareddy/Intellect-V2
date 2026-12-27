import type { ReactNode } from 'react'
import styles from './PageHeader.module.css'

interface PageHeaderProps {
  readonly title: string
  /** Not shown: the top bar says the environment (REQ-UI-004). The Spreads page still passes it. */
  readonly environment?: string | undefined
  readonly subtitle?: string | undefined
  readonly children?: ReactNode
}

/** A page's own title and chips. Brand, environment and session controls are in the top bar. */
export function PageHeader({ title, subtitle, children }: PageHeaderProps) {
  return (
    <header className={styles.header}>
      <h1 className={styles.title}>{title}</h1>
      {subtitle ? <div className={styles.subtitle}>{subtitle}</div> : null}
      {children ? <div className={styles.chips}>{children}</div> : null}
    </header>
  )
}
