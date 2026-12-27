import styles from './Waiting.module.css'

interface NewestProps<T> { readonly of: T | null; readonly rows: (list: T) => readonly unknown[] }

/** Said under a list the engine cut: more records exist than it sent. */
export function Newest<T extends { readonly more: boolean }>({ of: list, rows }: NewestProps<T>) {
  return list?.more === true ? <p className={styles.note}>The newest {rows(list).length} are shown. There are older ones.</p> : null
}
