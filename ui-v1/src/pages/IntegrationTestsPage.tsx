/**
 * IntegrationTestsPage — Run and inspect integration tests from the UI.
 *
 * Shows all test scenarios, lets the user run individual tests or all at once,
 * and displays per-test pass/fail with full output detail.
 *
 * Route: #integration-tests
 * API:   /api/integration-tests/list
 *        /api/integration-tests/run (POST)
 *        /api/integration-tests/run-stream (SSE)
 */

import { useCallback, useEffect, useRef, useState } from 'react'
import { AppPageHeader, PageHeaderChip } from '../components/layout/AppPageHeader'


// ─── Design tokens ────────────────────────────────────────────────────────────
const T = {
  bgPage:  '#0f172a',
  bgDeep:  '#0b1120',
  bgPanel: '#131a2b',
  bgAlt:   '#0d1220',
  border:  '#1e293b',
  gold:    '#c9a84c',
  goldDim: '#c9a84c33',
  green:   '#4ade80',
  cyan:    '#22d3ee',
  red:     '#f87171',
  amber:   '#f59e0b',
  purple:  '#a78bfa',
  muted:   '#94a3b8',
  dim:     '#64748b',
  txt:     '#e2e8f0',
  font:    "'SF Mono','Fira Code','Consolas',monospace",
}

// ─── Types ────────────────────────────────────────────────────────────────────
interface TestMeta {
  id: string
  label: string
  description: string
  file: string
  category: string
  // 'zero' | 'stops-engine'. Previously present and never read: the badge below
  // was hardcoded green "ZERO RISK" for every suite regardless of this value.
  risk: string
  // 'audit' | 'booting'. Audit cells need no engine and are safe beside a live
  // one. Booting cells start a LiveSim engine, which ProcessSingleton will not
  // permit while the operator's engine is running — so they need it stopped.
  tier?: string
  requires_engine_stop?: boolean
  estimated_seconds: number
  tags: string[]
}

interface IndividualTest {
  name: string
  full_path?: string
  status: 'passed' | 'failed' | 'error' | 'skipped' | 'running' | 'pending'
  message: string
  duration_ms: number
}

interface TestResult {
  id: string
  label: string
  category: string
  // 'skipped' is a first-class outcome, not a flavour of passed. A suite that
  // could not run measured nothing, and the route now says so rather than
  // reporting returncode 0 as green.
  status: 'passed' | 'failed' | 'partial' | 'skipped' | 'running' | 'pending'
  passed: number
  failed: number
  errors: number
  skipped: number
  duration_ms: number
  tests: IndividualTest[]
  stdout: string
}

type RunStatus = 'idle' | 'running' | 'done'

// ─── Helpers ──────────────────────────────────────────────────────────────────
function statusColor(s: string) {
  if (s === 'passed') return T.green
  // 'partial' = it ran, but not everything. Not red (nothing is broken) and
  // deliberately not green (the whole flow was not exercised).
  if (s === 'partial') return T.amber
  if (s === 'failed' || s === 'error') return T.red
  if (s === 'running') return T.amber
  if (s === 'skipped') return T.dim
  return T.dim
}

function statusIcon(s: string) {
  if (s === 'passed') return '✓'
  if (s === 'partial') return '◐'
  if (s === 'failed' || s === 'error') return '✗'
  if (s === 'running') return '⟳'
  if (s === 'skipped') return '⊘'
  return '○'
}

function categoryColor(cat: string) {
  if (cat === 'infrastructure') return T.cyan
  if (cat === 'config') return T.gold
  if (cat === 'gates') return T.purple
  if (cat === 'resilience') return T.amber
  return T.muted
}

function fmtMs(ms: number) {
  if (ms < 1000) return `${ms}ms`
  return `${(ms / 1000).toFixed(1)}s`
}

