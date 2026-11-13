import { useEffect, useRef, useState } from 'react'
import type { ContractQuote } from '../../types/manual-orders'

interface LiveQuotePanelProps {
  quote: ContractQuote | null
  hasSelection: boolean
}

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"

function useFlashValue(value: number | null | undefined) {
  const prev = useRef(value)
  const [flash, setFlash] = useState<string | null>(null)

  useEffect(() => {
    if (value != null && prev.current != null && value !== prev.current) {
      setFlash(value > prev.current ? 'var(--accent-green)' : 'var(--accent-red)')
      const t = setTimeout(() => setFlash(null), 200)
      prev.current = value
      return () => clearTimeout(t)
    }
    prev.current = value
  }, [value])

  return flash
}

function Metric({ label, value, flash }: { label: string; value: string; flash?: string | null }) {
  return (
    <span style={{ display: 'inline-flex', alignItems: 'center', gap: 3 }}>
      <span style={{
        fontSize: '0.62rem',
        color: 'var(--text-muted)',
        fontWeight: 700,
        textTransform: 'uppercase',
        letterSpacing: '0.3px',
      }}>
        {label}
      </span>
      <span style={{
        fontSize: '0.72rem',
        fontFamily: MONO,
        fontWeight: 600,
        color: flash || 'var(--text-primary)',
        transition: 'color 0.2s',
      }}>
        {value}
      </span>
    </span>
  )
}

export function LiveQuotePanel({ quote, hasSelection }: LiveQuotePanelProps) {
  const bidFlash = useFlashValue(quote?.bid)
  const askFlash = useFlashValue(quote?.ask)

  const fmt = (v: number | null | undefined) => (v != null ? v.toFixed(2) : '—')
  const fmtPct = (v: number | null | undefined) => (v != null ? (v * 100).toFixed(1) + '%' : '—')
  const fmtDelta = (v: number | null | undefined) => (v != null ? v.toFixed(3) : '—')

  const metrics = hasSelection && quote
    ? (
      <>
        <Metric label="BID" value={fmt(quote.bid)} flash={bidFlash} />
        <Metric label="ASK" value={fmt(quote.ask)} flash={askFlash} />
        <Metric label="MID" value={fmt(quote.mid)} />
        <Metric label="LAST" value={fmt(quote.last)} />
        <Metric label="IV" value={fmtPct(quote.iv)} />
        <Metric label="Δ" value={fmtDelta(quote.delta)} />
      </>
    )
    : (
      <>
        <Metric label="BID" value="—" />
        <Metric label="ASK" value="—" />
        <Metric label="MID" value="—" />
        <Metric label="LAST" value="—" />
        <Metric label="IV" value="—" />
        <Metric label="Δ" value="—" />
      </>
    )

  return (
    <div style={{
      display: 'flex',
      flexWrap: 'wrap',
      gap: '4px 10px',
      fontFamily: MONO,
      padding: '4px 0',
      borderTop: '1px solid var(--border-panel)',
    }}>
      {quote?.stale && (
        <span style={{
          width: 6,
          height: 6,
          borderRadius: '50%',
          background: 'var(--accent-amber)',
          display: 'inline-block',
          boxShadow: '0 0 6px rgba(251,191,36,0.5)',
          alignSelf: 'center',
        }} title="Stale quote" />
      )}
      {metrics}
    </div>
  )
}
