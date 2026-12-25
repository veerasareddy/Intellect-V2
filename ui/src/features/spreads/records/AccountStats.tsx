import type { SpreadAccount } from '@/data/spreads'
import { formatHold } from '@/shared/duration'
import { pnlTone } from '@/shared/tone'
import { money, percent, signed } from '../logic/format'
import styles from './Account.module.css'
type Tone = 'good' | 'bad' | 'muted' | 'gold'
interface Cell { readonly label: string; readonly value: string; readonly tone: Tone }
const toneOf = (n: number | null): Tone => { if (n === null) return 'muted'; const t = pnlTone(n); return t === 'good' ? 'good' : t === 'bad' ? 'bad' : 'muted' }
const streakText = (s: SpreadAccount['grid']['streak']): string => (s === null ? '—' : `${String(s.length)}${s.kind === 'WIN' ? 'W' : 'L'}`)
/** The twelve figures of the account, in the order the eye reads them. A money figure is a dash when the spreads are in more than one currency. */
function cells(g: SpreadAccount['grid'], cur: string | null): Cell[] {
  const m = (n: number | null): string => (cur === null || n === null ? '—' : money(n, cur))
  const sm = (n: number | null): string => (cur === null || n === null ? '—' : signed(n, cur))
  return [
    { label: 'Net P/L', value: sm(g.net), tone: cur === null ? 'muted' : toneOf(g.net) }, { label: 'Win rate', value: percent(g.win_rate), tone: 'gold' },
    { label: 'Profit factor', value: g.profit_factor === null ? (g.trades === 0 ? '—' : 'no losses') : g.profit_factor.toFixed(2), tone: 'gold' }, { label: 'Expectancy', value: sm(g.expectancy), tone: cur === null ? 'muted' : toneOf(g.expectancy) },
    { label: 'Avg win', value: sm(g.avg_win), tone: 'good' }, { label: 'Avg loss', value: sm(g.avg_loss), tone: 'bad' },
    { label: 'Best', value: sm(g.best), tone: 'good' }, { label: 'Worst', value: sm(g.worst), tone: 'bad' },
    { label: 'Max drawdown', value: m(g.max_drawdown), tone: g.max_drawdown < 0 ? 'bad' : 'muted' }, { label: 'Streak', value: streakText(g.streak), tone: g.streak?.kind === 'LOSS' ? 'bad' : 'good' },
    { label: 'Avg hold', value: g.avg_hold_s === null ? '—' : formatHold(g.avg_hold_s), tone: 'gold' }, { label: 'Trades', value: String(g.trades), tone: 'gold' },
  ]
}
export function AccountStats({ grid, currency }: { grid: SpreadAccount['grid']; currency: string | null }) {
  return (
    <dl className={styles.grid} aria-label="Spread statistics">
      {cells(grid, currency).map((c) => <div key={c.label}><dt>{c.label}</dt><dd data-tone={c.tone}>{c.value}</dd></div>)}
    </dl>
  )
}
