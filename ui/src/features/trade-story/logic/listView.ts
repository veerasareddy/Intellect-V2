import { useRef, useState, type RefObject } from 'react'
import { NO_FILTERS, type Filters, type ViewMode } from './filters'

export interface ListView {
  readonly filters: Filters
  readonly setFilters: (next: Filters) => void
  readonly mode: ViewMode
  readonly setMode: (next: ViewMode) => void
  /** The trade that was opened from the list: its row takes the keyboard again on the way back. */
  readonly opened: RefObject<string | null>
}

/** What the Trade List was set to. The page holds it, so that it stands when the owner comes back. */
export function useListView(): ListView {
  const [filters, setFilters] = useState(NO_FILTERS)
  const [mode, setMode] = useState<ViewMode>('all')
  return { filters, setFilters, mode, setMode, opened: useRef<string | null>(null) }
}
