// A page that breaks takes only itself with it: the banner with "Leave" stays.
import { Component, type ReactNode } from 'react'
import styles from './Player.module.css'

class Boundary extends Component<{ readonly children: ReactNode }, { broken: boolean }> {
  override state = { broken: false }

  static getDerivedStateFromError() {
    return { broken: true }
  }

  override render() {
    if (!this.state.broken) return this.props.children
    return <p className={styles.bad} role="alert">This page stopped working. The rest of Intellect goes on. Choose another page.</p>
  }
}

/** One for each page, so that the next page starts whole. */
export function PageBoundary({ page, children }: { readonly page: string; readonly children: ReactNode }) {
  return <Boundary key={page}>{children}</Boundary>
}
