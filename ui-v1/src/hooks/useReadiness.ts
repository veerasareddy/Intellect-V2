import { getReadiness } from '../services/api'
import { useFastQuery, useWsLive } from './useApi'

export function useReadiness() {
  const wsLive = useWsLive()
  return useFastQuery(['readiness'], getReadiness, 2000, { wsLive })
}
