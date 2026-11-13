import { Panel } from '../common/Panel'
import { useApi } from '../../hooks/useApi'
import { useOrdersSocket } from '../../hooks/useOrdersSocket'

function MetricsPanel({ data }: { data: any }) {
  return (
    <Panel title="Live Order Metrics" className="span-4">
      <div className="stack-sm">
        <div className="metric-row"><span className="muted">Open Orders</span><span>{data?.open_order_count ?? 0}</span></div>
        <div className="metric-row"><span className="muted">Positions</span><span>{data?.position_count ?? 0}</span></div>
        <div className="metric-row"><span className="muted">Recent Fills</span><span>{data?.recent_fills?.length ?? 0}</span></div>
        <div className="metric-row"><span className="muted">Event Seq</span><span>{data?.event_sequence ?? 0}</span></div>
      </div>
    </Panel>
  )
}

function TablePanel({ title, rows }: { title: string; rows: any[] }) {
  return (
    <Panel title={title} className="span-4">
      <div className="stack-sm">
        {rows?.length ? rows.slice(0, 10).map((row, idx) => (
          <div key={idx} className="code-row">{JSON.stringify(row)}</div>
        )) : <div className="muted">No data</div>}
      </div>
    </Panel>
  )
}

export function OrdersPage() {
  const { data } = useApi<any>(['orders-status'], '/api/orders/status', 5000)
  const { message: live } = useOrdersSocket()
  const active = (live as any)?.data ?? data?.data ?? {}
  return (
    <div>
      <header className="page-header">
        <div>
          <h1>Orders & Positions</h1>
          <p className="muted">Live websocket-driven order state, fills, positions, and recent event semantics.</p>
        </div>
      </header>
      <div className="panel-grid content-row">
        <MetricsPanel data={active} />
        <TablePanel title="Open Orders" rows={active.open_orders ?? []} />
        <TablePanel title="Positions" rows={active.positions ?? []} />
      </div>
      <div className="panel-grid content-row">
        <TablePanel title="Recent Fills" rows={active.recent_fills ?? []} />
        <Panel title="Live Order Event Feed" className="span-8">
          <div className="stack-sm">
            {(active.recent_events ?? []).slice(0, 20).map((row: any, idx: number) => (
              <div key={idx} className="code-row">{row.sequence}. {row.event_type} — {JSON.stringify(row.payload)}</div>
            ))}
          </div>
        </Panel>
      </div>
    </div>
  )
}
