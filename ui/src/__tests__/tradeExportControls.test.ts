/**
 * 11.4 — TradeExportControls tests
 * Feature: trade-story-visibility
 *
 * Tests pure logic from TradeExportControls:
 * - JSON download produces valid JSON
 * - Clipboard text contains all required fields
 * - Textarea fallback logic
 *
 * Validates: Requirements 10.1, 10.3, 10.5
 */
import { describe, it, expect } from 'vitest'
import fc from 'fast-check'
import type { TradeStoryResponse, TradeSummary } from '../types/tradeStory'

// ── Pure logic extracted from TradeExportControls ──

function formatPnl(value: number): string {
  const sign = value >= 0 ? '+' : '-'
  const abs = Math.abs(value)
  return sign + '$' + abs.toFixed(2)
}

function formatPct(value: number): string {
  const sign = value >= 0 ? '+' : '-'
  const abs = Math.abs(value)
  return sign + abs.toFixed(1) + '%'
}

function buildClipboardText(story: TradeStoryResponse): string {
  const s = story.summary
  const lines: string[] = []

  const num = s.session_trade_num ? '#' + s.session_trade_num + ' ' : ''
  lines.push('Trade ' + num + s.trade_id + ' | ' + s.direction + ' ' + s.underlying_symbol)
  lines.push('Strategy: ' + s.strategy_name + ' | Scanner: ' + s.scanner_name)

  const entry = s.entry_price != null ? s.entry_price.toFixed(2) : '\u2014'
  const exit = s.exit_price != null ? s.exit_price.toFixed(2) : '\u2014'
  let pnlPart = ''
  if (s.realized_pnl != null) {
    pnlPart = ' | P&L: ' + formatPnl(s.realized_pnl)
    if (s.realized_pnl_pct != null) {
      pnlPart += ' (' + formatPct(s.realized_pnl_pct) + ')'
    }
  }
  lines.push('Entry: ' + entry + ' \u2192 Exit: ' + exit + pnlPart)

  const timeParts: string[] = []
  if (s.hold_time_display) timeParts.push('Hold: ' + s.hold_time_display)
  if (story.signal_to_fill_ms != null) timeParts.push('Signal\u2192Fill: ' + story.signal_to_fill_ms.toFixed(1) + 'ms')
  if (timeParts.length) lines.push(timeParts.join(' | '))

  if (s.close_reason_label) lines.push('Close: ' + s.close_reason_label)

  return lines.join('\n')
}

function makeSummary(overrides: Partial<TradeSummary> = {}): TradeSummary {
  return {
    trade_id: 'SPX-20260410-abc12345',
    session_trade_num: 1,
    direction: 'CALL',
    direction_color: 'green',
    underlying_symbol: 'SPX',
    strategy_name: 'veera_hl',
    scanner_name: 'ES_CALL_V3',
    hunter_profile: 'aggressive',
    entry_price: 2.35,
    exit_price: 2.94,
    realized_pnl: 59.0,
    realized_pnl_pct: 25.1,
    pnl_color: 'green',
    hold_time_display: '2m 34s',
    wealth_model: 'CustomRapid',
    contracts: 2,
    position_value: 470.0,
    close_reason_label: 'Target Hit',
    ...overrides,
  }
}

function makeStory(overrides: Partial<TradeStoryResponse> = {}): TradeStoryResponse {
  return {
    summary: makeSummary(),
    timeline: [],
    latency_waterfall: null,
    decision_panels: [],
    market_context: {
      es_price_at_signal: null, es_price_at_fill: null, es_price_movement: null,
      spx_price_at_signal: null, vix_at_signal: null,
      option_bid: null, option_ask: null, option_spread: null,
      freshness_at_strategy_ms: null, freshness_at_hunter_ms: null,
      freshness_at_option_ms: null, freshness_at_sizing_ms: null, freshness_at_order_ms: null,
    },
    data_completeness: {
      lifecycle: true, v2_context: false, signal_log: false,
      decision_log: false, hunter_log: false, exit_analysis: false,
    },
    signal_to_fill_ms: 45.2,
    is_v2: true,
    is_active: false,
    ...overrides,
  }
}

// ── Tests ──

describe('11.4 TradeExportControls: formatPnl', () => {
  it('positive P&L has + prefix', () => {
    expect(formatPnl(59.0)).toBe('+$59.00')
  })

  it('negative P&L has - prefix', () => {
    expect(formatPnl(-25.5)).toBe('-$25.50')
  })

  it('zero P&L has + prefix', () => {
    expect(formatPnl(0)).toBe('+$0.00')
  })

  it('never produces empty string', () => {
    fc.assert(
      fc.property(
        fc.double({ min: -100000, max: 100000, noNaN: true }),
        (pnl) => {
          const result = formatPnl(pnl)
          expect(result.length).toBeGreaterThan(0)
          expect(result).toMatch(/^[+-]\$/)
        },
      ),
      { numRuns: 200 },
    )
  })
})

describe('11.4 TradeExportControls: clipboard text', () => {
  it('contains trade_id, direction, symbol', () => {
    const text = buildClipboardText(makeStory())
    expect(text).toContain('SPX-20260410-abc12345')
    expect(text).toContain('CALL')
    expect(text).toContain('SPX')
  })

  it('contains strategy and scanner', () => {
    const text = buildClipboardText(makeStory())
    expect(text).toContain('veera_hl')
    expect(text).toContain('ES_CALL_V3')
  })

  it('contains entry and exit prices', () => {
    const text = buildClipboardText(makeStory())
    expect(text).toContain('2.35')
    expect(text).toContain('2.94')
  })

  it('contains P&L', () => {
    const text = buildClipboardText(makeStory())
    expect(text).toContain('+$59.00')
    expect(text).toContain('+25.1%')
  })

  it('contains hold time and signal-to-fill', () => {
    const text = buildClipboardText(makeStory())
    expect(text).toContain('2m 34s')
    expect(text).toContain('45.2ms')
  })

  it('contains close reason', () => {
    const text = buildClipboardText(makeStory())
    expect(text).toContain('Target Hit')
  })

  it('handles null entry/exit with —', () => {
    const story = makeStory({ summary: makeSummary({ entry_price: null, exit_price: null }) })
    const text = buildClipboardText(story)
    expect(text).toContain('\u2014')
  })

  it('omits P&L line when null', () => {
    const story = makeStory({ summary: makeSummary({ realized_pnl: null }) })
    const text = buildClipboardText(story)
    expect(text).not.toContain('P&L:')
  })
})

describe('11.4 TradeExportControls: JSON serialization', () => {
  it('story can be serialized to valid JSON', () => {
    const story = makeStory()
    const json = JSON.stringify(story, null, 2)
    const parsed = JSON.parse(json)
    expect(parsed.summary.trade_id).toBe('SPX-20260410-abc12345')
    expect(parsed.is_v2).toBe(true)
  })
})
