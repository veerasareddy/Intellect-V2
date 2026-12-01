import type { Analytics } from '@/data/analytics'
import { KeyValueRow } from '@/shared/KeyValueRow'
import { Panel } from '@/shared/Panel'
import { money, ratio } from '../logic/format'
const trades = (n: number): string => `${String(n)} ${n === 1 ? 'trade' : 'trades'}`
/** The best and worst of it: streaks, the deepest fall, the best and worst trade, and the reward against the risk. */
export function RiskStreaks({ data }: { data: Analytics }) {
  const s = data.summary
  const c = data.currency
  return (
    <Panel title="Risk and streaks">
      <KeyValueRow label="Longest win streak" tone="good">{trades(s.max_win_streak)}</KeyValueRow>
      <KeyValueRow label="Longest loss streak" tone={s.max_loss_streak > 0 ? 'bad' : 'muted'}>{trades(s.max_loss_streak)}</KeyValueRow>
      <KeyValueRow label="Deepest fall" tone={s.max_drawdown > 0 ? 'bad' : 'muted'}>{s.trades === 0 ? '—' : money(-s.max_drawdown, c)}</KeyValueRow>
      <KeyValueRow label="Now below peak" tone="muted">{s.trades === 0 ? '—' : s.from_peak === 0 ? 'at its peak' : money(s.from_peak, c)}</KeyValueRow>
      <KeyValueRow label="Best trade" tone="good">{money(s.best, c, { sign: true })}</KeyValueRow>
      <KeyValueRow label="Worst trade" tone="bad">{money(s.worst, c, { sign: true })}</KeyValueRow>
      <KeyValueRow label="Reward to risk" tone="muted">{ratio(s.risk_reward)}</KeyValueRow>
    </Panel>
  )
}
