// Trade Logs (docs/ui/wireframes/trade-logs.md, REQ-UI-038, REQ-UI-039).
// Every closed single-leg trade. Spread logs live in the Spread Manager.
import { useMemo, useState } from 'react'
import { useTopic } from '../../client'
import { VENUE_LABEL } from '../../contract/instrument'
import type { Book, ReceiptView } from '../../contract/live'
import { PageHeader } from '../../app/Shell'
import { useUi } from '../../app/store'
import { Btn, etTime, hms, money, pct, SectionCard, signColor, StatusBadge, toast } from '../../dna/components'
import { exitShort } from '../dashboard/DashboardPage'
import { latestReceipts } from '../shared'

type Sort = 'time' | 'net' | 'held'
const EXITS = ['target', 'hard stop', 'time stop', 'soft stop', 'max hold', 'manual', 'EOD']

export default function TradeLogsPage() {
  const receipts = useTopic<ReceiptView[]>('receipts')
  const set = useUi((s) => s.set)
  const blank = { q: '', inst: '', strategy: '', result: '', exit: '' }
  const [f, setF] = useState(blank)
  const [books, setBooks] = useState<Set<Book>>(new Set(['PAPER', 'LIVE', 'DRY']))
  const [sort, setSort] = useState<Sort>('time')
  const all = useMemo(() => latestReceipts(receipts ?? []), [receipts])
  const strategies = [...new Set(all.map((r) => r.strategy))]
  const rows = all.filter((r) => books.has(r.book)
    && (!f.q || `${r.tradeRef} ${r.contract} ${r.strategy}`.toLowerCase().includes(f.q.toLowerCase()))
    && (!f.inst || r.contract.startsWith(`${f.inst} `)) && (!f.strategy || r.strategy === f.strategy)
    && (!f.result || (f.result === 'win') === Number(r.net) > 0) && (!f.exit || exitShort(r.exitReason) === f.exit))
    .sort((a, b) => sort === 'net' ? Number(b.net) - Number(a.net) : sort === 'held' ? b.holdS - a.holdS : b.lastExitTs - a.lastExitTs)
  const real = rows.filter((r) => r.book !== 'DRY')
  const net = real.reduce((s, r) => s + Number(r.net), 0)
  const wins = real.filter((r) => Number(r.net) > 0).length

  const exportCsv = () => {
    const head = ['closed_et', 'trade', 'contract', 'strategy', 'direction', 'qty', 'entry_vwap', 'exit_vwap', 'gross', 'fees', 'net', 'return_pct', 'held_s', 'exit', 'broker', 'book', 'status', 'revision']
    const esc = (v: unknown) => `"${String(v).replace(/"/g, '""')}"`
    const lines = rows.map((r) => [etTime(r.lastExitTs), r.tradeRef, r.contract, r.strategy, r.direction, r.qty, r.entryVwap, r.exitVwap, r.gross, r.fees, r.net, r.returnPct.toFixed(2), r.holdS, exitShort(r.exitReason), r.venue, r.book, r.status, r.revision].map(esc).join(','))
    const a = document.createElement('a')
    a.href = URL.createObjectURL(new Blob([[head.join(','), ...lines].join('\n')], { type: 'text/csv' }))
    a.download = 'intellect-trade-logs.csv'; a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 1000)
    toast('ok', `Exported ${rows.length} trades`)
  }
  const sel = (k: keyof typeof blank, label: string, opts: string[]) => (
    <select className="input" value={f[k]} onChange={(e) => setF({ ...f, [k]: e.target.value })} aria-label={label}><option value="">{label}: all</option>{opts.map((o) => <option key={o} value={o}>{o}</option>)}</select>
  )

  return (
    <div className="page" data-testid="logs-page">
      <PageHeader title="Trade Logs">
        <span className="grow" />
        <Btn onClick={exportCsv} disabled={!rows.length} testId="export-csv">⇩ Export CSV</Btn>
      </PageHeader>
      <SectionCard testId="log-filters">
        <div className="row wrap">
          <input className="input" placeholder="search trade, contract, lane" value={f.q} onChange={(e) => setF({ ...f, q: e.target.value })} aria-label="Search trades" style={{ width: 220 }} />
          {sel('inst', 'Instrument', ['SPX', 'SPY', 'ES', 'NQ', 'QQQ', 'IWM'])}{sel('strategy', 'Strategy', strategies)}{sel('result', 'Result', ['win', 'loss'])}{sel('exit', 'Exit', EXITS)}
          <div className="seg" role="group" aria-label="Book filter">{(['PAPER', 'LIVE', 'DRY'] as Book[]).map((b) => <button key={b} type="button" aria-pressed={books.has(b)} onClick={() => setBooks((s) => { const n = new Set(s); if (n.has(b)) n.delete(b); else n.add(b); return n })}>{b === 'DRY' ? 'DRY 🧪' : b}</button>)}</div>
          <Btn size="sm" onClick={() => setF(blank)}>clear</Btn>
          <span className="grow" />
          <span className="mono" data-testid="log-summary">{real.length} trades · <span style={{ color: signColor(net) }}>{money(net.toFixed(2), { sign: true })}</span> · {real.length ? Math.round((wins / real.length) * 100) : 0}% win{rows.length > real.length ? ` · +${rows.length - real.length} DRY not counted` : ''}</span>
        </div>
      </SectionCard>
      <SectionCard style={{ marginTop: 8 }} testId="log-table">
        {!rows.length ? <div className="empty">No closed trades for this filter</div> : (
          <table className="tbl" data-testid="logs-table">
            <thead><tr>
              <th><button type="button" className="btn sm" onClick={() => setSort('time')} aria-pressed={sort === 'time'}>Closed {sort === 'time' ? '▾' : ''}</button></th><th>Trade#</th><th>Contract</th><th>Strategy</th><th>Dir</th><th className="r">Qty</th><th className="r">Entry</th><th className="r">Exit</th><th className="r">Fees</th>
              <th className="r"><button type="button" className="btn sm" onClick={() => setSort('net')} aria-pressed={sort === 'net'}>Net {sort === 'net' ? '▾' : ''}</button></th><th className="r">%</th>
              <th className="r"><button type="button" className="btn sm" onClick={() => setSort('held')} aria-pressed={sort === 'held'}>Held {sort === 'held' ? '▾' : ''}</button></th><th>Exit</th><th>Brk</th><th>Status</th></tr></thead>
            <tbody>{rows.map((r) => (
              <tr key={r.receiptId} className="clickable" tabIndex={0} onClick={() => set({ timelineTrade: r.tradeId })} onKeyDown={(e) => { if (e.key === 'Enter') set({ timelineTrade: r.tradeId }) }} data-testid={`log-${r.tradeRef}`} style={r.book === 'DRY' ? { opacity: 0.7 } : undefined}>
                <td>{etTime(r.lastExitTs)}</td><td className="gold">{r.tradeRef}</td><td>{r.contract}</td><td className="dim">{r.strategy}</td>
                <td className={r.direction === 'CALL' ? 'green' : 'red'}>{r.direction}</td><td className="r">{r.qty}</td><td className="r">{r.entryVwap}</td><td className="r">{r.exitVwap}</td><td className="r dim">{money(r.fees)}</td>
                <td className="r" style={{ color: signColor(r.net), fontWeight: 700 }}>{money(r.net, { sign: true })}</td><td className="r">{pct(r.returnPct, 1)}</td><td className="r">{hms(r.holdS)}</td>
                <td className="dim">{exitShort(r.exitReason)}</td><td className="dim">{VENUE_LABEL[r.venue]}</td>
                <td><StatusBadge tone={r.status === 'FINAL' ? 'green' : r.status === 'REVISED' ? 'purple' : 'amber'} title={r.status === 'PROVISIONAL' ? 'Waiting for broker commissions' : undefined}>{r.status}{r.status === 'REVISED' ? ` v${r.revision}` : ''}</StatusBadge>{r.book === 'DRY' && <span className="badge amber">🧪 DRY</span>}</td>
              </tr>))}</tbody>
          </table>
        )}
      </SectionCard>
    </div>
  )
}
