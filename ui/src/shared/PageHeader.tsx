import type { ReactNode } from 'react'
import { useShell } from './shell'
import styles from './PageHeader.module.css'

/** The pages that appear as quick links under every page title. */
const QUICK_LINKS: readonly string[] = ['trade-center', 'portfolio-risk', 'review', 'dashboard', 'config']

const QUICK_LABEL: Readonly<Record<string, string>> = {
  'trade-center': '📊 Trade Story', 'portfolio-risk': '💼 Portfolio', review: '📈 Analytics', dashboard: '🏠 Dashboard', config: '⚙ Config',
}

interface PageHeaderProps {
  readonly title: string
  readonly environment?: string | undefined
  readonly subtitle?: string | undefined
  readonly children?: ReactNode
}

function Brand() {
  return (
    <div className={styles.brand}>
      <div className={styles.candles} aria-hidden="true">
        <div><span className={`${styles.body} ${styles.green}`} /><span className={`${styles.wick} ${styles.green}`} /></div>
        <div><span className={`${styles.wick} ${styles.red}`} /><span className={`${styles.body} ${styles.red}`} /></div>
      </div>
      <div>
        <div className={styles.brandName}>INTELLECT</div>
        <div className={styles.brandSub}>FINANCE LAB</div>
      </div>
    </div>
  )
}

export function PageHeader({ title, environment, subtitle, children }: PageHeaderProps) {
  const shell = useShell()
  return (
    <header className={styles.header}>
      <Brand />
      <h1 className={styles.title}>
        {title}
        {environment ? <span className={styles.env} data-live={environment.toLowerCase().startsWith('live')}>{environment.toUpperCase()}</span> : null}
      </h1>
      {subtitle ? <div className={styles.subtitle}>{subtitle}</div> : null}
      {children ? <div className={styles.chips}>{children}</div> : null}
      <nav className={styles.nav} aria-label="Quick links">
        {QUICK_LINKS.map((key) => (
          <button key={key} type="button" aria-current={shell.current === key ? 'page' : undefined}
            onClick={() => { shell.go(key) }}>{QUICK_LABEL[key]}</button>
        ))}
      </nav>
    </header>
  )
}
