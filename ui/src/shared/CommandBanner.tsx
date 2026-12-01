import styles from './CommandBanner.module.css'
interface Banner { readonly kind: 'ok' | 'error'; readonly text: string }
/** What the last command did, in words. Accepted means the engine took it; the table below shows the result. */
export function CommandBanner({ banner, onClose }: { banner: Banner | null; onClose: () => void }) {
  if (banner === null) return null
  return (
    <div className={styles.banner} data-kind={banner.kind} role={banner.kind === 'error' ? 'alert' : 'status'}>
      <span>{banner.kind === 'error' ? '✕' : '✓'} {banner.text}</span>
      <button type="button" aria-label="Dismiss" onClick={onClose}>✕</button>
    </div>
  )
}
