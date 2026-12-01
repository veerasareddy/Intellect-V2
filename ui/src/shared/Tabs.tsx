import styles from './Tabs.module.css'
interface Tab<K extends string> { readonly key: K; readonly label: string }
interface TabsProps<K extends string> {
  readonly label: string
  readonly tabs: readonly Tab<K>[]
  readonly current: K
  readonly onChange: (key: K) => void
}
/** The page-level tab bar: gold underline on the current tab. */
export function Tabs<K extends string>({ label, tabs, current, onChange }: TabsProps<K>) {
  return (
    <div className={styles.bar} role="tablist" aria-label={label}>
      {tabs.map((tab) => (
        <button key={tab.key} type="button" role="tab" aria-selected={tab.key === current} className={styles.tab}
          onClick={() => { onChange(tab.key) }}>{tab.label}</button>
      ))}
    </div>
  )
}
