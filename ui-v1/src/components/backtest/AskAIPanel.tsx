/**
 * AskAIPanel — Natural language strategy builder.
 *
 * The trader types a free-text description of a setup. Backend translates it
 * to a Rule Set JSON via local Ollama (or keyword fallback). The result loads
 * directly into the Rule Builder for editing or running.
 *
 * Designed to feel conversational — example prompts surface common patterns,
 * the panel shows the parsed rules clearly, "Load to Rule Builder" is one click.
 */

import { useEffect, useState } from 'react'
import { apiUrl } from '../../config'

const T = {
  bgPage: '#0f172a', bgDeep: '#0b1120', bgPanel: '#131a2b', bgAlt: '#0d1220',
  border: '#1e293b', borderDim: '#141c2e',
  gold: '#c9a84c', goldDim: '#c9a84c44',
  amber: '#f59e0b', green: '#4ade80', cyan: '#22d3ee', red: '#f87171',
  muted: '#94a3b8', dim: '#64748b', darker: '#475569', txt: '#e2e8f0',
  font: "'SF Mono','Fira Code','Consolas',monospace",
}

interface RuleSet {
  name: string
  direction: 'CALL' | 'PUT'
  timeframe: string
  rules: Array<{ type: string; params: Record<string, unknown> }>
}

interface AskResponse {
  status: 'ok' | 'error'
  method: 'ollama' | 'fallback' | 'error'
  rule_set: RuleSet | null
  parsed_intent?: Record<string, unknown>
  error?: string
}

interface AiStatus {
  available: boolean
  models?: string[]
  error?: string
  hint?: string
}

const EXAMPLE_PROMPTS = [
  'PUT when VIX above 25 and ATR expanding 1.5x on 5 min',
  '5 consecutive red candles + RSI below 30 → CALL reversal',
  'EMA5 crosses above EMA12 on 10 min with ADX above 25',
  'price below VWAP and VIX rising → PUT setup',
  'compression breakout — narrow range followed by expansion bar',
  'SPY below 200 EMA + VIX above cloud → strong PUT',
]

