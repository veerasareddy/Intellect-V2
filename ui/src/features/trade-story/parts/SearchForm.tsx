import { useState, type SyntheticEvent } from 'react'
import styles from './SearchForm.module.css'
interface SearchFormProps { readonly onSearch: (text: string) => void; readonly error: string | null }
export function SearchForm({ onSearch, error }: SearchFormProps) {
  const [text, setText] = useState('')
  const submit = (event: SyntheticEvent): void => {
    event.preventDefault()
    const value = text.trim()
    if (value) { onSearch(value); setText('') }
  }
  return (
    <form className={styles.form} onSubmit={submit} role="search">
      <input className={styles.input} value={text} onChange={(e) => { setText(e.target.value) }} aria-label="Search trades"
        placeholder="Search by the whole trade ID, as its trade shows it..." />
      <button type="submit" className={styles.button}>Search</button>
      {error ? <span className={styles.error} role="alert">{error}</span> : null}
    </form>
  )
}
