/**
 * TradeCenterPage — Story | Trade List | Active | Compare tabs.
 *
 * Tab state stored in URL hash params (?tab=).
 * Fetches from GET /api/views/trade-center.
 */

import { useEffect, useState, useCallback } from 'react'
import { TradeSummaryCard } from '../components/trading/TradeSummaryCard'
import { AppPageHeader, PageHeaderChip } from '../components/layout/AppPageHeader'
import { parseHashParams } from '../utils/navigation'
import { LatencyWaterfallChart } from '../components/trading/LatencyWaterfall'
import { MarketContextPanel } from '../components/trading/MarketContextPanel'
import { TradeExportControls } from '../components/trading/TradeExportControls'
import { DecisionPanelList } from '../components/trading/DecisionPanel'
import { TradeListPanel } from '../components/trading/TradeListPanel'
import { ActiveTradeView as ActiveTradePanel } from '../components/trading/ActiveTradeView'
import { TradeComparisonView } from '../components/trading/TradeComparisonView'
import { TradeStoryDashboard } from '../components/trading/TradeStoryDashboard'
import { TradeStoryEliteView } from './TradeStoryElitePage'
import { getTradeStory } from '../services/api'
import { formatContract } from '../utils/formatContract'
import type { TradeStoryResponse } from '../types/tradeStory'

type TabKey = 'story' | 'trades' | 'live' | 'compare'

interface StoryData {
  trade_id?: string | null
  session_trade_num?: number | null
  candidate_ref?: string | null
  flow_type?: string | null
  heading?: string | null
  secondary_ref?: string | null
  events?: Array<Record<string, unknown>>
  trade_summary?: Record<string, unknown> | null
}

interface TradeCenterResponse {
  status: string
  generated_at: string
  data_source: string
  data: {
    story: StoryData | null
    resolver: unknown
  }
}

function getTabFromHash(): TabKey {
  if (typeof window === 'undefined') return 'story'
  const params = parseHashParams(window.location.hash)
  const tab = params.get('tab')
  if (tab === 'story' || tab === 'trades' || tab === 'live' || tab === 'compare') return tab
  return 'story'
}

function getTradeFromHash(): string | null {
  if (typeof window === 'undefined') return null
  const params = parseHashParams(window.location.hash)
  return params.get('trade') || params.get('candidate') || null
}

const TAB_STYLE_BASE: React.CSSProperties = {
  padding: '8px 20px',
  border: 'none',
  borderBottom: '2px solid transparent',
  background: 'transparent',
  color: '#64748b',
  cursor: 'pointer',
  fontSize: '0.9rem',
  fontWeight: 600,
  transition: 'all 0.15s ease',
}

const TAB_STYLE_ACTIVE: React.CSSProperties = {
  ...TAB_STYLE_BASE,
  color: '#c9a84c',
  borderBottomColor: '#c9a84c',
}

