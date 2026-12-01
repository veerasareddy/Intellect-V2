import { Icon } from '@/shared/Icon'
import { PAGES, type PageKey } from './route'
import styles from './Sidebar.module.css'

interface SidebarProps {
  readonly current: PageKey
  readonly onSelect: (page: PageKey) => void
}

export function Sidebar({ current, onSelect }: SidebarProps) {
  return (
    <nav className={styles.sidebar} aria-label="Pages">
      <div className={styles.brand}>INTELLECT</div>
      {PAGES.map(({ key, label }) => (
        <button
          key={key}
          type="button"
          className={key === current ? `${styles.item} ${styles.active}` : styles.item}
          aria-current={key === current ? 'page' : undefined}
          onClick={() => { onSelect(key) }}
        >
          <Icon name={key} />
          <span className={styles.label}>{label}</span>
        </button>
      ))}
    </nav>
  )
}
