// The query and the topics of 19 that only the Dashboard reads, as the bridge carries them.
import type { BookLoss, DashboardSummary, Health, Latency, NoFields, PerBook } from '@/contract/types'
export const DASHBOARD_CALLS = {
  'dashboard.summary': 'dashboard_summary',
} as const
export interface DashboardQueries {
  'dashboard.summary': { request: NoFields; answer: DashboardSummary }
}
export interface DashboardTopics {
  /** Each message carries both books whole. */
  risk: { snapshot: PerBook<BookLoss>; delta: PerBook<BookLoss> }
  health: { snapshot: Health; delta: Health }
  latency: { snapshot: Latency; delta: Latency }
}
