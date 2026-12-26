// The VIX regime of the market context (REQ-SIG-015). It is worked out here, never on the screen.
import { engine } from './adapter'
const TIERS: readonly { readonly below: number; readonly tier: string; readonly label: string }[] = [
  { below: 15, tier: 'CALM', label: 'Calm' }, { below: 20, tier: 'NORMAL', label: 'Normal' }, { below: 25, tier: 'ELEVATED', label: 'Elevated' },
  { below: 35, tier: 'HIGH', label: 'High' }, { below: Infinity, tier: 'EXTREME', label: 'Extreme' },
]
export function vixWire() {
  const u = engine.market.underlying('VIX')
  if (!u) return null
  const tier = TIERS.find((t) => u.px < t.below) ?? TIERS[TIERS.length - 1]
  return { value: u.px, change: u.px - u.prevClose, tier: tier?.tier ?? 'CALM', label: tier?.label ?? 'Calm', scale_max: 40 }
}