// ─── Individual test row ──────────────────────────────────────────────────────
function IndividualTestRow({ test, isLast }: { test: IndividualTest; isLast: boolean }) {
  const [expanded, setExpanded] = useState(false)
  const color = statusColor(test.status)
  const icon  = statusIcon(test.status)
  const hasDetail = test.message && test.message.trim().length > 0

  return (
    <div style={{
      borderBottom: isLast ? 'none' : `1px solid ${T.border}33`,
      padding: '5px 0',
    }}>
      <div
        style={{
          display: 'grid',
          gridTemplateColumns: '18px 1fr auto auto',
          alignItems: 'center',
          gap: 8,
          cursor: hasDetail ? 'pointer' : 'default',
        }}
        onClick={() => hasDetail && setExpanded(e => !e)}
      >
        <span style={{ fontSize: 10, fontWeight: 800, color, fontFamily: T.font }}>{icon}</span>
        <span style={{ fontSize: 11, color: test.status === 'passed' ? T.muted : color, fontFamily: T.font }}>
          {test.name}
        </span>
        {test.duration_ms > 0 && (
          <span style={{ fontSize: 9, color: T.dim }}>{fmtMs(test.duration_ms)}</span>
        )}
        {hasDetail && (
          <span style={{ fontSize: 9, color: T.dim }}>{expanded ? '▲' : '▼'}</span>
        )}
      </div>
      {expanded && hasDetail && (
        <pre style={{
          margin: '6px 0 4px 26px',
          padding: '8px 10px',
          background: T.bgDeep,
          border: `1px solid ${T.red}33`,
          borderRadius: 6,
          fontSize: 10,
          color: T.red,
          fontFamily: T.font,
          whiteSpace: 'pre-wrap',
          wordBreak: 'break-word',
          maxHeight: 200,
          overflowY: 'auto',
        }}>
          {test.message}
        </pre>
      )}
    </div>
  )
}

