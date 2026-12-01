import styles from './Builder.module.css'
/** What the engine found wrong in the open step, in its own words, above the form. */
export function StepIssues({ issues }: { readonly issues: readonly { readonly code: string; readonly message: string }[] }) {
  return <>{issues.map((i) => <p key={`${i.code}:${i.message}`} className={styles.stepIssue} role="alert">{i.message}</p>)}</>
}
