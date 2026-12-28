import type { StatsSummary } from '@/contract/types'
import { written } from '@/shared/decimal'
import { amountSign, amountText, fallText, toneOfSign } from '@/shared/figures'
import { KeyValueRow } from '@/shared/KeyValueRow'
import { Panel } from '@/shared/Panel'

const trades = (n: number): string => `${String(n)} ${n === 1 ? 'trade' : 'trades'}`

type Line = readonly [label: string, tone: 'good' | 'bad' | 'muted', value: string]

function lines(s: StatsSummary): readonly Line[] {
  return [
    ['Longest win streak', 'good', trades(s.win_streak)],
    ['Longest loss streak', s.loss_streak > 0 ? 'bad' : 'muted', trades(s.loss_streak)],
    ['Deepest fall', amountSign(s.max_drawdown) !== 0 ? 'bad' : 'muted', fallText(s.max_drawdown)],
    ['Now below peak', 'muted', amountSign(s.from_peak) === 0 ? 'at its peak' : amountText(s.from_peak, false)],
    ['Best trade', toneOfSign(amountSign(s.best)), amountText(s.best)],
    ['Worst trade', toneOfSign(amountSign(s.worst)), amountText(s.worst)],
    ['Reward to risk', 'muted', written(s.risk_reward)],
  ]
}

const LABELS = ['Longest win streak', 'Longest loss streak', 'Deepest fall', 'Now below peak', 'Best trade', 'Worst trade', 'Reward to risk'] as const

/** The best and worst of it: streaks, the deepest fall, the best and worst trade, and the reward against the risk. */
export function RiskStreaks({ summary }: { summary: StatsSummary | null }) {
  const shown: readonly Line[] = summary === null ? LABELS.map((label) => [label, 'muted', '—']) : lines(summary)
  return (
    <Panel title="Risk and streaks">
      {shown.map(([label, tone, value]) => <KeyValueRow key={label} label={label} tone={tone}>{value}</KeyValueRow>)}
    </Panel>
  )
}
