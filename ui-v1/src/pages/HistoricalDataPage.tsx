/**
 * HistoricalDataPage — market data download + coverage manager
 *
 * Lives inside LabsPage → "History Data" tab.
 *
 * Fixes applied:
 *   • Auto-detect correct TWS host (127.0.0.1 native vs host.docker.internal Docker)
 *   • Date inputs as YYYY-MM-DD (human-readable) — stripped to YYYYMMDD before sending
 *   • "Test Connection" button before committing to a full download
 *   • Friendly error messages (no raw socket errors shown to user)
 *   • Download panel shown FIRST — coverage below (workflow order)
 *   • Clear inline guidance for first-time users
 *   • Log lines timestamped and color-coded
 *   • Elapsed time counter while running
 */

import { useCallback, useEffect, useRef, useState } from 'react'
import { apiUrl } from '../config'

// ─── Design tokens ────────────────────────────────────────────────────────────
const T = {
  bgPage:    '#0f172a',
  bgDeep:    '#0b1120',
  bgPanel:   '#131a2b',
  bgAlt:     '#0d1220',
  border:    '#1e293b',
  borderDim: '#141c2e',
  gold:      '#c9a84c',
  goldDim:   '#c9a84c44',
  goldFaint: '#c9a84c18',
  amber:     '#f59e0b',
  green:     '#4ade80',
  greenDim:  '#4ade8022',
  cyan:      '#22d3ee',
  cyanDim:   '#22d3ee22',
  red:       '#f87171',
  redDim:    '#f8717122',
  muted:     '#94a3b8',
  dim:       '#64748b',
  txt:       '#e2e8f0',
  font:      "'SF Mono','Fira Code','Consolas',monospace",
}

// ─── Types ────────────────────────────────────────────────────────────────────
interface TimeframeEntry { stem: string; rows: number; start: string; end: string; size_kb: number; path?: string }
interface SymbolCoverage {
  symbol: string; available: boolean
  start_date?: string; end_date?: string
  total_rows?: number; total_size_mb?: number
  timeframes?: TimeframeEntry[]
  dir_path?: string    // absolute path on disk e.g. /home/user/intellect/data/history/SPX
}
interface CoverageData {
  symbols: SymbolCoverage[]; total_size_mb: number; db_size_mb: number
  history_dir: string    // e.g. /home/user/intellect/data/history
  db_path: string        // e.g. /home/user/intellect/data/history/market_data.db
  project_root: string   // e.g. /home/user/intellect
  available_symbols: string[]
}
interface EnvData {
  in_docker: boolean; smart_default_host: string
  port_paper: number; port_live: number; hint: string
}
interface ProgressEvt {
  phase: string; pct: number; message?: string
  symbol?: string; symbol_index?: number; symbol_total?: number
  result?: DownloadResult
}
interface DownloadResult {
  status: string; results: Record<string, string>
  coverage: SymbolCoverage[]; start_date: string; end_date: string
}

interface PreflightCheck {
  symbol: string
  action: 'skip' | 'merge' | 'fresh' | 'overwrite'
  label: string
  detail: string
  path: string
  exists: boolean
  existing_start?: string
  existing_end?: string
  rows?: number
  gap?: string
}

const ALL_SYMBOLS = ['SPX', 'SPY', 'ES', 'NQ', 'QQQ', 'VIX']

// ── Date helpers ──────────────────────────────────────────────────────────────
function todayStr(): string { return new Date().toISOString().slice(0, 10) }
function nYearsAgoStr(n: number): string {
  const d = new Date(); d.setFullYear(d.getFullYear() - n)
  return d.toISOString().slice(0, 10)
}
/** Strip dashes: "2024-04-01" → "20240401" */
function toYYYYMMDD(s: string): string { return s.replace(/-/g, '').trim() }

// ─── Sub-components ───────────────────────────────────────────────────────────
function SH({ label, icon }: { label: string; icon?: string }) {
  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 16 }}>
      {icon && <span>{icon}</span>}
      <span style={{ fontSize: 11, fontWeight: 800, color: T.gold, letterSpacing: '1.5px', textTransform: 'uppercase' }}>
        {label}
      </span>
      <div style={{ flex: 1, height: 1, background: `linear-gradient(90deg,${T.gold}44,transparent)` }} />
    </div>
  )
}

function Chip({ label, value, tone = 'neutral' }: {
  label: string; value: string | number; tone?: 'green' | 'red' | 'gold' | 'neutral' | 'cyan'
}) {
  const c = { green: T.green, red: T.red, gold: T.gold, neutral: T.muted, cyan: T.cyan }[tone]
  return (
    <div style={{ background: T.bgDeep, border: `1px solid ${T.border}`, borderRadius: 8, padding: '6px 14px', minWidth: 90 }}>
      <div style={{ fontSize: 10, color: T.dim }}>{label}</div>
      <div style={{ fontSize: 14, fontWeight: 700, color: c, marginTop: 2 }}>{value}</div>
    </div>
  )
}

function ProgressBar({ pct, phase }: { pct: number; phase: string }) {
  const c: Record<string, string> = {
    connecting: T.amber, downloading: T.cyan, saving: T.gold, done: T.green, error: T.red,
  }
  const color = c[phase] || T.cyan
  return (
    <div style={{ background: T.bgDeep, borderRadius: 4, height: 7, border: `1px solid ${T.border}` }}>
      <div style={{
        width: `${Math.max(2, Math.min(100, pct))}%`, height: '100%', borderRadius: 4,
        background: color, transition: 'width 0.4s ease', boxShadow: `0 0 8px ${color}66`,
      }} />
    </div>
  )
}

function StatusBadge({ ok }: { ok: boolean }) {
  return (
    <span style={{
      padding: '2px 8px', borderRadius: 4, fontSize: 10, fontWeight: 700,
      background: ok ? T.greenDim : T.redDim, color: ok ? T.green : T.red,
      border: `1px solid ${ok ? T.green : T.red}44`,
    }}>
      {ok ? '✓ AVAILABLE' : '✗ MISSING'}
    </span>
  )
}

