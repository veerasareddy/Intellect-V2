import { Panel } from '../common/Panel'
import { useInstrumentSummary } from '../../hooks/useMarket'

export function InstrumentPanel() {
  const { data } = useInstrumentSummary()
  const d = data?.data
  return (
    <Panel title="Trading Instrument" className="span-3">
      <div className="stack-sm">
        <div className="metric-row"><span className="muted">Primary</span><span>{d?.primary_trade ?? '—'}</span></div>
        <div className="metric-row"><span className="muted">Execution</span><span>{d?.execution_anchor ?? '—'}</span></div>
        <div className="metric-row"><span className="muted">Regime</span><span className="highlight">{d?.regime ?? '—'}</span></div>
        <div className="chip-wrap">
          {Object.entries(d?.confirmations ?? {}).map(([k, v]) => <span key={k} className="chip">{k}: {v}</span>)}
        </div>
      </div>
    </Panel>
  )
}
