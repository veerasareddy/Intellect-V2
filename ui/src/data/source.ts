// Where the UI's data comes from. This, not the trading account's Paper/Live label, decides whether
// the screens may claim anything real. The prototype has only the in-browser mock; `live` is the
// Rust engine of Phase 2 and does not exist yet (REQ-MOCK-002, REQ-UI-005).
type DataSource = 'mock' | 'live'

/** Reads and validates `VITE_DATA_SOURCE`. Unset means the mock; anything unknown is an error, never a guess. */
export function parseDataSource(value: string | undefined): DataSource {
  if (value === undefined || value === '' || value === 'mock') return 'mock'
  if (value === 'live') return 'live'
  throw new Error(`VITE_DATA_SOURCE must be "mock" or "live", got "${value}"`)
}

export const dataSource = (): DataSource => parseDataSource(import.meta.env.VITE_DATA_SOURCE)

/** True whenever the data is simulated: no real orders, no real messages. */
export const isSimulated = (): boolean => dataSource() === 'mock'