function Btn({ children, onClick, disabled, tone = 'primary', small }: {
  children: React.ReactNode; onClick?: () => void; disabled?: boolean
  tone?: 'primary' | 'danger' | 'neutral' | 'green' | 'cyan'; small?: boolean
}) {
  const styles = {
    primary: { bg: T.goldFaint, border: T.goldDim, color: T.gold },
    danger:  { bg: T.redDim,    border: `${T.red}44`, color: T.red },
    neutral: { bg: T.bgDeep,    border: T.border,     color: T.muted },
    green:   { bg: T.greenDim,  border: `${T.green}44`, color: T.green },
    cyan:    { bg: T.cyanDim,   border: `${T.cyan}44`,  color: T.cyan },
  }
  const s = styles[tone]
  return (
    <button type="button" onClick={onClick} disabled={disabled}
      style={{
        padding: small ? '4px 10px' : '9px 18px',
        borderRadius: 7, fontSize: small ? 10 : 12, fontWeight: 700,
        cursor: disabled ? 'not-allowed' : 'pointer', fontFamily: T.font,
        background: s.bg, border: `1px solid ${s.border}`, color: s.color,
        opacity: disabled ? 0.4 : 1, transition: 'all 0.15s', whiteSpace: 'nowrap',
      }}
    >
      {children}
    </button>
  )
}

function FieldLabel({ children }: { children: React.ReactNode }) {
  return <div style={{ fontSize: 10, color: T.dim, marginBottom: 5, fontWeight: 600, letterSpacing: '0.8px', textTransform: 'uppercase' }}>{children}</div>
}

// ── PathRow — shows a labelled file/directory path with copy button ───────────
function PathRow({
  label, path, tone = 'neutral', indent = false,
}: {
  label: string; path: string; tone?: 'gold' | 'cyan' | 'green' | 'neutral'; indent?: boolean
}) {
  const [copied, setCopied] = useState(false)
  const colors = { gold: T.gold, cyan: T.cyan, green: T.green, neutral: T.muted }
  const c = colors[tone]

  function copy() {
    navigator.clipboard.writeText(path).then(() => {
      setCopied(true)
      setTimeout(() => setCopied(false), 1800)
    }).catch(() => {})
  }

  return (
    <div style={{
      display: 'grid', gridTemplateColumns: '110px 1fr auto',
      alignItems: 'center', gap: 10,
      paddingLeft: indent ? 16 : 0,
      borderLeft: indent ? `2px solid ${T.borderDim}` : 'none',
    }}>
      <span style={{ fontSize: 10, color: T.dim, fontWeight: 600, letterSpacing: '0.5px' }}>
        {label}
      </span>
      <code style={{
        fontSize: 11, color: c, wordBreak: 'break-all', lineHeight: 1.5,
        background: T.bgDeep, padding: '3px 8px', borderRadius: 5,
        border: `1px solid ${T.borderDim}`,
      }}>
        {path}
      </code>
      <button
        type="button" onClick={copy}
        title="Copy path"
        style={{
          padding: '3px 8px', borderRadius: 5, fontSize: 10, fontWeight: 700,
          background: copied ? T.greenDim : T.bgDeep,
          border: `1px solid ${copied ? `${T.green}44` : T.border}`,
          color: copied ? T.green : T.dim,
          cursor: 'pointer', fontFamily: T.font, whiteSpace: 'nowrap',
          transition: 'all 0.2s',
        }}
      >
        {copied ? '✓ copied' : '⎘ copy'}
      </button>
    </div>
  )
}

function Input({ value, onChange, placeholder, style }: {
  value: string; onChange: (v: string) => void; placeholder?: string; style?: React.CSSProperties
}) {
  return (
    <input value={value} onChange={e => onChange(e.target.value)} placeholder={placeholder}
      style={{
        width: '100%', padding: '8px 11px', borderRadius: 7, fontSize: 12,
        background: T.bgDeep, border: `1px solid ${T.border}`,
        color: T.txt, fontFamily: T.font, boxSizing: 'border-box', outline: 'none',
        ...style,
      }}
    />
  )
}