export function TradeCenterPage() {
  const [tab, setTab] = useState<TabKey>(getTabFromHash)
  const [story, setStory] = useState<StoryData | null>(null)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [searchInput, setSearchInput] = useState('')
  const [v2Story, setV2Story] = useState<TradeStoryResponse | null>(null)
  const [hashVersion, setHashVersion] = useState(0)
  const [eliteMode, setEliteMode] = useState(false)

  const switchTab = useCallback((newTab: TabKey) => {
    setTab(newTab)
    if (typeof window !== 'undefined') {
      const base = '#trade-center'
      if (newTab === 'story') {
        // Preserve trade/candidate param for story tab
        const params = parseHashParams(window.location.hash)
        const tradeParam = params.get('trade')
        const candParam = params.get('candidate')
        let suffix = '?tab=story'
        if (tradeParam) suffix += '&trade=' + encodeURIComponent(tradeParam)
        else if (candParam) suffix += '&candidate=' + encodeURIComponent(candParam)
        window.history.replaceState(null, '', base + suffix)
      } else {
        window.history.replaceState(null, '', base + '?tab=' + newTab)
      }
    }
  }, [])

  const fetchData = useCallback(async () => {
    // Only fetch trade-center data for the story tab
    if (tab !== 'story') {
      setLoading(false)
      return
    }
    try {
      const tradeRef = getTradeFromHash()
      let url = `/api/views/trade-center?tab=${tab}`
      if (tradeRef && tab === 'story') {
        // Determine if it's a candidate ref or trade id
        if (tradeRef.startsWith('C-')) {
          url += `&candidate=${encodeURIComponent(tradeRef)}`
        } else {
          url += `&trade=${encodeURIComponent(tradeRef)}`
        }
      }

      const res = await fetch(url, { cache: 'no-store' })
      if (!res.ok) throw new Error(`HTTP ${res.status}`)
      const json: TradeCenterResponse = await res.json()

      setStory(json.data.story || null)
      setError(null)

      // Fetch V2 trade story if a trade is loaded (trade-story-visibility Phase 7)
      const tradeId = json.data.story?.trade_id
      if (tradeId) {
        getTradeStory(tradeId)
          .then(v2 => setV2Story(v2))
          .catch(() => setV2Story(null))
      } else {
        setV2Story(null)
      }
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to load')
    } finally {
      setLoading(false)
    }
  }, [tab, hashVersion])

  useEffect(() => {
    setLoading(true)
    fetchData()
  }, [fetchData])

  // Listen for hash changes (e.g., TradeRefBadge click or search)
  useEffect(() => {
    const onHashChange = () => {
      const newTab = getTabFromHash()
      setTab(newTab)
      setLoading(true)
      // Increment hashVersion to force fetchData to re-run
      // (handles case where tab stays same but trade param changes)
      setHashVersion(v => v + 1)
    }
    window.addEventListener('hashchange', onHashChange)
    return () => window.removeEventListener('hashchange', onHashChange)
  }, [])

  return (
    <div style={{ padding: '0', color: '#edf3ff' }}>
      <AppPageHeader title="Trade Story" environment="">
        <PageHeaderChip tone="live">Search & Trace</PageHeaderChip>
      </AppPageHeader>

      <div style={{ padding: '0 14px' }}>

      {/* Tab bar (trade-story-visibility Phase 8/9/10) */}
      <div style={{ display: 'flex', gap: 0, borderBottom: '1px solid #1e293b', marginBottom: 12 }}>
        {(['story', 'trades', 'live', 'compare'] as TabKey[]).map(t => (
          <button
            key={t}
            type="button"
            onClick={() => switchTab(t)}
            style={tab === t ? TAB_STYLE_ACTIVE : TAB_STYLE_BASE}
          >
            {t === 'story' ? 'Story' : t === 'trades' ? 'Trade List' : t === 'live' ? 'Active' : 'Compare'}
          </button>
        ))}
      </div>

      {/* Error state */}
      {error && (
        <div style={{ color: '#ef4444', fontSize: '0.9rem', marginBottom: 12 }}>
          Data unavailable — {error}
        </div>
      )}

      {/* Loading */}
      {loading && !error && (
        <div style={{ color: '#64748b', fontSize: '0.9rem' }}>Loading...</div>
      )}

      {/* Story content — shown when story tab active */}
      {!loading && tab === 'story' && (
        <div>
          {/* Trade search */}
          <form
            onSubmit={async (e) => {
              e.preventDefault()
              const val = searchInput.trim()
              if (!val) return
              setSearchInput('')
              setLoading(true)

              // Build the URL with the search value
              const isCandidate = val.startsWith('C-')
              let url = '/api/views/trade-center?tab=story'
              if (isCandidate) {
                url += `&candidate=${encodeURIComponent(val)}`
              } else {
                url += `&trade=${encodeURIComponent(val)}`
              }

              try {
                const res = await fetch(url, { cache: 'no-store' })
                if (!res.ok) throw new Error(`HTTP ${res.status}`)
                const json: TradeCenterResponse = await res.json()
                setStory(json.data.story || null)
                setError(json.data.story ? null : `Trade "${val}" not found`)
              } catch (err) {
                setError(err instanceof Error ? err.message : 'Search failed')
              } finally {
                setLoading(false)
              }
            }}
            style={{ display: 'flex', gap: 8, marginBottom: 16 }}
          >
            <input
              type="text"
              value={searchInput}
              onChange={(e) => setSearchInput(e.target.value)}
              placeholder="Search by trade # (e.g. 72) or trade ID..."
              style={{
                flex: 1, maxWidth: 360,
                background: '#0f172a', border: '1px solid #1e293b', borderRadius: 8,
                padding: '8px 12px', color: '#edf3ff', fontSize: '0.88rem',
                fontFamily: 'ui-monospace, monospace',
                outline: 'none',
              }}
              onFocus={(e) => { (e.target as HTMLInputElement).style.borderColor = '#c9a84c44' }}
              onBlur={(e) => { (e.target as HTMLInputElement).style.borderColor = '#1e293b' }}
            />
            <button
              type="submit"
              style={{
                background: 'rgba(201,168,76,0.12)', border: '1px solid #c9a84c44',
                borderRadius: 8, padding: '8px 16px', color: '#c9a84c',
                fontWeight: 600, fontSize: '0.84rem', cursor: 'pointer',
              }}
            >
              Search
            </button>
          </form>

          {story && story.events ? (
            <>
              {/* Back to Dashboard button */}
              <button
                type="button"
                onClick={() => {
                  setStory(null)
                  setV2Story(null)
                  const base = '#trade-center'
                  window.history.replaceState(null, '', base + '?tab=story')
                  window.dispatchEvent(new HashChangeEvent('hashchange'))
                }}
                style={{
                  display: 'inline-flex', alignItems: 'center', gap: 6,
                  padding: '7px 14px', marginBottom: 12,
                  borderRadius: 8,
                  background: 'rgba(148,163,184,0.06)',
                  border: '1px solid rgba(148,163,184,0.12)',
                  color: '#94a3b8',
                  fontSize: '0.82rem', fontWeight: 600,
                  cursor: 'pointer',
                  transition: 'all 0.15s ease',
                }}
                onMouseEnter={e => {
                  (e.currentTarget as HTMLElement).style.background = 'rgba(201,168,76,0.08)';
                  (e.currentTarget as HTMLElement).style.borderColor = 'rgba(201,168,76,0.3)';
                  (e.currentTarget as HTMLElement).style.color = '#c9a84c';
                }}
                onMouseLeave={e => {
                  (e.currentTarget as HTMLElement).style.background = 'rgba(148,163,184,0.06)';
                  (e.currentTarget as HTMLElement).style.borderColor = 'rgba(148,163,184,0.12)';
                  (e.currentTarget as HTMLElement).style.color = '#94a3b8';
                }}
              >
                <span style={{ fontSize: 14 }}>←</span>
                Back to Dashboard
              </button>

              {/* Elite View toggle */}
              <button
                type="button"
                onClick={() => setEliteMode(!eliteMode)}
                style={{
                  display: 'inline-flex', alignItems: 'center', gap: 6,
                  padding: '7px 14px', marginBottom: 12, marginLeft: 8,
                  borderRadius: 8,
                  background: eliteMode ? 'rgba(201,168,76,0.12)' : 'rgba(148,163,184,0.06)',
                  border: `1px solid ${eliteMode ? 'rgba(201,168,76,0.4)' : 'rgba(148,163,184,0.12)'}`,
                  color: eliteMode ? '#c9a84c' : '#94a3b8',
                  fontSize: '0.82rem', fontWeight: 700,
                  cursor: 'pointer',
                  transition: 'all 0.15s ease',
                }}
              >
                <span style={{ fontSize: 12 }}>🔬</span>
                {eliteMode ? 'Elite View' : 'Elite View'}
              </button>

              {/* Elite View renders the full forensic dissection */}
              {eliteMode && story.trade_id ? (
                <TradeStoryEliteView tradeId={story.trade_id} />
              ) : (
              <>
              {/* Trade header */}
              <div style={{
                display: 'flex', alignItems: 'center', gap: 12, marginBottom: 12,
                padding: '10px 16px',
                background: 'linear-gradient(135deg, #131b2e 0%, #0f172a 100%)',
                border: '1px solid #1e293b', borderRadius: 10,
                flexWrap: 'wrap',
              }}>
                <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                  <span style={{ color: '#c9a84c', fontSize: '1.3rem', fontWeight: 800, fontFamily: 'ui-monospace, monospace' }}>
                    #{story.session_trade_num || '—'}
                    {/* PRODUCTION FIX: Show system trade ID inline */}
                    {story.session_trade_num && story.trade_id && (
                      <span style={{ color: '#64748b', fontSize: '0.9rem', fontWeight: 600, marginLeft: 8 }}>
                        ({story.trade_id})
                      </span>
                    )}
                  </span>
                  {/* PRODUCTION FIX: Show contract/strike information */}
                  {story.trade_summary?.option_symbol ? (
                    <span style={{ color: '#7dd3fc', fontSize: '0.82rem', fontWeight: 600, fontFamily: 'ui-monospace, monospace' }}>
                      {formatContract({ contract_symbol: story.trade_summary.option_symbol as string })}
                    </span>
                  ) : null}
                </div>
                {story.candidate_ref && story.session_trade_num && (
                  <span style={{ color: '#a9b7d4', fontSize: '0.82rem' }}>
                    {story.candidate_ref} → Trade #{story.session_trade_num}
                  </span>
                )}
                {/* Show trade_id only if no session_trade_num */}
                {!story.session_trade_num && story.trade_id && (
                  <span style={{ color: '#64748b', fontSize: '0.78rem', marginLeft: 'auto', fontFamily: 'ui-monospace, monospace' }}>
                    {story.trade_id}
                  </span>
                )}
              </div>
              {story.trade_summary && (
                <TradeSummaryCard summary={story.trade_summary as any} />
              )}

              {/* V2 Trade Story enhancements (trade-story-visibility Phase 7) */}
              {v2Story && (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 14, marginTop: 16 }}>
                  {/* Export controls */}
                  <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
                    <TradeExportControls story={v2Story} />
                  </div>

                  {/* Signal-to-Fill summary banner */}
                  {v2Story.signal_to_fill_ms != null && (
                    <div style={{
                      display: 'flex', alignItems: 'center', gap: 16,
                      padding: '10px 16px', borderRadius: 10,
                      background: 'linear-gradient(135deg, rgba(201,168,76,0.06) 0%, rgba(201,168,76,0.02) 100%)',
                      border: '1px solid rgba(201,168,76,0.20)',
                    }}>
                      <div>
                        <div style={{ fontSize: 9, color: '#64748b', fontWeight: 700, letterSpacing: '0.8px', textTransform: 'uppercase' }}>Signal → Fill Latency</div>
                        <div style={{ fontSize: 18, fontWeight: 900, color: '#c9a84c', fontFamily: "'SF Mono', monospace" }}>
                          {v2Story.signal_to_fill_ms < 1000
                            ? `${v2Story.signal_to_fill_ms.toFixed(0)}ms`
                            : `${(v2Story.signal_to_fill_ms / 1000).toFixed(2)}s`}
                        </div>
                      </div>
                      <div style={{ height: 30, width: 1, background: 'rgba(201,168,76,0.20)' }} />
                      <div>
                        <div style={{ fontSize: 9, color: '#64748b', fontWeight: 700, letterSpacing: '0.8px', textTransform: 'uppercase' }}>Engine</div>
                        <div style={{ fontSize: 11, fontWeight: 700, color: v2Story.is_v2 ? '#4ade80' : '#94a3b8' }}>
                          {v2Story.is_v2 ? 'V2 Execution Engine' : 'Legacy Engine'}
                        </div>
                      </div>
                      <div style={{ height: 30, width: 1, background: 'rgba(201,168,76,0.20)' }} />
                      <div>
                        <div style={{ fontSize: 9, color: '#64748b', fontWeight: 700, letterSpacing: '0.8px', textTransform: 'uppercase' }}>Status</div>
                        <div style={{ fontSize: 11, fontWeight: 700, color: v2Story.is_active ? '#fbbf24' : '#4ade80' }}>
                          {v2Story.is_active ? '⚡ Active' : '✓ Complete'}
                        </div>
                      </div>
                    </div>
                  )}

                  {/* Latency waterfall + Market context side by side */}
                  <div style={{ display: 'grid', gridTemplateColumns: '1fr 300px', gap: 12 }}>
                    <div style={{
                      padding: '12px 14px', borderRadius: 10,
                      background: 'rgba(15,23,42,0.5)',
                      border: '1px solid rgba(148,163,184,0.08)',
                    }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
                        <span style={{ fontSize: 12 }}>⚡</span>
                        <span style={{ fontSize: 10, color: '#c9a84c', fontWeight: 800, letterSpacing: '0.8px', textTransform: 'uppercase' }}>
                          Execution Latency Waterfall
                        </span>
                      </div>
                      <LatencyWaterfallChart data={v2Story.latency_waterfall} />
                    </div>
                    <div style={{
                      padding: '12px 14px', borderRadius: 10,
                      background: 'rgba(15,23,42,0.5)',
                      border: '1px solid rgba(148,163,184,0.08)',
                    }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 8 }}>
                        <span style={{ fontSize: 12 }}>📊</span>
                        <span style={{ fontSize: 10, color: '#60a5fa', fontWeight: 800, letterSpacing: '0.8px', textTransform: 'uppercase' }}>
                          Market Context at Entry
                        </span>
                      </div>
                      <MarketContextPanel ctx={v2Story.market_context} />
                    </div>
                  </div>

                  {/* Decision panels — strategy rule checklist, hunter, option, wealth, order */}
                  {v2Story.decision_panels.length > 0 && (
                    <div style={{
                      padding: '14px 16px', borderRadius: 12,
                      background: 'linear-gradient(135deg, rgba(15,23,42,0.7) 0%, rgba(30,41,59,0.3) 100%)',
                      border: '1px solid rgba(148,163,184,0.08)',
                    }}>
                      <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 12 }}>
                        <span style={{ fontSize: 13 }}>🔬</span>
                        <span style={{ fontSize: 11, color: '#c4b5fd', fontWeight: 800, letterSpacing: '0.8px', textTransform: 'uppercase' }}>
                          Decision Micro-Dissection
                        </span>
                        <span style={{ fontSize: 9, color: '#64748b', marginLeft: 'auto' }}>
                          {v2Story.decision_panels.length} stages analyzed
                        </span>
                      </div>
                      <DecisionPanelList panels={v2Story.decision_panels} />
                    </div>
                  )}

                  {/* Data completeness indicator */}
                  {v2Story.data_completeness && (
                    <div style={{
                      display: 'flex', gap: 8, flexWrap: 'wrap',
                      padding: '8px 12px', borderRadius: 8,
                      background: 'rgba(15,23,42,0.3)',
                      border: '1px solid rgba(148,163,184,0.06)',
                    }}>
                      <span style={{ fontSize: 9, color: '#475569', fontWeight: 700, letterSpacing: '0.5px' }}>DATA SOURCES:</span>
                      {Object.entries(v2Story.data_completeness).map(([key, available]) => (
                        <span key={key} style={{
                          fontSize: 9, fontWeight: 700,
                          color: available ? '#4ade80' : '#475569',
                          padding: '1px 6px', borderRadius: 4,
                          background: available ? 'rgba(34,197,94,0.08)' : 'transparent',
                          border: `1px solid ${available ? 'rgba(34,197,94,0.20)' : 'rgba(71,85,105,0.20)'}`,
                        }}>
                          {available ? '✓' : '○'} {key.replace(/_/g, ' ')}
                        </span>
                      ))}
                    </div>
                  )}
                </div>
              )}
              </>
              )}
            </>
          ) : (
            <TradeStoryDashboard onSelectTrade={(id) => {
              // Navigate to the selected trade's story
              const base = '#trade-center'
              window.history.replaceState(null, '', base + '?tab=story&trade=' + encodeURIComponent(id))
              window.dispatchEvent(new HashChangeEvent('hashchange'))
            }} />
          )}
        </div>
      )}

      {/* Trade List tab (Phase 8) */}
      {tab === 'trades' && (
        <TradeListPanel onSelectTrade={(id) => {
          // Navigate to story tab with the selected trade
          switchTab('story')
          // Trigger a fetch by updating hash
          const base = '#trade-center'
          window.history.replaceState(null, '', base + '?tab=story&trade=' + encodeURIComponent(id))
          window.dispatchEvent(new HashChangeEvent('hashchange'))
        }} />
      )}

      {/* Active Trades tab (Phase 9) */}
      {tab === 'live' && (
        <ActiveTradePanel />
      )}

      {/* Compare tab (Phase 10) */}
      {tab === 'compare' && (
        <TradeComparisonView />
      )}

      </div>
    </div>
  )
}
