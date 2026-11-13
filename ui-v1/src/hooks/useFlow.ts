import { getFlow, getFlowHistory } from '../services/api'
import { useFastQuery } from './useApi'

export function useFlow(symbol: string) {
  const snapshot = useFastQuery(['flow', symbol], () => getFlow(symbol), 3000)
  const history = useFastQuery(['flow-history', symbol], () => getFlowHistory(symbol), 10000)
  return { snapshot, history }
}
