import { getPrices } from '../services/api'
import { useFastQuery, useWsLive } from './useApi'

export function usePrices() {
  const wsLive = useWsLive()
  return useFastQuery(['prices'], getPrices, 2000, { wsLive })
}