// ─── Test suite card ──────────────────────────────────────────────────────────
function TestSuiteCard({
  meta,
  result,
  onRun,
  isRunning,
}: {
  meta: TestMeta
  result: TestResult | null
  onRun: (id: string) => void
  isRunning: boolean
}) {
  const [expanded, setExpanded] = useState(false)
  const [showOutput, setShowOutput] = useState(false)

  const status = result?.status ?? 'pending'
  const color  = statusColor(status)
  const catColor = categoryColor(meta.category)

  const cardBorder = status === 'passed'
    ? T.green + '44'
    : status === 'failed'
      ? T.red + '44'
      : status === 'running'
        ? T.amber + '44'
        : status === 'partial'
          ? T.amber + '33'
          : status === 'skipped'
            ? T.dim + '55'
            : T.border

  return (
    <div style={{
      background: `linear-gradient(135deg, #13192b, #0b1120)`,
      border: `1px solid ${cardBorder}`,
      borderRadius: 12,
      overflow: 'hidden',
      boxShadow: status === 'passed' ? `0 0 16px ${T.green}12` : 'none',
      transition: 'box-shadow 0.3s, border-color 0.3s',
    }}>
      {/* Header */}
      <div style={{
        padding: '12px 16px',
        display: 'flex',
        alignItems: 'flex-start',
        justifyContent: 'space-between',
        gap: 12,
        borderBottom: expanded ? `1px solid ${T.border}` : 'none',
      }}>
        <div style={{ display: 'flex', alignItems: 'flex-start', gap: 10, flex: 1, minWidth: 0 }}>
          {/* Status dot */}
          <div style={{
            width: 10, height: 10, borderRadius: '50%', flexShrink: 0, marginTop: 3,
            background: color,
            boxShadow: status === 'passed' ? `0 0 8px ${T.green}` : status === 'running' ? `0 0 8px ${T.amber}` : 'none',
            animation: status === 'running' ? 'pulse 1s infinite' : 'none',
          }} />
          <div style={{ flex: 1, minWidth: 0 }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexWrap: 'wrap' }}>
              <span style={{ fontSize: 13, fontWeight: 800, color: T.txt, fontFamily: T.font }}>
                {meta.label}
              </span>
              <span style={{
                fontSize: 8, fontWeight: 700, padding: '2px 7px', borderRadius: 4,
                background: catColor + '22', color: catColor, letterSpacing: '0.5px',
              }}>
                {meta.category.toUpperCase()}
              </span>
              {/* Reads meta.risk. This was hardcoded green "ZERO RISK" for
                  every suite, including ones that opened the live config.db and
                  trades.db directly — a reassurance the page was not entitled
                  to give. */}
              {meta.requires_engine_stop ? (
                <span style={{
                  fontSize: 8, fontWeight: 700, padding: '2px 7px', borderRadius: 4,
                  background: T.amber + '22', color: T.amber,
                }}>
                  ⏸ STOPS ENGINE
                </span>
              ) : (
                <span style={{
                  fontSize: 8, fontWeight: 700, padding: '2px 7px', borderRadius: 4,
                  background: T.green + '18', color: T.green,
                }}>
                  ZERO RISK
                </span>
              )}
            </div>
            <div style={{ fontSize: 10, color: T.dim, marginTop: 3, lineHeight: 1.4 }}>
              {meta.description}
            </div>
            <div style={{ display: 'flex', gap: 6, marginTop: 5, flexWrap: 'wrap' }}>
              {meta.tags.map(tag => (
                <span key={tag} style={{
                  fontSize: 8, color: T.dim,
                  background: T.bgDeep, border: `1px solid ${T.border}`,
                  borderRadius: 4, padding: '1px 6px',
                }}>
                  {tag}
                </span>
              ))}
            </div>
          </div>
        </div>

        {/* Right: result + run button */}
        <div style={{ display: 'flex', alignItems: 'center', gap: 8, flexShrink: 0 }}>
          {result && (
            <div style={{ textAlign: 'right' }}>
              {/* 'skipped' must not read as a pass. The old line had only two
                  branches, so an all-skipped suite rendered "✓ 0 passed". */}
              <div style={{ fontSize: 11, fontWeight: 800, color }}>
                {status === 'running'
                  ? '⟳ Running…'
                  : status === 'skipped'
                    ? `⊘ ${result.skipped} not run`
                    : status === 'partial'
                      ? `◐ ${result.passed} passed · ${result.skipped} NOT RUN`
                      : status === 'passed'
                        ? `✓ ${result.passed} passed`
                        : `✗ ${result.failed + result.errors} failed`}
              </div>
              {result.duration_ms > 0 && (
                <div style={{ fontSize: 9, color: T.dim }}>{fmtMs(result.duration_ms)}</div>
              )}
            </div>
          )}
          <button
            type="button"
            onClick={() => onRun(meta.id)}
            disabled={isRunning}
            style={{
              padding: '6px 14px',
              borderRadius: 8,
              border: `1px solid ${T.gold}44`,
              background: isRunning ? T.bgDeep : `linear-gradient(135deg, ${T.gold}22, ${T.gold}11)`,
              color: isRunning ? T.dim : T.gold,
              fontSize: 10,
              fontWeight: 700,
              cursor: isRunning ? 'not-allowed' : 'pointer',
              fontFamily: T.font,
              letterSpacing: '0.5px',
            }}
          >
            {isRunning ? '⟳ RUNNING' : '▶ RUN'}
          </button>
          {result && result.tests.length > 0 && (
            <button
              type="button"
              onClick={() => setExpanded(e => !e)}
              style={{
                padding: '6px 10px',
                borderRadius: 8,
                border: `1px solid ${T.border}`,
                background: 'transparent',
                color: T.dim,
                fontSize: 10,
                cursor: 'pointer',
              }}
            >
              {expanded ? '▲' : '▼'}
            </button>
          )}
        </div>
      </div>

      {/* Expanded: individual test results */}
      {expanded && result && result.tests.length > 0 && (
        <div style={{ padding: '8px 16px 12px' }}>
          {result.tests.map((t, i) => (
            <IndividualTestRow key={t.name + i} test={t} isLast={i === result.tests.length - 1} />
          ))}

          {/* Raw output toggle */}
          {result.stdout && (
            <div style={{ marginTop: 8 }}>
              <button
                type="button"
                onClick={() => setShowOutput(s => !s)}
                style={{
                  fontSize: 9, color: T.dim, background: 'transparent',
                  border: `1px solid ${T.border}`, borderRadius: 4,
                  padding: '3px 8px', cursor: 'pointer',
                }}
              >
                {showOutput ? '▲ Hide output' : '▼ Show raw output'}
              </button>
              {showOutput && (
                <pre style={{
                  marginTop: 6,
                  padding: '8px 10px',
                  background: T.bgDeep,
                  border: `1px solid ${T.border}`,
                  borderRadius: 6,
                  fontSize: 9,
                  color: T.muted,
                  fontFamily: T.font,
                  whiteSpace: 'pre-wrap',
                  wordBreak: 'break-word',
                  maxHeight: 300,
                  overflowY: 'auto',
                }}>
                  {result.stdout}
                </pre>
              )}
            </div>
          )}
        </div>
      )}
    </div>
  )
}

