// Shared DNA components (docs/ui/dna.md). Pages never redefine these (L14).
import { useEffect, useRef, type CSSProperties, type ReactNode } from 'react'
import { create } from 'zustand'

export type Tone = 'neutral' | 'live' | 'warn' | 'offline' | 'gold' | 'purple' | 'cyan'

export type Accent = 'gold' | 'green' | 'red' | 'cyan' | 'purple' | 'amber' | 'blue'

export function SectionCard({ title, subtitle, right, children, className = '', style, testId, icon }: { title?: string; subtitle?: ReactNode; right?: ReactNode; children: ReactNode; className?: string; style?: CSSProperties; testId?: string; icon?: ReactNode }) {
  return (
    <section className={`card ${className}`} style={style} data-testid={testId} aria-label={title}>
      {title !== undefined && (
        <div className="card-head">
          {icon && <span className="card-icon">{icon}</span>}
          <span className="card-title">{title}</span>
          {subtitle !== undefined && <span className="dim" style={{ fontSize: 12 }}>{subtitle}</span>}
          <span className="card-rule" />
          {right}
        </div>
      )}
      {children}
    </section>
  )
}

export function HeroCard({ label, value, sub, accent, color, testId, icon, tone }: { label: string; value: ReactNode; sub?: ReactNode; accent?: boolean; color?: string; testId?: string; icon?: ReactNode; tone?: Accent }) {
  return (
    <div className={`hero ${accent ? 'accent' : ''} tone-${tone ?? 'gold'}`} data-testid={testId}>
      {icon && <span className="hero-icon" aria-hidden="true">{icon}</span>}
      <div className="hero-label">{label}</div>
      <div className="hero-value" style={{ color }}>{value}</div>
      {sub !== undefined && <div className="hero-sub">{sub}</div>}
    </div>
  )
}

/** Circular gauge (V1 signature): value 0…1, centre text. */
export function Ring({ value, size = 64, stroke = 5, color = 'var(--green)', text, label }: { value: number; size?: number; stroke?: number; color?: string; text: ReactNode; label?: string }) {
  const r = (size - stroke) / 2, c = 2 * Math.PI * r, v = Math.max(0, Math.min(1, value))
  return (
    <span className="ring" style={{ width: size, height: size }}>
      <svg width={size} height={size} aria-hidden="true">
        <circle cx={size / 2} cy={size / 2} r={r} fill="none" stroke="rgba(148,163,184,0.12)" strokeWidth={stroke} />
        <circle cx={size / 2} cy={size / 2} r={r} fill="none" stroke={color} strokeWidth={stroke} strokeLinecap="round" strokeDasharray={`${v * c} ${c}`} transform={`rotate(-90 ${size / 2} ${size / 2})`} style={{ filter: `drop-shadow(0 0 4px ${color})`, transition: 'stroke-dasharray .4s' }} />
      </svg>
      <span className="ring-text"><span className="ring-value" style={{ color, fontSize: size >= 70 ? 15 : 12 }}>{text}</span>{label && <span className="ring-label">{label}</span>}</span>
    </span>
  )
}

/** Signed money in a tinted pill (tables, lists). */
export function Pnl({ value, testId }: { value: string | number | null | undefined; testId?: string }) {
  if (value === null || value === undefined || value === '') return <span className="pnl flat">—</span>
  const n = Number(value)
  return <span className={`pnl ${n > 0 ? 'up' : n < 0 ? 'down' : 'flat'}`} data-testid={testId}>{money(String(value), { sign: true })}</span>
}

export function Chip({ tone = 'neutral', children, title, testId, pulse }: { tone?: Tone; children: ReactNode; title?: string; testId?: string; pulse?: boolean }) {
  return <span className={`chip ${tone === 'neutral' ? '' : tone} ${pulse ? 'pulse' : ''}`} title={title} data-testid={testId}>{children}</span>
}

export function StatusBadge({ tone, children, title }: { tone: 'green' | 'red' | 'amber' | 'cyan' | 'gold' | 'purple' | 'dim'; children: ReactNode; title?: string }) {
  return <span className={`badge ${tone} ${tone === 'dim' ? '' : tone}`} title={title}>{children}</span>
}

export function Btn({ tone, size, onClick, children, disabled, title, testId, type = 'button' }: { tone?: 'gold' | 'green' | 'red' | 'blue' | 'purple' | 'primary'; size?: 'sm' | 'lg'; onClick?: () => void; children: ReactNode; disabled?: boolean; title?: string; testId?: string; type?: 'button' | 'submit' }) {
  return <button type={type} className={`btn ${tone ?? ''} ${size ?? ''}`} onClick={onClick} disabled={disabled} title={title} data-testid={testId}>{children}</button>
}

export function Seg<T extends string>({ value, options, onChange, label, testId }: { value: T; options: { v: T; label: ReactNode }[]; onChange: (v: T) => void; label: string; testId?: string }) {
  return (
    <div className="seg" role="group" aria-label={label} data-testid={testId}>
      {options.map((o) => <button key={o.v} type="button" aria-pressed={o.v === value} onClick={() => onChange(o.v)}>{o.label}</button>)}
    </div>
  )
}

