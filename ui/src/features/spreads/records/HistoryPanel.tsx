import { useState } from 'react'
import type { SpreadHistoryRow } from '@/data/spreads'
import { downloadText } from '@/shared/download'
import { etDate } from '@/shared/etTime'
import { Pager } from '@/shared/Pager'
import { Panel } from '@/shared/Panel'
import { filterHistory, historyCsv, historyHtml, NO_FILTER, optionsOf, pageOf, type HistoryFilter } from '../logic/history'
import { HistoryFilters } from './HistoryFilters'
import { HistoryTable } from './HistoryTable'
import styles from './Records.module.css'
const stamp = (): string => etDate(Date.now())
/** Closed spreads: narrow them, page through them, and take the narrowed list away as CSV or as a page of its own. */
export function HistoryPanel({ rows, rangeText }: { rows: readonly SpreadHistoryRow[]; rangeText: string }) {
  const [filter, setFilter] = useState<HistoryFilter>(NO_FILTER)
  const [per, setPer] = useState(25)
  const [page, setPage] = useState(0)
  const shown = filterHistory(rows, filter)
  const current = pageOf(shown, page, per)
  const { symbols, exits } = optionsOf(rows, filter)
  const first = shown.length === 0 ? 0 : current.page * per + 1
  const take = (kind: 'csv' | 'html'): void => {
    if (kind === 'csv') downloadText(`spreads-closed-${stamp()}.csv`, historyCsv(shown))
    else downloadText(`spreads-closed-${stamp()}.html`, historyHtml(shown, 'Closed spreads', `Made ${stamp()} · ${rangeText}`), 'text/html;charset=utf-8')
  }
  const actions = (
    <span className={styles.exports}>
      <button type="button" disabled={shown.length === 0} onClick={() => { take('csv') }}>Export CSV</button>
      <button type="button" disabled={shown.length === 0} onClick={() => { take('html') }}>Export page</button>
    </span>
  )
  return (
    <Panel title={`Trade history (${String(rows.length)})`} headerRight={actions}>
      <HistoryFilters filter={filter} symbols={symbols} exits={exits} per={per} onFilter={(f) => { setFilter(f); setPage(0) }} onPer={(n) => { setPer(n); setPage(0) }} />
      <HistoryTable rows={current.rows} empty={rows.length === 0 ? `Nothing closed ${rangeText}.` : 'No closed spread matches these filters.'} />
      <div className={styles.foot}>
        <span role="status">{shown.length === 0 ? 'Nothing to show' : `Showing ${String(first)}–${String(first + current.rows.length - 1)} of ${String(shown.length)}${shown.length < rows.length ? ` (${String(rows.length)} closed ${rangeText})` : ''}`}</span>
        <Pager page={current.page} pages={current.pages} label="Closed spreads pages" onChange={setPage} />
      </div>
    </Panel>
  )
}
