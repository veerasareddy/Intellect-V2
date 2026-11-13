import { Panel } from '../common/Panel'
import { StatusBadge } from '../common/StatusBadge'
import { useSystemStatus } from '../../hooks/useMarket'

export function SystemPanel() {
  const { data } = useSystemStatus()
  const d = data?.data
  return (
    <Panel title="System" className="span-3" headerRight={<StatusBadge status={data?.status ?? 'warming'} />}>
      <div className="stack-sm">
        <div className="metric-row"><span className="muted">Running</span><span>{d?.running ? 'YES' : 'NO'}</span></div>
        <div className="metric-row"><span className="muted">Broker</span><span className={d?.broker_connected ? 'positive' : 'negative'}>{d?.broker_connected ? 'Connected' : 'Disconnected'}</span></div>
        <div className="metric-row"><span className="muted">Reconnects</span><span>{d?.reconnect_attempts ?? 0}</span></div>
      </div>
    </Panel>
  )
}
