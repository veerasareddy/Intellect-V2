// The engine's study of a trade as the dialog draws one. The frames are the ones the contract names for
// its two charts.
import type { ChartBars, Trade, TradeStudy } from '@/contract/types'
import { chartOf } from '@/shared/chart/engineBars'
import { percentWritten } from '@/shared/decimal'
import type { StudyChart, StudyMoment, StudyView } from '@/shared/study/view'
import { amountSign, amountText } from '../logic/tradeWords'
import { priceNumber } from '../logic/values'

const moment = (at: string | null, price: string | null): StudyMoment | null =>
  (at === null ? null : { t: at, price: priceNumber(price) })

// The engine keeps the bars around the trade, so what it sends is drawn as it is.
const chart = (answer: ChartBars): StudyChart => ({ frame: answer.tf, covered: true, bars: chartOf(answer), volumeNote: answer.vwap === null ? 'No traded volume, so there is no VWAP.' : undefined })

const BY: Readonly<Record<Trade['origin'], StudyView['by']['kind']>> = { MANUAL: 'HAND', EXTERNAL: 'OUTSIDE', STRATEGY: 'SCANNER' }

function result(trade: Trade): StudyView['result'] {
  const sign = amountSign(trade.net)
  if (sign === null) return null
  const share = trade.return_on_premium_pct
  return { sign, text: `${amountText(trade.net)}${share === null ? '' : ` (${percentWritten(share)})`}` }
}

export function viewOf({ trade, vog, shield, target_pct: target, fills, currency, time_zone: zone, trigger, charts }: TradeStudy): StudyView {
  const contract = trade.contract
  const symbol = contract?.instrument ?? trade.other_contract ?? '—'
  return {
    symbol, contractLabel: contract === null ? symbol : `${symbol} ${String(Number(contract.strike))} ${contract.side === 'CALL' ? 'Call' : 'Put'}`,
    direction: contract?.side ?? '', qty: Number(trade.qty), currency, zone,
    by: { kind: BY[trade.origin], scanner: trade.scanner?.name ?? null, trigger },
    vog, shield, target: target === null ? null : `+${percentWritten(target, 0)}`,
    entry: moment(trade.opened, trade.entry_px), exit: moment(trade.closed, trade.exit_px), exitReason: trade.exit_reason, result: result(trade),
    fills: fills.flatMap((f) => {
      const price = priceNumber(f.px)
      return price === null ? [] : [{ t: f.at, side: f.side, qty: Number(f.qty), price, instrumentPrice: priceNumber(f.instrument_px) }]
    }),
    charts: charts === null ? null : { instrument: chart(charts.instrument), option: chart(charts.option) },
  }
}
