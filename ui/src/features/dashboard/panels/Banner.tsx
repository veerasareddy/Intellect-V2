import styles from './Banner.module.css'

type Kind = 'working' | 'done' | 'failed'

const kindOf = (notice: string): Kind => (notice.startsWith('✓') || notice.startsWith('✅') ? 'done' : notice.startsWith('✗') ? 'failed' : 'working')

/** The restart progress line. */
function RestartNotice({ notice }: { notice: string }) {
  return (
    <div className={styles.notice} data-kind={kindOf(notice)} role="status">
      {kindOf(notice) === 'working' ? <span className={styles.dots}><i /><i /><i /></span> : null}
      <span>{notice}</span>
    </div>
  )
}

function RecoveringNotice() {
  return <div className={styles.recovering} role="status">System restart in progress. Showing the last good health snapshot while services recover safely.</div>
}

/** Shown on the Dashboard while orders are enabled on a live account (worded as simulated for mock data). */
function LiveModeBanner({ text }: { text: string }) {
  return (
    <div className={styles.live} role="alert">
      <span className={styles.pulse} />{text}<span className={styles.pulse} />
    </div>
  )
}

type BannerProps = { readonly kind: 'restart'; readonly notice: string } | { readonly kind: 'recovering' } | { readonly kind: 'live'; readonly text: string }

export function Banner(props: BannerProps) {
  if (props.kind === 'restart') return <RestartNotice notice={props.notice} />
  return props.kind === 'recovering' ? <RecoveringNotice /> : <LiveModeBanner text={props.text} />
}
