import type { TradeStudy } from '@/data/tradeStudy'
import { formatMoney } from '@/shared/money'
import { TradeStudyDialog as Dialog } from '@/shared/study/TradeStudyDialog'
import type { StudyChart, StudyView } from '@/shared/study/view'
import { useStudy } from './useStudy'

const chart = (c: TradeStudy['option']): StudyChart => ({ frame: c.frame, covered: c.covered, bars: c.bars, volumeNote: c.bars.volume_note })

/** The portfolio's trades are still the mock's: its study as the dialog draws one. */
function viewOf(s: TradeStudy): StudyView {
  const percent = s.return_pct === null ? '' : ` (${s.return_pct > 0 ? '+' : ''}${s.return_pct.toFixed(1)}%)`
  return {
    symbol: s.symbol, contractLabel: s.contract_label, direction: s.direction, qty: s.qty, currency: s.currency, zone: s.zone,
    by: { kind: s.how.by_hand ? 'HAND' : 'SCANNER', scanner: s.how.scanner, trigger: s.how.trigger },
    vog: s.how.vog, shield: s.how.shield, target: s.how.target_pct === null ? null : `+${String(s.how.target_pct)}%`,
    entry: { t: s.entry.t, price: s.entry.option_price }, exit: { t: s.exit.t, price: s.exit.option_price }, exitReason: s.exit_reason,
    result: { sign: Math.sign(s.pnl), text: `${formatMoney(s.pnl, s.currency, { sign: true })}${percent}` },
    fills: s.fills.map((f) => ({ t: f.t, side: f.side, qty: f.qty, price: f.option_price, instrumentPrice: f.underlying_price })),
    charts: { instrument: chart(s.underlying), option: chart(s.option) },
  }
}

export function TradeStudyDialog({ tradeId, onClose }: { readonly tradeId: string; readonly onClose: () => void }) {
  const feed = useStudy(tradeId)
  return <Dialog tradeId={tradeId} study={feed.state === 'ready' ? viewOf(feed.value) : null} problem={feed.state === 'failed' ? 'This trade’s charts could not be loaded.' : null} onClose={onClose} />
}
