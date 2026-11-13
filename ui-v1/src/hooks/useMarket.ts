import { getInstrumentSummary, getSystemStatus } from '../services/api'
import { useFastQuery, useWsLive } from './useApi'

export function useInstrumentSummary() {
  const wsLive = useWsLive()
  return useFastQuery(['instrument-summary'], getInstrumentSummary, 2000, { wsLive })
}

export function useSystemStatus() {
  const wsLive = useWsLive()
  return useFastQuery(['system-status'], getSystemStatus, 3000, { wsLive })
}
