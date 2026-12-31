import type { Venue } from '@/contract/types'
import { Chip } from './Chip'
import { brokerConnected, noBrokerLinked } from './figures'
/**
 * Whether a broker is connected, as the engine names them. A broker that was never linked is said as a
 * fact, never as one that is offline (REQ-UI-060). `old`: the answer may no longer hold.
 */
export function BrokerChip({ venues, old = false }: { readonly venues: readonly Venue[]; readonly old?: boolean }) {
  if (noBrokerLinked(venues)) return <Chip>No broker linked</Chip>
  const connected = brokerConnected(venues)
  return <Chip tone={connected && !old ? 'live' : 'offline'}>{connected ? 'Broker Connected' : 'Broker Offline'}</Chip>
}
