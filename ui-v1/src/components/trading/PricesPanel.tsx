import { Panel } from '../common/Panel'
import { usePrices } from '../../hooks/usePrices'

export function PricesPanel() {
  const { data } = usePrices()
  const rows = data?.data ?? []
  return (
    <Panel title="Prices" className="span-3">
      <table className="kv-table">
        <thead>
          <tr><th>Symbol</th><th>Price</th></tr>
        </thead>
        <tbody>
          {rows.map((row) => (
            <tr key={row.symbol}>
              <td className="symbol-cell">{row.symbol}</td>
              <td>{row.last?.toFixed(2) ?? '—'}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </Panel>
  )
}
