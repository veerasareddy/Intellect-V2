import { useInstruments } from '../../hooks/useInstruments'

// Fallback while instruments load from API
const FALLBACK_INSTRUMENTS = ['ES', 'SPX', 'SPY', 'QQQ', 'NQ', 'IWM', 'TQQQ', 'GLD'] as const

interface InstrumentSelectorProps {
  value: string
  onChange: (symbol: string) => void
  /** Target symbol currently being switched to — shows a pulsing ring on that tab */
  switching?: string | null
}

export function InstrumentSelector({ value, onChange, switching }: InstrumentSelectorProps) {
  const { tradeable, isLoading } = useInstruments()

  // Use registry-driven list once loaded, fallback during loading
  const symbols = tradeable.length > 0
    ? tradeable.map(i => i.symbol)
    : [...FALLBACK_INSTRUMENTS]

  return (
    <div style={{ display: 'flex', gap: 3 }}>
      {/* Keyframe for the pulsing ring on the pending tab */}
      <style>{`
        @keyframes is-pulse {
          0%, 100% { box-shadow: 0 0 0 0 rgba(125,211,252,0.5); }
          50%       { box-shadow: 0 0 0 4px rgba(125,211,252,0); }
        }
        @keyframes is-spin {
          to { transform: rotate(360deg); }
        }
      `}</style>

      {symbols.map((sym) => {
        const active   = value === sym
        const pending  = switching === sym   // this tab is the switch target
        const blocked  = switching != null && !active && !pending  // disable other tabs

        return (
          <button
            key={sym}
            type="button"
            disabled={blocked}
            onClick={() => !blocked && !pending && onChange(sym)}
            style={{
              padding: '5px 16px',
              borderRadius: 4,
              border: pending
                ? '1px solid rgba(125,211,252,0.7)'
                : active
                  ? '1px solid var(--accent-gold)'
                  : '1px solid var(--border-panel)',
              background: pending
                ? 'rgba(125,211,252,0.10)'
                : active
                  ? 'rgba(210,177,95,0.12)'
                  : 'var(--bg-panel-alt)',
              color: pending
                ? '#7dd3fc'
                : active
                  ? 'var(--accent-gold)'
                  : 'var(--text-muted)',
              fontWeight: 700,
              fontSize: '0.78rem',
              fontFamily: "'SF Mono', 'Fira Code', Consolas, monospace",
              cursor: blocked ? 'not-allowed' : 'pointer',
              transition: 'all 0.15s ease',
              letterSpacing: '0.5px',
              opacity: blocked ? 0.38 : isLoading ? 0.7 : 1,
              // Pulsing glow ring only on the target tab
              animation: pending ? 'is-pulse 1.2s ease-in-out infinite' : undefined,
              display: 'flex', alignItems: 'center', gap: 5,
              position: 'relative',
            }}
          >
            {pending && (
              /* Tiny spinner next to the symbol name */
              <span style={{
                display: 'inline-block',
                width: 9, height: 9, borderRadius: '50%',
                border: '1.5px solid rgba(125,211,252,0.25)',
                borderTopColor: '#7dd3fc',
                animation: 'is-spin 0.75s linear infinite',
                flexShrink: 0,
              }} />
            )}
            {sym}
          </button>
        )
      })}
    </div>
  )
}
