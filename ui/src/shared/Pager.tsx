import styles from './Pager.module.css'
interface PagerProps { readonly page: number; readonly pages: number; readonly label: string; readonly onChange: (page: number) => void }
/** Previous and next for a long list. Nothing is drawn when everything fits on one page. */
export function Pager({ page, pages, label, onChange }: PagerProps) {
  if (pages <= 1) return null
  return (
    <nav className={styles.pager} aria-label={label}>
      <button type="button" aria-label="Previous page" disabled={page <= 0} onClick={() => { onChange(page - 1) }}>←</button>
      <span>{page + 1} / {pages}</span>
      <button type="button" aria-label="Next page" disabled={page >= pages - 1} onClick={() => { onChange(page + 1) }}>→</button>
    </nav>
  )
}
