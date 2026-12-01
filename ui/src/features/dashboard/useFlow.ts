import { useEffect, useState } from 'react'
import { fetchFlow, fetchFlowHistory, flowEnvelopeSchema, type FlowEnvelope, type FlowPoint } from '@/data/flow'
import { openChannel } from '@/data/live'
import { MAX_SAMPLES, appendPoint } from './logic/flowSeries'

/** The chart gains one point per 30 s however often the socket pushes. */
const CHART_STEP_MS = 30_000

export interface FlowState {
  readonly snapshot: FlowEnvelope | null
  readonly history: readonly FlowPoint[]
}

const EMPTY: FlowState = { snapshot: null, history: [] }

/** Options-flow snapshot and chart history for one symbol. */
export function useFlow(symbol: string, active: boolean): FlowState {
  const [state, setState] = useState<FlowState>(EMPTY)

  useEffect(() => {
    if (!active) return
    let alive = true
    let lastChartAt = 0
    setState(EMPTY)

    void Promise.all([fetchFlow(symbol), fetchFlowHistory(symbol, MAX_SAMPLES)]).then(([snapshot, history]) => {
      if (!alive) return
      setState({
        snapshot: snapshot.ok ? snapshot.data : { status: 'failed', reason: 'Flow data unavailable' },
        history: history.ok ? (history.data.data ?? []) : [],
      })
    })

    const close = openChannel(`/ws/flow/${symbol}`, flowEnvelopeSchema, {
      onMessage: (message) => {
        if (!alive) return
        const flow = message.data
        const now = Date.now()
        const dueForChart = flow != null && now - lastChartAt >= CHART_STEP_MS
        if (dueForChart) lastChartAt = now
        setState((current) => ({
          snapshot: message,
          history: dueForChart
            ? appendPoint(current.history, { ts: message.timestamp ?? new Date(now).toISOString(), calls: flow.call_premium, puts: flow.put_premium, net: flow.net_premium })
            : current.history,
        }))
      },
    })
    return () => { alive = false; close() }
  }, [symbol, active])

  return state
}