// ─── SymbolCoverageGrid — expandable cards with paths ────────────────────────
function SymbolCard({
  sym, onDelete, onDownloadNow,
}: {
  sym: SymbolCoverage
  onDelete: (s: string) => void
  onDownloadNow: (s: string) => void
}) {
  const [expanded, setExpanded] = useState(false)

  return (
    <div style={{
      background: T.bgDeep,
      border: `1px solid ${sym.available ? T.border : `${T.red}33`}`,
      borderRadius: 10, padding: '14px 16px',
    }}>
      {/* Header row */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 10 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
          <span style={{ fontSize: 14, fontWeight: 800, color: T.gold }}>{sym.symbol}</span>
          <StatusBadge ok={sym.available} />
        </div>
        {sym.available && (
          <Btn tone="danger" small onClick={() => onDelete(sym.symbol)}>🗑 Delete</Btn>
        )}
      </div>

      {sym.available ? (
        <>
          {/* Stats row */}
          <div style={{ display: 'flex', gap: 20, marginBottom: 10 }}>
            <div>
              <div style={{ fontSize: 10, color: T.dim }}>Date Range</div>
              <div style={{ fontSize: 12, color: T.cyan, marginTop: 2 }}>
                {sym.start_date} → {sym.end_date}
              </div>
            </div>
            <div>
              <div style={{ fontSize: 10, color: T.dim }}>Rows</div>
              <div style={{ fontSize: 12, color: T.txt, marginTop: 2 }}>
                {sym.total_rows?.toLocaleString()}
              </div>
            </div>
            {sym.total_size_mb !== undefined && (
              <div>
                <div style={{ fontSize: 10, color: T.dim }}>Size</div>
                <div style={{ fontSize: 12, color: T.muted, marginTop: 2 }}>
                  {sym.total_size_mb} MB
                </div>
              </div>
            )}
          </div>

          {/* Timeframe chips */}
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 5, marginBottom: 10 }}>
            {(sym.timeframes ?? []).map(tf => (
              <span key={tf.stem} style={{
                padding: '2px 7px', borderRadius: 4, fontSize: 10,
                background: T.bgAlt, border: `1px solid ${T.borderDim}`, color: T.muted,
              }}>
                {tf.stem.replace(/_/g, ' ')} · {tf.rows.toLocaleString()} · {tf.size_kb}KB
              </span>
            ))}
          </div>

          {/* Folder path — always visible */}
          {sym.dir_path && (
            <div style={{
              display: 'flex', alignItems: 'center', gap: 8,
              padding: '5px 8px', borderRadius: 6,
              background: T.bgAlt, border: `1px solid ${T.borderDim}`,
              marginBottom: 8,
            }}>
              <span style={{ fontSize: 10, color: T.dim, flexShrink: 0 }}>📁</span>
              <code style={{ fontSize: 10, color: T.muted, wordBreak: 'break-all', flex: 1 }}>
                {sym.dir_path}
              </code>
              <button type="button"
                onClick={() => { navigator.clipboard.writeText(sym.dir_path!).catch(() => {}) }}
                title="Copy path"
                style={{
                  padding: '2px 6px', borderRadius: 4, fontSize: 9,
                  background: 'none', border: `1px solid ${T.borderDim}`,
                  color: T.dim, cursor: 'pointer', fontFamily: T.font, flexShrink: 0,
                }}>
                ⎘
              </button>
            </div>
          )}

          {/* Toggle individual files */}
          <button type="button" onClick={() => setExpanded(e => !e)}
            style={{
              fontSize: 10, color: T.dim, background: 'none', border: 'none',
              cursor: 'pointer', padding: 0, fontFamily: T.font,
            }}>
            {expanded ? '▲ hide files' : `▼ show ${sym.timeframes?.length ?? 0} files`}
          </button>

          {expanded && (
            <div style={{ marginTop: 8, display: 'flex', flexDirection: 'column', gap: 4 }}>
              {(sym.timeframes ?? []).map(tf => (
                <div key={tf.stem} style={{
                  display: 'grid', gridTemplateColumns: '80px 1fr auto',
                  alignItems: 'center', gap: 8,
                }}>
                  <span style={{
                    fontSize: 10, color: T.cyan, fontWeight: 600,
                    background: T.bgAlt, padding: '2px 6px', borderRadius: 4,
                    border: `1px solid ${T.borderDim}`,
                  }}>
                    {tf.stem.replace(/_/g, ' ')}
                  </span>
                  <code style={{
                    fontSize: 10, color: T.dim, wordBreak: 'break-all',
                    background: T.bgAlt, padding: '2px 8px', borderRadius: 4,
                    border: `1px solid ${T.borderDim}`,
                  }}>
                    {tf.path ?? `${sym.dir_path}/${tf.stem}.parquet`}
                  </code>
                  <button type="button"
                    onClick={() => { navigator.clipboard.writeText(tf.path ?? '').catch(() => {}) }}
                    title="Copy path"
                    style={{
                      padding: '2px 6px', borderRadius: 4, fontSize: 9,
                      background: 'none', border: `1px solid ${T.borderDim}`,
                      color: T.dim, cursor: 'pointer', fontFamily: T.font, flexShrink: 0,
                    }}>
                    ⎘
                  </button>
                </div>
              ))}
            </div>
          )}
        </>
      ) : (
        <div style={{ fontSize: 12, color: T.dim }}>
          No data on disk.
          {sym.dir_path && (
            <div style={{
              marginTop: 6, display: 'flex', alignItems: 'center', gap: 6,
              padding: '4px 8px', borderRadius: 5,
              background: T.bgAlt, border: `1px solid ${T.borderDim}`,
            }}>
              <span style={{ fontSize: 10, color: T.dim }}>Will be created at:</span>
              <code style={{ fontSize: 10, color: T.muted }}>{sym.dir_path}</code>
            </div>
          )}
          <button type="button" onClick={() => onDownloadNow(sym.symbol)}
            style={{
              marginTop: 8, color: T.cyan, background: 'none', border: 'none',
              cursor: 'pointer', fontSize: 11, fontFamily: T.font, padding: 0,
            }}>
            ⬇ Download now →
          </button>
        </div>
      )}
    </div>
  )
}

function SymbolCoverageGrid({
  symbols, onDelete, onDownloadNow,
}: {
  symbols: SymbolCoverage[]
  onDelete: (s: string) => void
  onDownloadNow: (s: string) => void
}) {
  return (
    <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fill, minmax(340px, 1fr))', gap: 12 }}>
      {symbols.map(sym => (
        <SymbolCard key={sym.symbol} sym={sym} onDelete={onDelete} onDownloadNow={onDownloadNow} />
      ))}
    </div>
  )
}

// ─── Elapsed timer hook ───────────────────────────────────────────────────────
function useElapsed(running: boolean) {
  const [elapsed, setElapsed] = useState(0)
  const startRef = useRef<number>(0)
  useEffect(() => {
    if (running) {
      startRef.current = Date.now()
      setElapsed(0)
      const id = setInterval(() => setElapsed(Math.floor((Date.now() - startRef.current) / 1000)), 1000)
      return () => clearInterval(id)
    } else {
      setElapsed(0)
    }
  }, [running])
  return elapsed
}

function fmtElapsed(s: number) {
  const m = Math.floor(s / 60), sec = s % 60
  return m > 0 ? `${m}m ${sec}s` : `${sec}s`
}