export function AskAIPanel({ onLoad, preFill }: { onLoad: (rs: RuleSet) => void; preFill?: string }) {
  const [prompt, setPrompt] = useState(preFill ?? '')
  const [busy, setBusy] = useState(false)
  const [result, setResult] = useState<AskResponse | null>(null)
  const [err, setErr] = useState('')
  const [aiStatus, setAiStatus] = useState<AiStatus | null>(null)

  // Update prompt when preFill changes (re-research flow)
  useEffect(() => {
    if (preFill) { setPrompt(preFill); setResult(null) }
  }, [preFill])

  useEffect(() => {
    fetch(apiUrl('/api/backtest/ask/status'))
      .then(r => r.json())
      .then(setAiStatus)
      .catch(() => {})
  }, [])

  async function ask(p?: string) {
    const usePrompt = p ?? prompt
    if (!usePrompt.trim()) return
    setBusy(true); setErr(''); setResult(null)
    try {
      const r = await fetch(apiUrl('/api/backtest/ask'), {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ prompt: usePrompt, prefer_ollama: aiStatus?.available ?? true }),
      })
      if (!r.ok) {
        const e = await r.json().catch(() => ({ detail: 'Translation failed' }))
        throw new Error(e.detail || 'Translation failed')
      }
      const data: AskResponse = await r.json()
      setResult(data)
    } catch (e: unknown) {
      setErr(e instanceof Error ? e.message : String(e))
    } finally {
      setBusy(false)
    }
  }

  function loadIntoBuilder() {
    if (!result?.rule_set) return
    onLoad(result.rule_set)
    // Clear result so user sees fresh state
    setResult(null)
    setPrompt('')
  }

  return (
    <div style={{ display: 'grid', gap: 10 }}>
      {/* Hero card */}
      <div style={{
        background: `linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`,
        border: `1px solid ${T.border}`, borderRadius: 10, padding: '16px 20px',
      }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 8 }}>
          <span style={{ fontSize: 10, color: T.gold, fontWeight: 700, letterSpacing: 1 }}>
            💬 ASK AI — NATURAL LANGUAGE STRATEGY BUILDER
          </span>
          <div style={{ flex: 1, height: 1, background: T.border, marginLeft: 8 }} />
          <span style={{
            fontSize: 9, color: T.green, fontWeight: 700,
          }}>
            ✓ Keyword Parser ready — 20+ pattern types
          </span>
        </div>
        <div style={{ height: 1, background: T.border, marginBottom: 12 }} />

        <div style={{ display: 'flex', gap: 8 }}>
          <textarea
            value={prompt}
            onChange={e => setPrompt(e.target.value)}
            placeholder="Describe the setup in plain English…  e.g.  PUT when VIX above 25 and ATR expanding on 5 min"
            rows={3}
            style={{
              flex: 1, background: T.bgDeep, border: `1px solid ${T.border}`,
              borderRadius: 8, color: T.txt, padding: '12px 14px',
              fontSize: 13, fontFamily: T.font, lineHeight: 1.5,
              resize: 'vertical', minHeight: 76,
            }}
            onKeyDown={e => {
              if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) { ask() }
            }}
          />
          <button
            onClick={() => ask()}
            disabled={busy || !prompt.trim()}
            style={{
              background: !prompt.trim() ? T.bgPanel
                : `linear-gradient(135deg,${T.gold},${T.amber})`,
              border: 'none', borderRadius: 8,
              color: !prompt.trim() ? T.dim : '#0f172a',
              padding: '0 22px', fontSize: 12, fontWeight: 800,
              cursor: prompt.trim() && !busy ? 'pointer' : 'default',
              opacity: prompt.trim() && !busy ? 1 : 0.5,
              fontFamily: T.font, minWidth: 130,
            }}
          >
            {busy ? '⏳ Thinking…' : '▶ Translate'}
          </button>
        </div>
          <div style={{ fontSize: 9, color: T.dim, marginTop: 6 }}>
            press Ctrl+Enter to send
          </div>
      </div>

      {/* Example prompts */}
      {!result && (
        <div style={{
          background: T.bgPanel, border: `1px solid ${T.border}`,
          borderRadius: 10, padding: '14px 18px',
        }}>
          <div style={{ fontSize: 10, color: T.gold, fontWeight: 700, letterSpacing: 1, marginBottom: 10 }}>
            EXAMPLE PROMPTS — CLICK ANY TO TRY
          </div>
          <div style={{ display: 'grid', gap: 6 }}>
            {EXAMPLE_PROMPTS.map((p, i) => (
              <button
                key={i}
                onClick={() => { setPrompt(p); ask(p) }}
                disabled={busy}
                style={{
                  textAlign: 'left',
                  background: T.bgDeep,
                  border: `1px solid ${T.borderDim}`,
                  borderRadius: 7, padding: '9px 12px',
                  color: T.txt, fontSize: 11, cursor: 'pointer',
                  fontFamily: T.font, transition: 'all 0.15s',
                }}
                onMouseEnter={e => {
                  e.currentTarget.style.borderColor = T.goldDim
                  e.currentTarget.style.background = `${T.gold}11`
                }}
                onMouseLeave={e => {
                  e.currentTarget.style.borderColor = T.borderDim
                  e.currentTarget.style.background = T.bgDeep
                }}
              >
                <span style={{ color: T.gold, marginRight: 6 }}>{`> `}</span>{p}
              </button>
            ))}
          </div>
        </div>
      )}

      {/* Error */}
      {err && (
        <div style={{
          background: '#200d0d', border: `1px solid ${T.red}44`,
          borderRadius: 8, padding: '10px 14px', color: T.red, fontSize: 11,
        }}>
          {'✗ '}{err}
        </div>
      )}

      {/* Result */}
      {result?.rule_set && (
        <div style={{
          background: `linear-gradient(135deg,${T.bgAlt},${T.bgDeep})`,
          border: `1px solid ${T.goldDim}`, borderRadius: 10, padding: '14px 18px',
        }}>
          <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 8 }}>
            <div style={{ fontSize: 10, color: T.gold, fontWeight: 700, letterSpacing: 1 }}>
              TRANSLATED RULE SET
            </div>
            <div style={{ fontSize: 9, color: T.dim }}>
              parsed via <span style={{ color: T.green, fontWeight: 700 }}>keyword parser</span>
            </div>
          </div>
          <div style={{ height: 1, background: T.border, marginBottom: 12 }} />

          <div style={{ display: 'grid', gridTemplateColumns: 'auto 1fr auto', gap: 8, marginBottom: 12 }}>
            <div style={{ fontSize: 10, color: T.dim }}>NAME</div>
            <div style={{ fontSize: 11, color: T.txt, fontWeight: 700 }}>{result.rule_set.name}</div>
            <span style={{
              padding: '2px 8px', borderRadius: 4, fontSize: 9, fontWeight: 700,
              background: result.rule_set.direction === 'CALL' ? `${T.green}22` : `${T.red}22`,
              color: result.rule_set.direction === 'CALL' ? T.green : T.red,
            }}>{result.rule_set.direction}</span>

            <div style={{ fontSize: 10, color: T.dim }}>TIMEFRAME</div>
            <div style={{ fontSize: 11, color: T.cyan, fontWeight: 700 }}>{result.rule_set.timeframe}</div>
            <div />

            <div style={{ fontSize: 10, color: T.dim }}>RULES</div>
            <div style={{ fontSize: 11, color: T.txt }}>{result.rule_set.rules.length} rules (AND logic)</div>
            <div />
          </div>

          {/* Rule cards */}
          <div style={{ display: 'grid', gap: 6, marginBottom: 12 }}>
            {result.rule_set.rules.map((r, i) => (
              <div key={i} style={{
                background: T.bgDeep, border: `1px solid ${T.border}`,
                borderRadius: 7, padding: '8px 11px',
              }}>
                <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  <span style={{
                    background: T.gold, color: '#0f172a',
                    padding: '1px 6px', borderRadius: 3,
                    fontSize: 9, fontWeight: 800,
                  }}>
                    {i + 1}
                  </span>
                  <span style={{ fontSize: 11, color: T.gold, fontWeight: 700 }}>
                    {r.type}
                  </span>
                </div>
                <div style={{ marginTop: 4, fontSize: 9, color: T.dim, paddingLeft: 22 }}>
                  {Object.entries(r.params).map(([k, v]) => (
                    <span key={k} style={{ marginRight: 12 }}>
                      <span style={{ color: T.muted }}>{k}:</span>{' '}
                      <span style={{ color: T.txt }}>{String(v)}</span>
                    </span>
                  ))}
                </div>
              </div>
            ))}
          </div>

          <div style={{ display: 'flex', gap: 8 }}>
            <button
              onClick={loadIntoBuilder}
              style={{
                background: `linear-gradient(135deg,${T.gold},${T.amber})`,
                border: 'none', borderRadius: 8,
                color: '#0f172a', padding: '8px 18px',
                fontSize: 11, fontWeight: 800, cursor: 'pointer',
                fontFamily: T.font,
              }}
            >
              📥 Load to Rule Builder
            </button>
            <button
              onClick={() => { setResult(null); setPrompt('') }}
              style={{
                background: T.bgPanel, border: `1px solid ${T.border}`,
                borderRadius: 8, color: T.muted, padding: '8px 14px',
                fontSize: 11, fontWeight: 600, cursor: 'pointer',
                fontFamily: T.font,
              }}
            >
              Try another
            </button>
          </div>
        </div>
      )}

      {/* Supported patterns hint */}
      <div style={{
        background: T.bgPanel, border: `1px solid ${T.border}`,
        borderRadius: 10, padding: '10px 14px', fontSize: 10, color: T.dim,
      }}>
        <span style={{ color: T.gold }}>Supported patterns:</span>{' '}
        VIX above/below · RSI · EMA cross · ATR expansion/compression · VWAP · ADX · MACD · Stochastic · Consecutive candles · ORB breakout · ES/NQ/QQQ alignment · SPY EMA · Veera Rules (say "apply Veera rules")
      </div>
    </div>
  )
}

export default AskAIPanel
