import { getChain } from '../services/api'
import { useFastQuery } from './useApi'

export function useChain(symbol: 'SPX' | 'ES') {
  return useFastQuery(['chain', symbol], () => getChain(symbol), 3000)
}
