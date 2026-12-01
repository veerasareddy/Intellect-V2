import type { Manual } from '@/data/manual'
import { RingGauge } from './RingGauge'
type Rules = Manual['rules']
const VIX_TONE: Readonly<Record<string, 'good' | 'warn' | 'bad' | 'cool'>> = { CALM: 'cool', NORMAL: 'good', ELEVATED: 'warn', HIGH: 'warn', EXTREME: 'bad' }
const TREND_WORDS: Readonly<Record<string, { centre: string; caption: string; tone: 'good' | 'warn' | 'bad' }>> = {
  STRONG_UP: { centre: '▲', caption: 'STRONG', tone: 'good' }, LEAN_UP: { centre: '▲', caption: 'LEAN', tone: 'good' }, CHOP: { centre: '◆', caption: 'CHOP', tone: 'warn' },
  LEAN_DOWN: { centre: '▼', caption: 'LEAN', tone: 'bad' }, STRONG_DOWN: { centre: '▼', caption: 'STRONG', tone: 'bad' },
}
/** The VIX regime and the trend decision beside the ticket (REQ-SIG-015): the same two rules the strategies can use, shown so the owner sees what they see. */
export function RuleGauges({ rules }: { rules: Rules }) {
  const { vix, trend } = rules
  const t = TREND_WORDS[trend.direction] ?? TREND_WORDS.CHOP
  const why = `${trend.direction.replace('_', ' ')}: ${trend.reason}. ${trend.conditions.map((c) => `${c.name}: ${c.lean}`).join('; ')}. Basis: ${trend.basis}`
  return (
    <>
      {vix ? <RingGauge fraction={vix.value / vix.scale_max} tone={VIX_TONE[vix.tier] ?? 'good'} centre={vix.value.toFixed(2)} caption={vix.label.toUpperCase()} title={`VIX ${vix.value.toFixed(2)} (${vix.change >= 0 ? '+' : ''}${vix.change.toFixed(2)}): ${vix.label}`} /> : <RingGauge fraction={0} tone="muted" centre="—" caption="VIX" title="No VIX reading" />}
      <RingGauge fraction={Math.max(0.12, trend.confidence)} tone={t?.tone ?? 'warn'} centre={t?.centre ?? '◆'} caption={t?.caption ?? 'CHOP'} title={`Trend ${why}`} />
    </>
  )
}
