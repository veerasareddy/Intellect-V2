/**
 * The always-available entry point to "why is the engine not trading?".
 *
 * Collapsed to a single quiet line so it costs nothing when everything is fine,
 * but it is ALWAYS there — the question gets asked when someone is already
 * confused, and that is the worst moment to go hunting through menus.
 *
 * The strip itself carries the verdict, so a glance answers the question without
 * expanding: green means nothing is blocking, blue means waiting on something
 * that resolves itself, amber means a real block with an action.
 */

import { useCallback, useEffect, useState } from 'react'

import { WhyNotTrading } from './WhyNotTrading'

const POLL_MS = 30_000

type Verdict = 'trading' | 'waiting' | 'blocked' | 'unknown'

const STRIP = {
  trading: { color: '#4ade80', icon: '✓', text: 'Engine ready — nothing is blocking automated trading' },
  waiting: { color: '#93c5fd', icon: '⏳', text: 'Engine waiting' },
  blocked: { color: '#fbbf24', icon: '⏸', text: 'Automated trading is paused' },
  unknown: { color: '#94a3b8', icon: '?', text: 'Engine state unknown' },
} as const

export function WhyNotTradingLauncher() {
  const [open, setOpen] = useState(false)
  const [verdict, setVerdict] = useState<Verdict>('unknown')
  const [headline, setHeadline] = useState('')

  const load = useCallback(async () => {
    try {
      const res = await fetch('/api/system/why-not-trading', { cache: 'no-store' })
      if (!res.ok) return
      const body = await res.json()
      const d = body?.data ?? body
      if (d?.verdict) {
        setVerdict(d.verdict as Verdict)
        setHeadline(String(d.headline ?? ''))
      }
    } catch { /* keep the last known verdict */ }
  }, [])

  useEffect(() => {
    load()
    const id = window.setInterval(load, POLL_MS)
    return () => window.clearInterval(id)
  }, [load])

  const s = STRIP[verdict] ?? STRIP.unknown

  if (open) {
    return (
      <div style={{ padding: '12px 12px 0' }}>
        <WhyNotTrading onClose={() => setOpen(false)} />
      </div>
    )
  }

  return (
    <div style={{ padding: '10px 12px 0' }}>
      <button
        type="button"
        onClick={() => setOpen(true)}
        aria-expanded={false}
        style={{
          width: '100%',
          display: 'flex', alignItems: 'center', gap: 10,
          padding: '8px 13px',
          borderRadius: 9,
          border: `1px solid ${s.color}33`,
          background: 'rgba(15,23,42,0.55)',
          cursor: 'pointer',
          textAlign: 'left',
        }}
      >
        <span aria-hidden="true" style={{
          flexShrink: 0, width: 17, height: 17, borderRadius: '50%',
          display: 'flex', alignItems: 'center', justifyContent: 'center',
          fontSize: 10, fontWeight: 800,
          background: `${s.color}1f`, color: s.color, border: `1px solid ${s.color}44`,
        }}>{s.icon}</span>

        <span style={{ fontSize: 11.5, color: '#cbd5e1', flex: 1, minWidth: 0 }}>
          {verdict === 'trading' ? s.text : (headline || s.text)}
        </span>

        <span style={{
          flexShrink: 0, fontSize: 10, fontWeight: 700, color: s.color,
          letterSpacing: '0.4px', textTransform: 'uppercase',
        }}>
          Why?
        </span>
      </button>
    </div>
  )
}

export default WhyNotTradingLauncher
