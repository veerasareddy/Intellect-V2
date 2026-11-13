import { useState } from 'react'

export interface EventDetailRendererProps {
  details: unknown
  mode?: 'trader' | 'debug'
}

/** Convert snake_case or camelCase key to a human-readable label. */
function humanizeKey(key: string): string {
  return key
    .replace(/_/g, ' ')
    .replace(/([a-z])([A-Z])/g, '$1 $2')
    .replace(/\b\w/g, (c) => c.toUpperCase())
    .trim()
}

/** Return a safe display string for a primitive value. */
function displayValue(value: unknown): string {
  if (value === null || value === undefined) return '—'
  if (typeof value === 'number' && value === 0) return '—'
  if (typeof value === 'string' && value.trim() === '') return '—'
  if (typeof value === 'boolean') return value ? 'Yes' : 'No'
  if (typeof value === 'number' || typeof value === 'string') return String(value)
  // Anything else is not a primitive — caller should handle
  return '—'
}

function isPrimitive(value: unknown): boolean {
  if (value === null || value === undefined) return true
  const t = typeof value
  return t === 'string' || t === 'number' || t === 'boolean'
}

function isLabelValueObject(item: unknown): item is { label: string; value: unknown } {
  if (!item || typeof item !== 'object' || Array.isArray(item)) return false
  return 'label' in item && 'value' in item
}

function isPlainObject(value: unknown): value is Record<string, unknown> {
  return !!value && typeof value === 'object' && !Array.isArray(value)
}

function CollapsibleRaw({ value }: { value: unknown }) {
  const [open, setOpen] = useState(false)
  return (
    <div className="event-detail-raw">
      <button
        type="button"
        className="event-detail-raw__toggle"
        onClick={() => setOpen((prev) => !prev)}
        style={{
          background: 'none',
          border: 'none',
          color: '#7cb4ff',
          cursor: 'pointer',
          fontSize: '0.85rem',
          padding: '2px 0',
        }}
      >
        {open ? '▾ Raw Details' : '▸ Raw Details'}
      </button>
      {open ? (
        <pre
          style={{
            background: 'rgba(0,0,0,0.3)',
            borderRadius: '6px',
            padding: '8px',
            fontSize: '0.8rem',
            color: '#a9b7d4',
            overflowX: 'auto',
            margin: '4px 0 0',
          }}
        >
          {JSON.stringify(value, null, 2)}
        </pre>
      ) : null}
    </div>
  )
}

function KeyValueRow({ label, value }: { label: string; value: string }) {
  return (
    <div
      className="event-detail-row"
      style={{ display: 'flex', gap: '8px', padding: '2px 0', fontSize: '0.88rem' }}
    >
      <span style={{ color: '#a9b7d4', minWidth: '100px', flexShrink: 0 }}>{label}</span>
      <span style={{ color: '#edf3ff' }}>{value}</span>
    </div>
  )
}

/**
 * Renders event details safely — never produces [object Object] or raw JSON in Trader Mode.
 *
 * Rules:
 * - Array of {label, value} → key-value rows
 * - Plain object → flatten keys to labeled rows
 * - null/undefined/0/"" → "—"
 * - Nested objects in Trader Mode → "Additional details available"
 * - Nested objects in Debug Mode → collapsible <pre> with JSON.stringify
 * - Never renders [object Object]
 */
export function EventDetailRenderer({ details, mode = 'trader' }: EventDetailRendererProps) {
  // null / undefined / primitives
  if (details === null || details === undefined) {
    return <span style={{ color: '#a9b7d4' }}>—</span>
  }

  if (isPrimitive(details)) {
    return <span style={{ color: '#edf3ff' }}>{displayValue(details)}</span>
  }

  // Array of {label, value} objects
  if (Array.isArray(details)) {
    const allLabelValue = details.length > 0 && details.every(isLabelValueObject)
    if (allLabelValue) {
      return (
        <div className="event-detail-rows">
          {details.map((item, i) => {
            const lv = item as { label: string; value: unknown }
            const val = isPrimitive(lv.value)
              ? displayValue(lv.value)
              : mode === 'debug'
                ? undefined
                : 'Additional details available'
            if (val !== undefined) {
              return <KeyValueRow key={`${lv.label}-${i}`} label={humanizeKey(String(lv.label))} value={val} />
            }
            // Debug mode: show nested as collapsible
            return (
              <div key={`${lv.label}-${i}`} style={{ padding: '2px 0' }}>
                <span style={{ color: '#a9b7d4', fontSize: '0.88rem' }}>{humanizeKey(String(lv.label))}</span>
                <CollapsibleRaw value={lv.value} />
              </div>
            )
          })}
        </div>
      )
    }

    // Mixed array — render each item safely
    return (
      <div className="event-detail-rows">
        {details.map((item, i) => {
          if (isPrimitive(item)) {
            const text = displayValue(item)
            return text !== '—' ? (
              <div key={`item-${i}`} style={{ color: '#edf3ff', fontSize: '0.88rem', padding: '2px 0' }}>
                {text}
              </div>
            ) : null
          }
          if (isLabelValueObject(item)) {
            const val = isPrimitive(item.value) ? displayValue(item.value) : (mode === 'debug' ? undefined : 'Additional details available')
            if (val !== undefined) {
              return <KeyValueRow key={`lv-${i}`} label={humanizeKey(String(item.label))} value={val} />
            }
            return (
              <div key={`lv-${i}`} style={{ padding: '2px 0' }}>
                <span style={{ color: '#a9b7d4', fontSize: '0.88rem' }}>{humanizeKey(String(item.label))}</span>
                <CollapsibleRaw value={item.value} />
              </div>
            )
          }
          // Non-primitive, non-label-value item
          if (mode === 'debug') {
            return <CollapsibleRaw key={`raw-${i}`} value={item} />
          }
          return (
            <div key={`collapsed-${i}`} style={{ color: '#a9b7d4', fontSize: '0.85rem', fontStyle: 'italic', padding: '2px 0' }}>
              Additional details available
            </div>
          )
        })}
      </div>
    )
  }

  // Plain object — flatten keys to labeled rows
  if (isPlainObject(details)) {
    const entries = Object.entries(details)
    if (entries.length === 0) {
      return <span style={{ color: '#a9b7d4' }}>—</span>
    }
    return (
      <div className="event-detail-rows">
        {entries.map(([key, value]) => {
          if (isPrimitive(value)) {
            return <KeyValueRow key={key} label={humanizeKey(key)} value={displayValue(value)} />
          }
          // Nested object/array
          if (mode === 'debug') {
            return (
              <div key={key} style={{ padding: '2px 0' }}>
                <span style={{ color: '#a9b7d4', fontSize: '0.88rem' }}>{humanizeKey(key)}</span>
                <CollapsibleRaw value={value} />
              </div>
            )
          }
          return (
            <div key={key} style={{ display: 'flex', gap: '8px', padding: '2px 0', fontSize: '0.88rem' }}>
              <span style={{ color: '#a9b7d4', minWidth: '100px', flexShrink: 0 }}>{humanizeKey(key)}</span>
              <span style={{ color: '#a9b7d4', fontStyle: 'italic' }}>Additional details available</span>
            </div>
          )
        })}
      </div>
    )
  }

  // Fallback — should not happen, but never render [object Object]
  if (mode === 'debug') {
    return <CollapsibleRaw value={details} />
  }
  return (
    <span style={{ color: '#a9b7d4', fontStyle: 'italic' }}>Additional details available</span>
  )
}
