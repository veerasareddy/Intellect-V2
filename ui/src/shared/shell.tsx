// What a page may know about the app around it: where it is, how to go elsewhere, who is signed in.
// The app shell provides this; pages read it. That keeps pages independent of the app layer.
import { createContext, useContext } from 'react'

export interface NavItem {
  readonly key: string
  readonly label: string
}

export interface Shell {
  readonly current: string
  readonly items: readonly NavItem[]
  /** Query parameters of the current route (`#trade-center?tab=live` → `tab=live`). */
  readonly params: URLSearchParams
  /** Opens a page, optionally with query parameters. Same page + new params only changes the URL. */
  readonly go: (key: string, params?: Readonly<Record<string, string>>) => void
  readonly username: string
  readonly signOut: () => void
}

export const ShellContext = createContext<Shell | null>(null)

export function useShell(): Shell {
  const shell = useContext(ShellContext)
  if (!shell) throw new Error('useShell must be used inside the app shell')
  return shell
}
