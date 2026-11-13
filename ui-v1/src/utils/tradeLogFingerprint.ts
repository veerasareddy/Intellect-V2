/**
 * Content fingerprint for the Portfolio Trade Log memo.
 *
 * PortfolioRiskPage polls every 2s and memoizes the trade log so 100+ rows are
 * not re-reconciled on every poll. The memo is keyed on this fingerprint.
 *
 * KIRO-22: it must cover EVERY row's display state. The previous key was
 * (length, first id, first exit, last id). The backend orders the log as
 * [open..., closed newest-first], so when an open trade that is not row 0
 * closes it only moves between blocks — length, first and last row are
 * unchanged — and the page kept rendering it as OPEN / "⏳ pending" / P&L "—".
 * A joined string over ~110 rows is cheap; the memo still prevents re-renders
 * when nothing changed.
 */
export interface TradeLogFingerprintRow {
  trade_id?: string | null
  exit_price?: number | null
  pnl?: number | null
  pct?: number | null
  outcome?: string | null
  qty?: number | string | null
}

export function tradeLogFingerprint(rows: readonly TradeLogFingerprintRow[]): string {
  let key = String(rows.length)
  for (const r of rows) {
    key += `|${r.trade_id ?? ''}~${r.outcome ?? ''}~${r.exit_price ?? ''}~${r.pnl ?? ''}~${r.pct ?? ''}~${r.qty ?? ''}`
  }
  return key
}