export function Modal({ title, onClose, children, testId, width }: { title: string; onClose: () => void; children: ReactNode; testId?: string; width?: number }) {
  const ref = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const k = (e: KeyboardEvent) => { if (e.key === 'Escape') onClose() }
    window.addEventListener('keydown', k)
    ref.current?.querySelector<HTMLElement>('button, input, select')?.focus()
    return () => window.removeEventListener('keydown', k)
  }, [onClose])
  return (
    <div className="backdrop" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose() }}>
      <div className="modal" role="dialog" aria-modal="true" aria-label={title} ref={ref} data-testid={testId} style={width ? { width } : undefined}>
        <div className="modal-title">{title}</div>
        {children}
      </div>
    </div>
  )
}

export function Drawer({ title, onClose, children, testId }: { title: string; onClose: () => void; children: ReactNode; testId?: string }) {
  useEffect(() => {
    const k = (e: KeyboardEvent) => { if (e.key === 'Escape') onClose() }
    window.addEventListener('keydown', k)
    return () => window.removeEventListener('keydown', k)
  }, [onClose])
  return (
    <aside className="drawer" role="dialog" aria-label={title} data-testid={testId}>
      <div className="row" style={{ marginBottom: 10 }}>
        <span style={{ fontSize: 15, fontWeight: 700 }}>{title}</span><span className="card-rule" />
        <Btn size="sm" onClick={onClose} title="Close (Esc)">✕</Btn>
      </div>
      {children}
    </aside>
  )
}

// ── toasts ──────────────────────────────────────────────────────────────────
interface ToastItem { id: number; tone: 'ok' | 'err' | 'info'; msg: string }
export const useToasts = create<{ items: ToastItem[]; push: (tone: ToastItem['tone'], msg: string) => void }>((set) => ({
  items: [],
  push: (tone, msg) => {
    const id = Date.now() + Math.random()
    set((s) => ({ items: [...s.items, { id, tone, msg }].slice(-4) }))
    setTimeout(() => set((s) => ({ items: s.items.filter((t) => t.id !== id) })), 4200)
  },
}))
export const toast = (tone: ToastItem['tone'], msg: string) => useToasts.getState().push(tone, msg)
export function ToastHost() {
  const items = useToasts((s) => s.items)
  return <div className="toasts" role="status" aria-live="polite">{items.map((t) => <div key={t.id} className={`toast ${t.tone}`}>{t.msg}</div>)}</div>
}

// ── value formatting (REQ-UI-027) ───────────────────────────────────────────
/** Money from a decimal string: "+$1,234.50". Absent → "—". */
export function money(dec: string | null | undefined, opts: { sign?: boolean } = {}): string {
  if (dec === null || dec === undefined || dec === '') return '—'
  const n = Number(dec)
  const abs = Math.abs(n).toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })
  return `${n < 0 ? '−' : opts.sign && n > 0 ? '+' : ''}$${abs}`
}
export function px(dec: string | null | undefined): string { return dec === null || dec === undefined || dec === '' ? '—' : Number(dec).toFixed(2) }
export function pct(n: number | null | undefined, dp = 1, sign = true): string { return n === null || n === undefined || !Number.isFinite(n) ? '—' : `${sign && n > 0 ? '+' : ''}${n.toFixed(dp)}%` }
export function signColor(n: number | string | null | undefined): string | undefined { const v = Number(n); return !Number.isFinite(v) || v === 0 ? undefined : v > 0 ? 'var(--green)' : 'var(--red)' }
export function hms(s: number | null | undefined): string {
  if (s === null || s === undefined) return '—'
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), sec = Math.floor(s % 60)
  return h ? `${h}h ${m}m` : m ? `${m}m ${String(sec).padStart(2, '0')}s` : `${sec}s`
}
export function etTime(ms: number, withSec = true): string {
  return new Date(ms).toLocaleTimeString('en-US', { timeZone: 'America/New_York', hour12: false, hour: '2-digit', minute: '2-digit', ...(withSec ? { second: '2-digit' } : {}) })
}

export function AgeBadge({ ms }: { ms: number | null | undefined }) {
  if (ms === null || ms === undefined) return <StatusBadge tone="dim">n/a</StatusBadge>
  const s = ms / 1000
  const tone = s < 5 ? 'green' : s < 60 ? 'amber' : 'red'
  return <StatusBadge tone={tone} title={`Last quote change ${s.toFixed(1)} s ago`}><span className="dot" style={s < 5 ? { animation: 'pulse 1s infinite' } : undefined} />{s < 5 ? 'LIVE' : s < 60 ? `${s.toFixed(1)}s` : `${Math.round(s / 60)}m`}</StatusBadge>
}

export function Sparkline({ data, width = 80, height = 22, color }: { data: number[]; width?: number; height?: number; color?: string }) {
  if (data.length < 2) return <svg width={width} height={height} aria-hidden="true" />
  const min = Math.min(...data), max = Math.max(...data), span = max - min || 1
  const pts = data.map((v, i) => `${(i / (data.length - 1)) * width},${height - ((v - min) / span) * (height - 2) - 1}`).join(' ')
  const up = data[data.length - 1]! >= data[0]!
  return <svg width={width} height={height} aria-hidden="true"><polyline points={pts} fill="none" stroke={color ?? (up ? 'var(--green)' : 'var(--red)')} strokeWidth="1.4" /></svg>
}

export function Bar({ value, max, color }: { value: number; max: number; color?: string }) {
  const w = Math.max(0, Math.min(100, (value / (max || 1)) * 100))
  return <div style={{ height: 6, background: 'rgba(148,163,184,0.10)', borderRadius: 4, overflow: 'hidden' }}><div style={{ width: `${w}%`, height: '100%', background: color ?? 'linear-gradient(90deg, var(--gold-2), var(--gold))', borderRadius: 4, transition: 'width .3s' }} /></div>
}
