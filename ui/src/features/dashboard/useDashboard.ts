import { useCallback } from 'react'
import { fetchPipeline, type HealthSnapshot } from '@/data/health'
import { fetchOptionReadiness } from '@/data/system'
import { useNow } from '@/shared/useNow'
import { usePageActive } from '@/shared/usePageActive'
import { feedReadiness, flowReadiness, optionBarsItem, type ReadyItem } from './logic/readiness'
import { feedStatus, type FeedStatus } from './logic/feedStatus'
import { formatClock } from './logic/format'
import { pipelineView, type PipelineView } from './logic/pipelineView'
import { useControls, type Controls } from './useControls'
import { useFlow, type FlowState } from './useFlow'
import { useLiveHealth, type LiveHealth } from './useLiveHealth'
import { usePolled } from '@/shared/usePolled'
import { useRestart, type Restart } from './useRestart'

const READINESS_POLL_MS = 30_000
const PIPELINE_POLL_MS = 15_000

export interface Dashboard {
  readonly live: LiveHealth
  readonly restart: Restart
  readonly controls: Controls
  readonly flow: FlowState
  readonly flowSymbol: string
  readonly feed: FeedStatus
  readonly nowMs: number
  readonly readiness: readonly ReadyItem[]
  readonly pipeline: PipelineView
}

const symbolOf = (health: HealthSnapshot | null): string =>
  health ? (health.data.instrument.configured_trade ?? health.data.instrument.primary_trade) : 'ES'

/** Everything the Dashboard shows, gathered in one place so the page itself only lays it out. */
export function useDashboard(): Dashboard {
  const active = usePageActive()
  const live = useLiveHealth(active)
  const { health } = live
  const restart = useRestart(live.show)
  const controls = useControls(live.refresh)
  const nowMs = useNow(1000).getTime()
  const flowSymbol = symbolOf(health)
  const flow = useFlow(flowSymbol, active && health !== null)
  const optionBars = usePolled(useCallback(() => fetchOptionReadiness(), []), READINESS_POLL_MS, active)
  const fallback = usePolled(useCallback(() => fetchPipeline(), []), PIPELINE_POLL_MS, active)

  const flowItem = { label: '0DTE Flow', ...flowReadiness(flow.snapshot, flow.history.length) }
  const feeds = health ? feedReadiness(health, flowItem) : []
  const bars = optionBarsItem(optionBars)
  return {
    live, restart, controls, flow, flowSymbol, nowMs,
    feed: feedStatus(health, nowMs, formatClock),
    readiness: bars ? [...feeds, bars] : feeds,
    pipeline: pipelineView(health, fallback),
  }
}
