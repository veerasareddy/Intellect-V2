import type { VixLevel } from '@/contract/types'
import { vixRing } from '../logic/market'
import { RingGauge } from './RingGauge'

/** The VIX regime and the trend decision beside the ticket (REQ-SIG-015). The engine gives no trend yet, so its ring is empty and says so. */
export function RuleGauges({ vix, vixQuality }: { vix: VixLevel | null; vixQuality: string | null }) {
  const ring = vixRing(vix, vixQuality)
  return (
    <>
      <RingGauge fraction={ring.fraction} tone={ring.tone} centre={ring.centre} caption={ring.caption} title={ring.title} />
      <RingGauge fraction={0} tone="muted" centre="—" caption="TREND" title="Intellect gives no trend here yet." />
    </>
  )
}