// ─── Main page ────────────────────────────────────────────────────────────────
export function HistoricalDataPage() {
  // Environment / smart defaults
  const [envData, setEnvData] = useState<EnvData | null>(null)

  // Coverage
  const [coverage, setCoverage]         = useState<CoverageData | null>(null)
  const [coverageLoading, setCoverLoading] = useState(false)

  // Download form
  const [selSymbols, setSelSymbols] = useState<string[]>(['ALL'])
  const [fromDate, setFromDate]     = useState(nYearsAgoStr(2))
  const [toDate, setToDate]         = useState(todayStr())
  const [twsHost, setTwsHost]       = useState('')      // filled after env fetch
  const [twsPort, setTwsPort]       = useState('7497')
  const [useContfut, setUseContfut] = useState(true)
  const [forceRedo, setForceRedo]   = useState(false)
  const [writeDb, setWriteDb]       = useState(true)

  // Connection test
  const [testState, setTestState]   = useState<'idle' | 'running' | 'ok' | 'error'>('idle')
  const [testMsg, setTestMsg]       = useState('')

  // Download run
  const [running, setRunning]       = useState(false)
  const [progress, setProgress]     = useState<ProgressEvt | null>(null)
  const [logs, setLogs]             = useState<Array<{ ts: string; text: string; tone: 'ok' | 'err' | 'info' }>>([])
  const [result, setResult]         = useState<DownloadResult | null>(null)
  const [error, setError]           = useState('')
  const abortRef                    = useRef<AbortController | null>(null)
  const logEndRef                   = useRef<HTMLDivElement | null>(null)
  const elapsed                     = useElapsed(running)

  // DB tools
  const [vacuumMsg, setVacuumMsg]   = useState('')
  const [vacuumBusy, setVacuumBusy] = useState(false)

  // Pre-flight check
  const [preflightChecks, setPreflightChecks] = useState<PreflightCheck[]>([])
  const [preflightLoading, setPreflightLoading] = useState(false)

  // ── Load preflight checks when form inputs change ───────────────────────
  const loadPreflight = useCallback(async () => {
    setPreflightLoading(true)
    try {
      const r = await fetch(apiUrl('/api/historical-data/check-existing'), {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          symbols:   selSymbols,
          from_date: toYYYYMMDD(fromDate),
          to_date:   toYYYYMMDD(toDate),
          force:     forceRedo,
        }),
      })
      const d = await r.json()
      setPreflightChecks(d.data?.checks ?? [])
    } catch { /* silent */ }
    finally { setPreflightLoading(false) }
  }, [selSymbols, fromDate, toDate, forceRedo])

  useEffect(() => {
    const t = setTimeout(loadPreflight, 400)  // debounce 400ms
    return () => clearTimeout(t)
  }, [loadPreflight])

  // ── Helpers ─────────────────────────────────────────────────────────────
  function addLog(text: string, tone: 'ok' | 'err' | 'info' = 'info') {
    const ts = new Date().toLocaleTimeString('en-US', { hour12: false })
    setLogs(prev => [...prev.slice(-299), { ts, text, tone }])
  }

  // ── Boot: fetch environment + coverage ──────────────────────────────────
  useEffect(() => {
    fetch(apiUrl('/api/historical-data/env'))
      .then(r => r.json())
      .then(d => {
        const ed: EnvData = d.data ?? d
        setEnvData(ed)
        setTwsHost(ed.smart_default_host)
      })
      .catch(() => {
        // fallback — assume native
        setTwsHost('127.0.0.1')
      })
  }, [])

  const loadCoverage = useCallback(async () => {
    setCoverLoading(true)
    try {
      const r = await fetch(apiUrl('/api/historical-data/coverage'))
      const d = await r.json()
      setCoverage(d.data ?? d)
    } catch { /* silent */ }
    finally { setCoverLoading(false) }
  }, [])

  useEffect(() => { loadCoverage() }, [loadCoverage])

  // Auto-scroll logs
  useEffect(() => { logEndRef.current?.scrollIntoView({ behavior: 'smooth' }) }, [logs])

  // ── Symbol toggle ────────────────────────────────────────────────────────
  function toggleSymbol(sym: string) {
    if (sym === 'ALL') { setSelSymbols(['ALL']); return }
    setSelSymbols(prev => {
      const without = prev.filter(s => s !== 'ALL')
      if (without.includes(sym)) {
        const next = without.filter(s => s !== sym)
        return next.length === 0 ? ['ALL'] : next
      }
      return [...without, sym]
    })
  }

  // ── Test connection ──────────────────────────────────────────────────────
  async function testConnection() {
    setTestState('running'); setTestMsg('Testing...')
    try {
      const r = await fetch(apiUrl('/api/historical-data/test-connection'), {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ host: twsHost, port: parseInt(twsPort, 10), client_id: 98 }),
      })
      const d = await r.json()
      const payload = d.data ?? d
      if (payload.ok) {
        setTestState('ok')
        setTestMsg(payload.message ?? 'Connected ✓')
      } else {
        setTestState('error')
        setTestMsg(payload.message ?? 'Connection failed')
      }
    } catch (e) {
      setTestState('error')
      setTestMsg(`Test failed: ${(e as Error).message}`)
    }
  }

  // ── Run download ─────────────────────────────────────────────────────────
  async function runDownload() {
    setRunning(true); setError(''); setResult(null)
    setProgress({ phase: 'connecting', pct: 0 })
    setLogs([])
    addLog('Starting download...')

    const abort = new AbortController()
    abortRef.current = abort

    const payload = {
      symbols:     selSymbols,
      from_date:   toYYYYMMDD(fromDate),
      to_date:     toYYYYMMDD(toDate),
      host:        twsHost.trim(),
      port:        parseInt(twsPort, 10) || 7497,
      client_id:   99,
      force:       forceRedo,
      write_db:    writeDb,
      use_contfut: useContfut,
    }

    try {
      const resp = await fetch(apiUrl('/api/historical-data/download/stream'), {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
        signal: abort.signal,
      })
      if (!resp.ok) {
        const err = await resp.json().catch(() => ({ detail: 'Request failed' }))
        throw new Error(err.detail || `HTTP ${resp.status}`)
      }

      const reader = resp.body!.getReader()
      const dec    = new TextDecoder()
      let buf      = ''
      let gotDone  = false

      while (true) {
        const { done, value } = await reader.read()
        if (done) {
          if (!gotDone) {
            // Stream closed unexpectedly — try fallback cache
            try {
              const r = await fetch(apiUrl('/api/historical-data/download/result'))
              const cached = await r.json()
              if (cached?.status === 'ok') {
                setResult(cached); loadCoverage()
              }
            } catch { /* ignore */ }
          }
          break
        }
        buf += dec.decode(value, { stream: true })
        const lines = buf.split('\n'); buf = lines.pop() ?? ''
        for (const line of lines) {
          if (!line.startsWith('data: ')) continue
          try {
            const evt: ProgressEvt = JSON.parse(line.slice(6))
            if (evt.phase === 'heartbeat') continue
            setProgress(evt)
            if (evt.message) {
              const tone = evt.phase === 'error' ? 'err' : evt.message.startsWith('✓') ? 'ok' : 'info'
              addLog(evt.message, tone)
            }
            if (evt.phase === 'done' && evt.result) {
              gotDone = true
              setResult(evt.result)
              addLog('✓ Download complete — coverage updated', 'ok')
              setRunning(false); setProgress(null)
              loadCoverage()
            }
            if (evt.phase === 'error') {
              setError(evt.message ?? 'Download failed')
              addLog(`✗ ${evt.message ?? 'Download failed'}`, 'err')
              setRunning(false); setProgress(null)
            }
          } catch { /* skip malformed */ }
        }
      }
    } catch (e: unknown) {
      if ((e as Error).name !== 'AbortError') {
        const msg = (e as Error).message ?? String(e)
        setError(msg); addLog(`✗ ${msg}`, 'err')
      }
      setRunning(false); setProgress(null)
    }
  }

  function cancelDownload() {
    abortRef.current?.abort()
    fetch(apiUrl('/api/historical-data/download/cancel'), { method: 'POST' }).catch(() => {})
    setRunning(false); setProgress(null)
    addLog('⚠ Cancelled by user', 'info')
  }

  async function deleteSymbol(sym: string) {
    if (!window.confirm(`Delete ALL history files for ${sym}?\n\nThis cannot be undone.`)) return
    try {
      await fetch(apiUrl(`/api/historical-data/symbol/${sym}`), { method: 'DELETE' })
      addLog(`Deleted history for ${sym}`, 'info')
      loadCoverage()
    } catch (e) { alert(`Delete failed: ${e}`) }
  }

  async function runVacuum() {
    setVacuumBusy(true); setVacuumMsg('Running VACUUM...')
    try {
      const r = await fetch(apiUrl('/api/historical-data/vacuum'), { method: 'POST' })
      const d = await r.json(); const v = d.data ?? d
      setVacuumMsg(v.vacuumed
        ? `✓ Freed ${v.freed_mb} MB  (${v.size_before_mb} → ${v.size_after_mb} MB)`
        : v.reason ?? 'Done')
      loadCoverage()
    } catch (e) { setVacuumMsg(`✗ ${e}`) }
    finally { setVacuumBusy(false) }
  }

  // ── Phase label ──────────────────────────────────────────────────────────
  function phaseLabel(p: ProgressEvt): string {
    if (p.phase === 'connecting')  return '🔌 Connecting to TWS...'
    if (p.phase === 'downloading') return p.symbol ? `⬇ Downloading ${p.symbol}` : '⬇ Downloading...'
    if (p.phase === 'saving')      return `💾 Saving ${p.symbol ?? ''}...`
    if (p.phase === 'done')        return '✓ Complete'
    if (p.phase === 'error')       return '✗ Error'
    return p.phase
  }

  // ── Render ───────────────────────────────────────────────────────────────
  return (
    <div style={{ padding: '24px 28px', maxWidth: 1200, fontFamily: T.font, color: T.txt }}>

      {/* Header */}
      <div style={{ marginBottom: 22 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 10, marginBottom: 4 }}>
          <span style={{ fontSize: 18 }}>📜</span>
          <h2 style={{ margin: 0, fontSize: 18, fontWeight: 800 }}>Historical Market Data</h2>
          {envData && (
            <span style={{
              marginLeft: 8, padding: '2px 10px', borderRadius: 12, fontSize: 10, fontWeight: 700,
              background: envData.in_docker ? T.cyanDim : T.goldFaint,
              color: envData.in_docker ? T.cyan : T.gold,
              border: `1px solid ${envData.in_docker ? T.cyan : T.gold}44`,
            }}>
              {envData.in_docker ? '🐳 DOCKER' : '💻 NATIVE'}
            </span>
          )}
        </div>
        <p style={{ margin: 0, fontSize: 12, color: T.dim, lineHeight: 1.6 }}>
          Download OHLCV bars from your TWS connection — required for backtesting and simulation.
          Each user downloads their own data. Takes 30–60 minutes for ALL symbols (2 years).
        </p>
      </div>

      {/* Summary chips */}
      {coverage && (
        <div style={{ display: 'flex', gap: 10, flexWrap: 'wrap', marginBottom: 22 }}>
          <Chip label="On Disk" value={`${coverage.total_size_mb} MB`} tone="gold" />
          <Chip label="Symbols Ready" value={`${coverage.available_symbols.length} / ${ALL_SYMBOLS.length}`}
            tone={coverage.available_symbols.length === ALL_SYMBOLS.length ? 'green' : 'amber' as any} />
          <Chip label="SQLite DB" value={`${coverage.db_size_mb} MB`} tone="cyan" />
          <Chip label="Missing"
            value={ALL_SYMBOLS.length - coverage.available_symbols.length}
            tone={ALL_SYMBOLS.length - coverage.available_symbols.length > 0 ? 'red' : 'neutral'} />
        </div>
      )}

      {/* ══ DOWNLOAD PANEL (first — primary workflow) ════════════════════════ */}
      <section style={{
        background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 12,
        padding: '22px 24px', marginBottom: 20,
      }}>
        <SH label="Download from TWS" icon="⬇" />

        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 24 }}>

          {/* LEFT: Symbols + Dates */}
          <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>

            {/* Symbol picker */}
            <div>
              <FieldLabel>Symbols to Download</FieldLabel>
              <div style={{ display: 'flex', flexWrap: 'wrap', gap: 7 }}>
                {['ALL', ...ALL_SYMBOLS].map(sym => {
                  const isAll    = sym === 'ALL'
                  const active   = isAll ? selSymbols.includes('ALL') : (selSymbols.includes(sym) && !selSymbols.includes('ALL'))
                  const symCov   = coverage?.symbols.find(s => s.symbol === sym)
                  const hasCov   = isAll ? false : symCov?.available
                  return (
                    <button key={sym} type="button" onClick={() => toggleSymbol(sym)}
                      style={{
                        padding: '6px 13px', borderRadius: 6, fontSize: 11, fontWeight: 700,
                        cursor: 'pointer', fontFamily: T.font, transition: 'all 0.12s',
                        background: active ? (isAll ? T.goldFaint : T.cyanDim) : T.bgDeep,
                        border: `1px solid ${active ? (isAll ? T.gold : T.cyan) : hasCov ? T.border : `${T.red}44`}`,
                        color:  active ? (isAll ? T.gold : T.cyan) : hasCov ? T.muted : T.red,
                      }}
                    >
                      {sym}{!isAll && (hasCov ? ' ✓' : ' ✗')}
                    </button>
                  )
                })}
              </div>
              <div style={{ marginTop: 6, fontSize: 10, color: T.dim }}>
                ✓ = data on disk &nbsp;·&nbsp; ✗ = missing (will download)
              </div>
            </div>

            {/* Date range */}
            <div>
              <FieldLabel>Date Range</FieldLabel>
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 10 }}>
                <div>
                  <div style={{ fontSize: 10, color: T.dim, marginBottom: 4 }}>From</div>
                  <Input value={fromDate} onChange={setFromDate} placeholder="YYYY-MM-DD" />
                </div>
                <div>
                  <div style={{ fontSize: 10, color: T.dim, marginBottom: 4 }}>To</div>
                  <Input value={toDate} onChange={setToDate} placeholder="YYYY-MM-DD" />
                </div>
              </div>
              {/* Quick presets */}
              <div style={{ display: 'flex', gap: 6, marginTop: 8 }}>
                {[1, 2, 3].map(y => (
                  <Btn key={y} tone="neutral" small
                    onClick={() => { setFromDate(nYearsAgoStr(y)); setToDate(todayStr()) }}>
                    {y}Y
                  </Btn>
                ))}
                <span style={{ fontSize: 10, color: T.dim, alignSelf: 'center', marginLeft: 4 }}>
                  quick presets
                </span>
              </div>
            </div>
          </div>

          {/* RIGHT: TWS Connection + Options */}
          <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>

            {/* TWS Host + Port */}
            <div>
              <FieldLabel>TWS Connection</FieldLabel>
              <div style={{ display: 'grid', gridTemplateColumns: '1fr 90px', gap: 10 }}>
                <div>
                  <div style={{ fontSize: 10, color: T.dim, marginBottom: 4 }}>Host</div>
                  <Input
                    value={twsHost} onChange={v => { setTwsHost(v); setTestState('idle') }}
                    placeholder="127.0.0.1"
                  />
                </div>
                <div>
                  <div style={{ fontSize: 10, color: T.dim, marginBottom: 4 }}>Port</div>
                  <Input
                    value={twsPort} onChange={v => { setTwsPort(v); setTestState('idle') }}
                    placeholder="7497" style={{ width: '100%' }}
                  />
                </div>
              </div>

              {/* Port quick-set */}
              <div style={{ display: 'flex', gap: 6, marginTop: 8, alignItems: 'center' }}>
                <Btn tone="neutral" small onClick={() => setTwsPort('7497')}>Paper 7497</Btn>
                <Btn tone="neutral" small onClick={() => setTwsPort('7496')}>Live 7496</Btn>
                {envData && (
                  <Btn tone="neutral" small onClick={() => setTwsHost(envData.smart_default_host)}>
                    Auto-detect host
                  </Btn>
                )}
              </div>

              {/* Environment hint */}
              {envData && (
                <div style={{
                  marginTop: 10, padding: '8px 12px', borderRadius: 8, fontSize: 11,
                  background: T.bgDeep, border: `1px solid ${T.borderDim}`, color: T.dim, lineHeight: 1.6,
                }}>
                  💡 {envData.hint}
                </div>
              )}
            </div>

            {/* Test connection */}
            <div>
              <FieldLabel>Connection Test</FieldLabel>
              <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                <Btn tone="cyan" onClick={testConnection} disabled={testState === 'running' || running}>
                  {testState === 'running' ? '⏳ Testing...' : '⚡ Test Connection'}
                </Btn>
                {testMsg && (
                  <span style={{
                    fontSize: 11, padding: '4px 10px', borderRadius: 6,
                    background: testState === 'ok' ? T.greenDim : testState === 'error' ? T.redDim : T.bgDeep,
                    color: testState === 'ok' ? T.green : testState === 'error' ? T.red : T.muted,
                    border: `1px solid ${testState === 'ok' ? T.green : testState === 'error' ? T.red : T.border}44`,
                  }}>
                    {testMsg}
                  </span>
                )}
              </div>
            </div>

            {/* Options */}
            <div>
              <FieldLabel>Options</FieldLabel>
              <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                {[
                  { label: 'ContFuture for ES/NQ  (use this on paper accounts)', val: useContfut, set: setUseContfut },
                  { label: 'Write to market_data.db  (SQLite — for legacy tools)', val: writeDb, set: setWriteDb },
                  { label: 'Force re-download  (ignore existing parquet files)', val: forceRedo, set: setForceRedo },
                ].map(opt => (
                  <label key={opt.label}
                    style={{ display: 'flex', alignItems: 'center', gap: 8, cursor: 'pointer', fontSize: 11, color: T.muted }}>
                    <input type="checkbox" checked={opt.val} onChange={e => opt.set(e.target.checked)}
                      style={{ accentColor: T.gold, width: 14, height: 14, cursor: 'pointer' }} />
                    {opt.label}
                  </label>
                ))}
              </div>
            </div>
          </div>
        </div>

        {/* ── What will happen preview ─────────────────────────────────────── */}
        {preflightChecks.length > 0 && !running && (
          <div style={{
            marginTop: 20, padding: '14px 16px', borderRadius: 10,
            background: T.bgDeep, border: `1px solid ${T.border}`,
          }}>
            <div style={{
              fontSize: 10, color: T.dim, fontWeight: 700, letterSpacing: '1px', marginBottom: 10,
              display: 'flex', alignItems: 'center', gap: 8,
            }}>
              WHAT WILL HAPPEN
              {preflightLoading && <span style={{ fontWeight: 400 }}>· updating...</span>}
            </div>
            <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
              {preflightChecks.map(chk => {
                const cfg: Record<string, { icon: string; color: string; bg: string }> = {
                  skip:      { icon: '⏭', color: T.dim,   bg: T.bgAlt },
                  merge:     { icon: '⊕', color: T.cyan,  bg: T.cyanDim },
                  fresh:     { icon: '⬇', color: T.green, bg: T.greenDim },
                  overwrite: { icon: '⚠', color: T.amber, bg: `${T.amber}18` },
                }
                const c = cfg[chk.action] ?? cfg.fresh
                return (
                  <div key={chk.symbol} style={{
                    display: 'grid', gridTemplateColumns: '50px 120px 1fr',
                    alignItems: 'flex-start', gap: 10,
                    padding: '8px 10px', borderRadius: 7,
                    background: c.bg, border: `1px solid ${c.color}33`,
                  }}>
                    <span style={{ fontSize: 12, fontWeight: 800, color: T.gold }}>{chk.symbol}</span>
                    <span style={{ fontSize: 10, fontWeight: 700, color: c.color, display: 'flex', alignItems: 'center', gap: 4 }}>
                      {c.icon} {chk.label}
                    </span>
                    <span style={{ fontSize: 11, color: T.muted, lineHeight: 1.5 }}>{chk.detail}</span>
                  </div>
                )
              })}
            </div>
          </div>
        )}

        {/* ── Start / Cancel ──────────────────────────────────────────────── */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 12, marginTop: 20, paddingTop: 20, borderTop: `1px solid ${T.borderDim}` }}>
          {!running ? (
            <Btn tone="green" onClick={runDownload} disabled={testState === 'running'}>
              ⬇ Start Download
            </Btn>
          ) : (
            <Btn tone="danger" onClick={cancelDownload}>✕ Cancel</Btn>
          )}
          {running && progress && (
            <span style={{ fontSize: 12, color: T.muted }}>{phaseLabel(progress)}</span>
          )}
          {running && (
            <span style={{ fontSize: 11, color: T.dim, marginLeft: 'auto' }}>
              ⏱ {fmtElapsed(elapsed)} elapsed
            </span>
          )}
        </div>

        {/* ── Progress bar ─────────────────────────────────────────────────── */}
        {progress && (
          <div style={{ marginTop: 14 }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 6 }}>
              <span style={{ fontSize: 11, color: T.dim }}>{phaseLabel(progress)}</span>
              <span style={{ fontSize: 12, fontWeight: 700, color: T.gold }}>{progress.pct}%</span>
            </div>
            <ProgressBar pct={progress.pct} phase={progress.phase} />
            {(progress.symbol_total ?? 0) > 1 && (
              <div style={{ fontSize: 10, color: T.dim, marginTop: 5 }}>
                Symbol {progress.symbol_index} of {progress.symbol_total}
              </div>
            )}
          </div>
        )}

        {/* ── Error banner ─────────────────────────────────────────────────── */}
        {error && !running && (
          <div style={{
            marginTop: 14, padding: '12px 16px', borderRadius: 8,
            background: T.redDim, border: `1px solid ${T.red}44`,
            fontSize: 12, color: T.red, lineHeight: 1.6,
          }}>
            <div style={{ fontWeight: 700, marginBottom: 4 }}>✗ Download Failed</div>
            {error}
            <div style={{ marginTop: 8, fontSize: 11, color: T.red + 'aa' }}>
              Tip: Run "Test Connection" above to verify TWS is reachable before retrying.
            </div>
          </div>
        )}

        {/* ── Log window ───────────────────────────────────────────────────── */}
        {logs.length > 0 && (
          <div style={{ marginTop: 16 }}>
            <div style={{ display: 'flex', justifyContent: 'space-between', marginBottom: 5 }}>
              <span style={{ fontSize: 10, color: T.dim, fontWeight: 700, letterSpacing: '1px' }}>DOWNLOAD LOG</span>
              <button type="button" onClick={() => setLogs([])}
                style={{ fontSize: 10, color: T.dim, background: 'none', border: 'none', cursor: 'pointer', padding: 0 }}>
                clear
              </button>
            </div>
            <div style={{
              background: '#060d18', border: `1px solid ${T.border}`, borderRadius: 8,
              padding: '10px 14px', maxHeight: 220, overflowY: 'auto', fontSize: 11,
            }}>
              {logs.map((l, i) => (
                <div key={i} style={{
                  display: 'flex', gap: 10, lineHeight: 1.65,
                  color: l.tone === 'err' ? T.red : l.tone === 'ok' ? T.green : T.muted,
                }}>
                  <span style={{ color: T.dim, flexShrink: 0, fontSize: 10, paddingTop: 1 }}>{l.ts}</span>
                  <span style={{ whiteSpace: 'pre-wrap', wordBreak: 'break-word' }}>{l.text}</span>
                </div>
              ))}
              <div ref={logEndRef} />
            </div>
          </div>
        )}

        {/* ── Result summary ───────────────────────────────────────────────── */}
        {result && (
          <div style={{ marginTop: 16 }}>
            <div style={{ fontSize: 10, color: T.dim, marginBottom: 8, fontWeight: 700, letterSpacing: '1px' }}>
              RESULT SUMMARY
            </div>
            <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8, marginBottom: 12 }}>
              {Object.entries(result.results).map(([sym, status]) => {
                const ok = status.startsWith('✓')
                return (
                  <div key={sym} style={{
                    padding: '6px 14px', borderRadius: 7, fontSize: 12, fontWeight: 700,
                    background: ok ? T.greenDim : T.redDim,
                    border: `1px solid ${ok ? T.green : T.red}44`,
                    color: ok ? T.green : T.red,
                  }}>
                    {sym} {ok ? '✓' : '✗'}
                  </div>
                )
              })}
            </div>
            {/* Show where data landed */}
            {result.coverage?.filter(s => s.available && s.dir_path).length > 0 && (
              <div style={{
                background: T.bgDeep, border: `1px solid ${T.border}`, borderRadius: 8,
                padding: '12px 16px',
              }}>
                <div style={{ fontSize: 10, color: T.dim, fontWeight: 700, letterSpacing: '1px', marginBottom: 10 }}>
                  DATA SAVED TO
                </div>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 6 }}>
                  {result.coverage.filter(s => s.available && s.dir_path).map(sym => (
                    <div key={sym.symbol} style={{
                      display: 'grid', gridTemplateColumns: '50px 1fr auto auto',
                      alignItems: 'center', gap: 10,
                    }}>
                      <span style={{ fontSize: 11, fontWeight: 700, color: T.gold }}>{sym.symbol}</span>
                      <code style={{
                        fontSize: 11, color: T.muted,
                        background: T.bgAlt, padding: '3px 8px', borderRadius: 5,
                        border: `1px solid ${T.borderDim}`, wordBreak: 'break-all',
                      }}>
                        {sym.dir_path}
                      </code>
                      <span style={{ fontSize: 10, color: T.dim, whiteSpace: 'nowrap' }}>
                        {sym.total_rows?.toLocaleString()} rows
                      </span>
                      <button type="button"
                        onClick={() => navigator.clipboard.writeText(sym.dir_path ?? '').catch(() => {})}
                        title="Copy path"
                        style={{
                          padding: '3px 8px', borderRadius: 5, fontSize: 10,
                          background: 'none', border: `1px solid ${T.borderDim}`,
                          color: T.dim, cursor: 'pointer', fontFamily: T.font,
                        }}>
                        ⎘
                      </button>
                    </div>
                  ))}
                </div>
              </div>
            )}
          </div>
        )}
      </section>

      {/* ══ DATA LOCATIONS ═══════════════════════════════════════════════════ */}
      {coverage && (
        <section style={{
          background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 12,
          padding: '22px 24px', marginBottom: 20,
        }}>
          <SH label="Data Locations on this Machine" icon="📁" />

          <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
            {/* Root paths */}
            <PathRow label="App root" path={coverage.project_root} tone="gold" />
            <PathRow label="History dir" path={coverage.history_dir} tone="cyan" />
            <PathRow label="SQLite DB" path={coverage.db_path} tone="neutral" />

            {/* Per-symbol paths — only available ones */}
            {coverage.symbols.filter(s => s.available && s.dir_path).length > 0 && (
              <>
                <div style={{ height: 1, background: T.borderDim, margin: '4px 0' }} />
                <div style={{ fontSize: 10, color: T.dim, fontWeight: 600, letterSpacing: '0.8px', marginBottom: 2 }}>
                  PER-SYMBOL FOLDERS
                </div>
                {coverage.symbols.filter(s => s.available).map(sym => (
                  sym.dir_path ? (
                    <PathRow
                      key={sym.symbol}
                      label={sym.symbol}
                      path={sym.dir_path}
                      tone="neutral"
                      indent
                    />
                  ) : null
                ))}
              </>
            )}

            {/* Docker note */}
            {envData?.in_docker && (
              <div style={{
                marginTop: 8, padding: '10px 14px', borderRadius: 8,
                background: T.cyanDim, border: `1px solid ${T.cyan}33`,
                fontSize: 11, color: T.cyan, lineHeight: 1.7,
              }}>
                🐳 <b>Docker:</b> These paths are <i>inside the container</i>.
                Mount a volume so data survives restarts:<br />
                <code style={{ color: T.gold, fontSize: 11 }}>
                  -v ~/intellect-data/history:/app/data/history
                </code>
              </div>
            )}

            {/* Native note */}
            {envData && !envData.in_docker && (
              <div style={{
                marginTop: 8, padding: '10px 14px', borderRadius: 8,
                background: T.bgAlt, border: `1px solid ${T.borderDim}`,
                fontSize: 11, color: T.dim, lineHeight: 1.7,
              }}>
                💻 Running natively — data is written directly to your machine at the paths above.
                Real Live Sim reads from the same <code style={{ color: T.cyan }}>data/history/</code> folder automatically.
              </div>
            )}
          </div>
        </section>
      )}

      {/* ══ COVERAGE GRID ════════════════════════════════════════════════════ */}
      <section style={{
        background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 12,
        padding: '22px 24px', marginBottom: 20,
      }}>
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 0 }}>
          <SH label="Coverage — What's on Disk" icon="🗄" />
          <Btn tone="neutral" small onClick={loadCoverage} disabled={coverageLoading}>
            {coverageLoading ? '↻ Loading...' : '↻ Refresh'}
          </Btn>
        </div>

        {!coverage && (
          <div style={{ color: T.dim, fontSize: 12, padding: '16px 0' }}>Loading coverage...</div>
        )}

        {coverage && (
          <SymbolCoverageGrid
            symbols={coverage.symbols}
            onDelete={deleteSymbol}
            onDownloadNow={(sym) => { setSelSymbols([sym]); window.scrollTo({ top: 0, behavior: 'smooth' }) }}
          />
        )}
      </section>

      {/* ══ DB TOOLS ══════════════════════════════════════════════════════════ */}
      <section style={{
        background: T.bgPanel, border: `1px solid ${T.border}`, borderRadius: 12,
        padding: '22px 24px',
      }}>
        <SH label="Database Tools" icon="🛠" />

        <div style={{ display: 'flex', alignItems: 'flex-start', gap: 32, flexWrap: 'wrap' }}>
          <div>
            <div style={{ fontSize: 12, color: T.muted, marginBottom: 10, lineHeight: 1.6 }}>
              <b style={{ color: T.txt }}>VACUUM market_data.db</b><br />
              <span style={{ color: T.dim }}>Reclaims disk space after deletions. Safe to run at any time.</span>
            </div>
            <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
              <Btn tone="neutral" onClick={runVacuum} disabled={vacuumBusy}>
                {vacuumBusy ? '⏳ Running...' : '🗜 VACUUM DB'}
              </Btn>
              {vacuumMsg && (
                <span style={{ fontSize: 12, color: vacuumMsg.startsWith('✓') ? T.green : T.muted }}>
                  {vacuumMsg}
                </span>
              )}
            </div>
          </div>

          {coverage && (
            <div style={{
              marginLeft: 'auto', padding: '10px 16px', borderRadius: 8,
              background: T.bgDeep, border: `1px solid ${T.border}`,
              fontSize: 11, color: T.dim, lineHeight: 1.8,
            }}>
              <div>📁 {coverage.history_dir}</div>
              <div>
                Total: <b style={{ color: T.gold }}>{coverage.total_size_mb} MB</b>
                &nbsp;·&nbsp; SQLite: <b style={{ color: T.cyan }}>{coverage.db_size_mb} MB</b>
              </div>
            </div>
          )}
        </div>

        {/* First-time guidance */}
        <div style={{
          marginTop: 20, padding: '14px 18px', borderRadius: 10,
          background: T.bgAlt, border: `1px solid ${T.borderDim}`,
          fontSize: 11, color: T.dim, lineHeight: 1.8,
        }}>
          <div style={{ color: T.gold, fontWeight: 700, marginBottom: 4 }}>📋 First time? Here's the workflow:</div>
          <ol style={{ margin: 0, paddingLeft: 18, display: 'flex', flexDirection: 'column', gap: 3 }}>
            <li>Make sure <b style={{ color: T.txt }}>TWS is open</b> and logged in to your account.</li>
            <li>In TWS → File → Global Configuration → API → Settings → check <b style={{ color: T.amber }}>"Enable ActiveX and Socket Clients"</b>.</li>
            <li>Click <b style={{ color: T.cyan }}>⚡ Test Connection</b> above — confirm it shows "Connected ✓".</li>
            <li>Select <b style={{ color: T.txt }}>ALL</b> symbols, leave the date range at default (2 years), click <b style={{ color: T.green }}>⬇ Start Download</b>.</li>
            <li>Takes <b style={{ color: T.txt }}>30–60 minutes</b>. The system resumes if interrupted — just rerun.</li>
          </ol>
        </div>
      </section>
    </div>
  )
}
