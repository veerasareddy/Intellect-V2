import { Panel } from '../common/Panel'
import { StatusBadge } from '../common/StatusBadge'
import { useReadiness } from '../../hooks/useReadiness'

export function ReadinessPanel() {
  const { data } = useReadiness()
  const rows = data?.data ?? []
  return (
    <Panel title="Market Data" className="span-3" headerRight={<StatusBadge status={data?.status ?? 'warming'} />}>
      <div className="stack-sm">
        {rows.map((row) => (
          <div key={row.component} className="metric-row">
            <span className="muted">{row.component}</span>
            <span className={`status-text ${row.status}`}>{row.status}</span>
          </div>
        ))}
      </div>
    </Panel>
  )
}
