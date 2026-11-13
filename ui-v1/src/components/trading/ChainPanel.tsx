import { Panel } from '../common/Panel'
import { StatusBadge } from '../common/StatusBadge'
import { useChain } from '../../hooks/useChain'

export function ChainPanel({ symbol, title }: { symbol: 'SPX' | 'ES'; title: string }) {
  const { data } = useChain(symbol)
  const chain = data?.data
  return (
    <Panel title={title} className="span-6" headerRight={<StatusBadge status={data?.status ?? 'warming'} />}>
      <div className="stack-sm">
        <div className="metric-row"><span className="muted">Expiry</span><span>{chain?.expiry ?? '—'}</span></div>
        <div className="metric-row"><span className="muted">ATM</span><span>{chain?.atm_strike ?? '—'}</span></div>
        <div className="metric-row"><span className="muted">Window</span><span>ATM±{chain?.width ?? 0}</span></div>
        <div className="metric-row"><span className="muted">Contracts</span><span>{chain ? `${chain.contracts_live}/${chain.contracts_expected}` : '—'}</span></div>
        <div className="mini-contracts">{chain?.contract_keys.slice(0, 4).map((key) => <span key={key} className="chip">{key.split(':').slice(2).join(':')}</span>)}</div>
      </div>
    </Panel>
  )
}
