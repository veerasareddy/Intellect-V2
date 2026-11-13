import { Panel } from '../common/Panel'
import { StatusBadge } from '../common/StatusBadge'
import { useApi } from '../../hooks/useApi'

export function ScannerContextPanel() {
  const { data } = useApi<any>(['scanner-context'], '/api/scanners/context', 3000)
  const ctx = data?.data
  return (
    <Panel title="Scanner Context" className="span-4" headerRight={<StatusBadge status={data?.status ?? 'warming'} />}>
      <div className="stack-sm">
        <div className="metric-row"><span className="muted">Regime</span><span className="highlight">{ctx?.combined_regime ?? '—'}</span></div>
        <div className="metric-row"><span className="muted">Runtime Source</span><span>{ctx?.runtime_source ?? '—'}</span></div>
        {Object.entries(ctx?.confirmations ?? {}).slice(0, 6).map(([key, value]) => (
          <div key={key} className="metric-row"><span className="muted">{key}</span><span>{String(value)}</span></div>
        ))}
      </div>
    </Panel>
  )
}
