/**
 * Dense table component matching legacy trading console style.
 * Compact rows, right-aligned numbers, tabular-nums.
 */

import { ReactNode } from 'react'

interface Column<T> {
  key: string
  header: string
  align?: 'left' | 'right' | 'center'
  render: (row: T, index: number) => ReactNode
  width?: string
}

interface Props<T> {
  columns: Column<T>[]
  data: T[]
  rowKey: (row: T, index: number) => string | number
  emptyText?: string
}

export function CompactTable<T>({ columns, data, rowKey, emptyText = 'No data' }: Props<T>) {
  if (data.length === 0) {
    return (
      <div style={{ padding: '12px', textAlign: 'center', color: '#64748b', fontSize: 11 }}>
        {emptyText}
      </div>
    )
  }

  return (
    <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: 11 }}>
      <thead>
        <tr>
          {columns.map((col) => (
            <th
              key={col.key}
              style={{
                padding: '4px 6px',
                borderBottom: '1px solid #1e293b',
                textAlign: col.align || 'left',
                color: '#64748b',
                fontWeight: 600,
                fontSize: 9,
                textTransform: 'uppercase',
                letterSpacing: '0.5px',
                width: col.width,
              }}
            >
              {col.header}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {data.map((row, i) => (
          <tr key={rowKey(row, i)} style={{ borderBottom: '1px solid #0f172a' }}>
            {columns.map((col) => (
              <td
                key={col.key}
                style={{
                  padding: '4px 6px',
                  textAlign: col.align || 'left',
                  fontVariantNumeric: col.align === 'right' ? 'tabular-nums' : undefined,
                }}
              >
                {col.render(row, i)}
              </td>
            ))}
          </tr>
        ))}
      </tbody>
    </table>
  )
}