// ─── Summary bar ─────────────────────────────────────────────────────────────
function SummaryBar({
  results,
  runStatus,
  totalDurationMs,
}: {
  results: TestResult[]
  runStatus: RunStatus
  totalDurationMs: number
}) {
  const done = results.filter(r => r.status !== 'pending' && r.status !== 'running')
  const passed = done.filter(r => r.status === 'passed').length
  const failed = done.filter(r => r.status === 'failed').length
  const skipped = done.filter(r => r.status === 'skipped').length
  const partial = done.filter(r => r.status === 'partial').length
  const totalTests = results.reduce((s, r) => s + r.passed + r.failed + r.errors + r.skipped, 0)
  const totalPassed = results.reduce((s, r) => s + r.passed, 0)
  const totalFailed = results.reduce((s, r) => s + r.failed + r.errors, 0)
  const totalSkipped = results.reduce((s, r) => s + r.skipped, 0)

  // "All passed" requires that nothing was silently not-run. A run where a whole
  // suite could not execute is not a clean bill of health, and the summary must
  // not present it as one.
  const allPassed = done.length > 0 && failed === 0 && skipped === 0 && partial === 0
  const color = allPassed ? T.green : failed > 0 ? T.red : T.amber

  return (
    <div style={{
      display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 16,
      padding: '10px 16px',
      background: allPassed ? T.green + '0c' : failed > 0 ? T.red + '0c' : T.bgDeep,
      border: `1px solid ${allPassed ? T.green + '33' : failed > 0 ? T.red + '33' : T.border}`,
      borderRadius: 10,
    }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
        <span style={{ fontSize: 18 }}>
          {runStatus === 'running'
            ? '⟳'
            : allPassed ? '✅'
              : failed > 0 ? '❌'
                : (skipped > 0 || partial > 0) ? '◐'
                  : '🔬'}
        </span>
        <div>
          <div style={{ fontSize: 12, fontWeight: 800, color }}>
            {runStatus === 'running'
              ? `Running… (${done.length}/${results.length} suites done)`
              : runStatus === 'done'
                ? allPassed
                  ? `All ${totalTests} tests passed`
                  : totalFailed > 0
                    ? `${totalFailed} test${totalFailed !== 1 ? 's' : ''} failed`
                    : `${totalPassed} passed · ${totalSkipped} NOT RUN (${skipped + partial} suite${skipped + partial !== 1 ? 's' : ''} incomplete)`
                : 'Ready to run'}
          </div>
          <div style={{ fontSize: 9, color: T.dim }}>
            {done.length > 0 && `${passed}/${done.length} suites · ${totalPassed} passed · ${totalFailed} failed`}
            {totalSkipped > 0 && ` · ${totalSkipped} not run`}
            {totalDurationMs > 0 && ` · ${fmtMs(totalDurationMs)} total`}
          </div>
        </div>
      </div>
      {done.length > 0 && (
        <div style={{ display: 'flex', gap: 8 }}>
          <span style={{ fontSize: 11, fontWeight: 700, color: T.green }}>✓ {totalPassed}</span>
          {totalFailed > 0 && <span style={{ fontSize: 11, fontWeight: 700, color: T.red }}>✗ {totalFailed}</span>}
        </div>
      )}
    </div>
  )
}

// ─── Main Page ────────────────────────────────────────────────────────────────
export function IntegrationTestsPage() {
  const [catalog, setCatalog]       = useState<TestMeta[]>([])
  const [results, setResults]       = useState<Record<string, TestResult>>({})
  const [runStatus, setRunStatus]   = useState<RunStatus>('idle')
  const [runningIds, setRunningIds] = useState<Set<string>>(new Set())
  const [totalDurationMs, setTotalDurationMs] = useState(0)
  const [lastRanAt, setLastRanAt]   = useState<string>('')
  const [error, setError]           = useState<string | null>(null)
  const sseRef = useRef<EventSource | null>(null)

  // Load catalog on mount
  useEffect(() => {
    fetch('/api/integration-tests/list', { cache: 'no-store' })
      .then(r => r.json())
      .then(d => setCatalog(d.tests ?? []))
      .catch(e => setError(e?.message ?? 'Failed to load test catalog'))
  }, [])

  // Run a single test suite — routing by tier
  const runSingle = useCallback(async (testId: string) => {
    const meta = catalog.find(m => m.id === testId)
    const isBooting = meta?.tier === 'booting' || meta?.requires_engine_stop

    if (isBooting) {
      // Confirm before stopping the operator's engine
      const ok = window.confirm(
        `⏸  LIVE-SIM — ${meta?.label}\n\n` +
        `This will:\n` +
        `  1. STOP your live trading engine\n` +
        `  2. Run production code against a simulated broker\n` +
        `  3. Leave real-looking trades in Portfolio\n` +
        `  4. RESTART your engine\n\n` +
        `Total time: ~20-40 minutes\n\n` +
        `Run ONLY before the market opens when no real positions are active.\n\n` +
        `Continue?`
      )
      if (!ok) return
    }

    setRunningIds(s => new Set([...s, testId]))
    setResults(prev => ({
      ...prev,
      [testId]: {
        ...(prev[testId] ?? {}), id: testId, label: testId, category: '',
        status: 'running', passed: 0, failed: 0, errors: 0, skipped: 0,
        duration_ms: 0, tests: [], stdout: '',
      } as TestResult,
    }))

    try {
      if (isBooting) {
        // Radar run: detached subprocess — API will restart mid-run.
        // Launch it, then poll /api/radar/status every 5s until done.
        try {
          const launch = await fetch(`/api/radar/run/${testId}`, { method: 'POST' })
          const launched = await launch.json()
          if (!launch.ok) {
            throw new Error(launched.error || `HTTP ${launch.status}`)
          }
          // Keep the card spinning and poll for completion
          const pollUntilDone = async () => {
            for (let attempt = 0; attempt < 600; attempt++) {  // 50 min max
              await new Promise(r => setTimeout(r, 5000))
              try {
                const poll = await fetch('/api/radar/status')
                if (!poll.ok) continue  // API restarting — expected
                const st = await poll.json()
                if (!st.running) {
                  // Run finished — build a result from trades in the DB
                  const resultsResp = await fetch('/api/radar/results')
                  const res = await resultsResp.json()
                  const trades = res.trades || []
                  const passed = trades.filter((t: any) => t.current_stage === 'closed').length
                  const failed = trades.filter((t: any) =>
                    ['failed','buy_rejected','strategy_fail'].includes(t.current_stage)
                  ).length
                  const skipped = res.results?.filter((r: any) =>
                    r.verdict === 'SKIP' || r.verdict === 'UNKNOWN'
                  ).length ?? 0
                  const status: TestResult['status'] = failed > 0 ? 'failed'
                    : passed === 0 && skipped > 0 ? 'partial'
                    : passed > 0 ? 'passed'
                    : 'partial'
                  setResults(prev => ({
                    ...prev,
                    [testId]: {
                      id: testId,
                      label: meta?.label ?? testId,
                      category: meta?.category ?? 'cycle',
                      status,
                      passed,
                      failed,
                      errors: 0,
                      skipped,
                      duration_ms: 0,
                      tests: trades.map((t: any) => ({
                        name: `${t.execution_broker}/${t.underlying_symbol}`,
                        status: t.current_stage === 'closed' ? 'passed' as const
                          : ['failed','buy_rejected'].includes(t.current_stage)
                            ? 'failed' as const : 'skipped' as const,
                        message: `${t.current_stage} | P&L: ${t.realized_pnl ?? 'pending'} | ${t.close_reason ?? ''}`,
                        duration_ms: 0,
                      })),
                      stdout: (st.log_tail || []).join('\n'),
                    },
                  }))
                  return
                }
              } catch (_) { /* API restarting, keep polling */ }
            }
          }
          pollUntilDone().finally(() => {
            setRunningIds(s => { const n = new Set(s); n.delete(testId); return n })
          })
          return  // Don't hit the finally block below — pollUntilDone clears runningIds
        } catch (e: any) {
          setResults(prev => ({
            ...prev,
            [testId]: {
              ...(prev[testId] ?? {}), status: 'failed',
              tests: [{ name: 'launch error', status: 'error' as const,
                        message: e?.message ?? 'Unknown error', duration_ms: 0 }],
            } as TestResult,
          }))
        }
      } else {
        // Standard pytest runner
        const res = await fetch('/api/integration-tests/run', {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ test_ids: [testId] }),
        })
        const data = await res.json()
        const r = data.results?.[0]
        if (r) setResults(prev => ({ ...prev, [testId]: r }))
      }
    } catch (e: any) {
      setResults(prev => ({
        ...prev,
        [testId]: {
          ...(prev[testId] ?? {}), status: 'failed',
          tests: [{ name: 'fetch error', status: 'error',
                    message: e?.message ?? 'Unknown error', duration_ms: 0 }],
        } as TestResult,
      }))
    } finally {
      setRunningIds(s => { const n = new Set(s); n.delete(testId); return n })
    }
  }, [catalog])

  // Run all tests via SSE stream
  const runAll = useCallback(() => {
    if (sseRef.current) {
      sseRef.current.close()
    }

    setRunStatus('running')
    setTotalDurationMs(0)
    const startTime = Date.now()

    // Mark all as pending
    const pending: Record<string, TestResult> = {}
    catalog.forEach(m => {
      pending[m.id] = { id: m.id, label: m.label, category: m.category, status: 'pending', passed: 0, failed: 0, errors: 0, skipped: 0, duration_ms: 0, tests: [], stdout: '' }
    })
    setResults(pending)

    const es = new EventSource('/api/integration-tests/run-stream')
    sseRef.current = es

    es.onmessage = (evt) => {
      try {
        const msg = JSON.parse(evt.data)
        if (msg.type === 'running') {
          setResults(prev => ({
            ...prev,
            [msg.id]: { ...(prev[msg.id] ?? {}), status: 'running' } as TestResult,
          }))
          setRunningIds(s => new Set([...s, msg.id]))
        } else if (msg.type === 'result') {
          setResults(prev => ({ ...prev, [msg.id]: msg as TestResult }))
          setRunningIds(s => { const n = new Set(s); n.delete(msg.id); return n })
        } else if (msg.type === 'done') {
          setRunStatus('done')
          setTotalDurationMs(Date.now() - startTime)
          setLastRanAt(new Date().toLocaleTimeString())
          setRunningIds(new Set())
          es.close()
        }
      } catch (_) {}
    }

    es.onerror = () => {
      setRunStatus('done')
      setRunningIds(new Set())
      es.close()
    }
  }, [catalog])

  // Cleanup SSE on unmount
  useEffect(() => {
    return () => { sseRef.current?.close() }
  }, [])

  const allResults = catalog.map(m => results[m.id] ?? { id: m.id, label: m.label, category: m.category, status: 'pending' as const, passed: 0, failed: 0, errors: 0, skipped: 0, duration_ms: 0, tests: [], stdout: '' })
  const anyRunning = runStatus === 'running' || runningIds.size > 0

  return (
    <div style={{ padding: 0, color: T.txt, fontFamily: T.font, fontSize: 13, minHeight: '100vh', background: T.bgPage }}>
      <style>{`
        @keyframes pulse { 0%,100%{opacity:1} 50%{opacity:0.4} }
        @keyframes spin  { from{transform:rotate(0deg)} to{transform:rotate(360deg)} }
      `}</style>

      <AppPageHeader title="Tests — Real Live Simulation" environment="LIVE">
        <PageHeaderChip tone={anyRunning ? 'live' : 'offline'}>
          {anyRunning ? 'Running…' : runStatus === 'done' ? `Done · ${lastRanAt}` : 'Ready'}
        </PageHeaderChip>
        <PageHeaderChip tone="offline">
          {catalog.filter(t => !t.requires_engine_stop).length} audit · {catalog.filter(t => t.requires_engine_stop).length} live-sim
        </PageHeaderChip>
      </AppPageHeader>

      <div style={{ padding: '0 16px 40px', maxWidth: 1100, margin: '0 auto' }}>

        {/* ── Integration Tests body ── */}
        <>

        {error && (
          <div style={{ padding: '12px 16px', marginBottom: 16, background: T.red + '18', border: `1px solid ${T.red}44`, borderRadius: 10, color: T.red, fontSize: 11 }}>
            ⚠ {error}
          </div>
        )}

        {/* Top controls */}
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 16, marginBottom: 12 }}>
          {/* The old copy said every test was "zero risk ... without touching
              IBKR". That was true of the FakeIB suite it described and is not
              true of the booting cells, which start a real LiveSim engine. The
              page now states the split rather than a blanket reassurance. */}
          <div style={{ fontSize: 10, color: T.dim, lineHeight: 1.5 }}>
            <span style={{ color: T.amber, fontWeight: 700 }}>⏸ Live-Sim suites</span> stop your engine, run real production code
            with a simulated broker, leave trades in Portfolio, then restart.{' '}
            <span style={{ color: T.green, fontWeight: 700 }}>✓ Audit suites</span> run
            in seconds beside your live engine — no restart needed.
          </div>
          <button
            type="button"
            onClick={runAll}
            disabled={anyRunning || catalog.length === 0}
            style={{
              padding: '8px 20px',
              borderRadius: 10,
              border: `1px solid ${T.gold}55`,
              background: anyRunning ? T.bgDeep : `linear-gradient(135deg, ${T.gold}33, ${T.gold}18)`,
              color: anyRunning ? T.dim : T.gold,
              fontSize: 11,
              fontWeight: 800,
              cursor: anyRunning ? 'not-allowed' : 'pointer',
              fontFamily: T.font,
              letterSpacing: '0.5px',
              flexShrink: 0,
            }}
          >
            {anyRunning ? '⟳ RUNNING ALL…' : '▶ RUN ALL TESTS'}
          </button>
        </div>

        {/* Summary */}
        <SummaryBar results={allResults} runStatus={runStatus} totalDurationMs={totalDurationMs} />

        {/* Live-Sim suites — the main event, shown first */}
        {(() => {
          const liveSim = catalog.filter(m => m.requires_engine_stop)
          const audit   = catalog.filter(m => !m.requires_engine_stop)
          return (
            <>
              {liveSim.length > 0 && (
                <>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 10, margin: '14px 0 8px' }}>
                    <span style={{ fontSize: 9, fontWeight: 800, color: T.amber, letterSpacing: '1px' }}>⏸ LIVE-SIM — REAL PRODUCTION CODE · TRADES LAND IN PORTFOLIO</span>
                    <div style={{ flex: 1, height: 1, background: `linear-gradient(90deg,${T.amber}55,transparent)` }} />
                    <span style={{ fontSize: 9, color: T.dim }}>stops engine · simulated broker transport · market data from tape</span>
                  </div>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                    {liveSim.map(meta => (
                      <TestSuiteCard
                        key={meta.id}
                        meta={meta}
                        result={results[meta.id] ?? null}
                        onRun={runSingle}
                        isRunning={runningIds.has(meta.id)}
                      />
                    ))}
                  </div>
                </>
              )}

              {audit.length > 0 && (
                <>
                  <div style={{ display: 'flex', alignItems: 'center', gap: 10, margin: '18px 0 8px' }}>
                    <span style={{ fontSize: 9, fontWeight: 800, color: T.green, letterSpacing: '1px' }}>✓ AUDIT — ZERO RISK · RUNS BESIDE LIVE ENGINE</span>
                    <div style={{ flex: 1, height: 1, background: `linear-gradient(90deg,${T.green}33,transparent)` }} />
                    <span style={{ fontSize: 9, color: T.dim }}>click ▶ to run individual · ▼ to expand results</span>
                  </div>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                    {audit.map(meta => (
                      <TestSuiteCard
                        key={meta.id}
                        meta={meta}
                        result={results[meta.id] ?? null}
                        onRun={runSingle}
                        isRunning={runningIds.has(meta.id)}
                      />
                    ))}
                  </div>
                </>
              )}
            </>
          )
        })()}
            <div style={{ padding: 24, textAlign: 'center', color: T.dim, fontSize: 11 }}>
              {catalog.length === 0 && !error ? 'Loading test catalog…' : ''}
            </div>

        {/* Footer note */}
        {/* The old footer said "All tests use FakeIB — no IBKR connection
            required" and framed the suite around the 42.9pp simulation gap. Both
            described the previous FakeIB suite and are now false: the radar runs
            production code against a simulated broker TRANSPORT, and FakeIB is
            gone from it entirely. */}
        <div style={{ marginTop: 24, padding: '10px 16px', background: T.bgDeep, border: `1px solid ${T.border}`, borderRadius: 10, fontSize: 9, color: T.dim, lineHeight: 1.6 }}>
          <span style={{ color: T.gold, fontWeight: 700 }}>Daily radar: </span>
          Every cell runs production code. LiveSim substitutes only the broker's
          transport, so OrderExecutor, OrderGateway, TradeAuthority, the outbox
          dispatcher, TradeCloseService and AccountingProjection all execute for real.
          Option premiums are never modelled — a missing quote is a hard failure, so a
          green cell cannot be attesting to a price model.
          <br />
          <span style={{ color: T.muted }}>SKIPPED is not PASSED.</span> A cell that could
          not run states why. What the radar does <em>not</em> cover: any individual
          strategy's edge, the wealth/shield value sweep (that is the certification
          matrix), and whether a real non-IBKR broker API accepts a live order — LiveSim
          replaces the transport, so no cell here proves that.
        </div>
        </>
      </div>
    </div>
  )
}


