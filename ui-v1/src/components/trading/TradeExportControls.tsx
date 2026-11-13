/**
 * TradeExportControls — JSON download, clipboard copy with toast.
 *
 * Falls back to a selectable textarea if Clipboard API is unavailable.
 */
import { useState, useRef } from 'react'
import type { TradeStoryResponse } from '../../types/tradeStory'

const MONO = "'SF Mono', 'Fira Code', Consolas, monospace"

function Btn({ onClick, label, icon }: { onClick: () => void; label: string; icon: string }) {
  return (
    <button type="button" onClick={onClick} style={{
      padding: '4px 10px', borderRadius: 5,
      border: '1px solid rgba(148,163,184,0.2)',
      background: 'rgba(148,163,184,0.06)',
      color: '#94a3b8', fontSize: 10, fontWeight: 700,
      fontFamily: MONO, cursor: 'pointer',
      display: 'flex', alignItems: 'center', gap: 4,
    }}>
      <span>{icon}</span> {label}
    </button>
  )
}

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

  // Line 1: Trade identity
  const num = s.session_trade_num ? '#' + s.session_trade_num + ' ' : ''
  lines.push('Trade ' + num + s.trade_id + ' | ' + s.direction + ' ' + s.underlying_symbol)

  // Line 2: Strategy + scanner
  lines.push('Strategy: ' + s.strategy_name + ' | Scanner: ' + s.scanner_name)

  // Line 3: Entry → Exit + P&L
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

  // Line 4: Hold time + signal-to-fill
  const timeParts: string[] = []
  if (s.hold_time_display) timeParts.push('Hold: ' + s.hold_time_display)
  if (story.signal_to_fill_ms != null) timeParts.push('Signal\u2192Fill: ' + story.signal_to_fill_ms.toFixed(1) + 'ms')
  if (timeParts.length) lines.push(timeParts.join(' | '))

  // Line 5: Close reason
  if (s.close_reason_label) lines.push('Close: ' + s.close_reason_label)

  return lines.join('\n')
}

export function TradeExportControls({ story }: { story: TradeStoryResponse }) {
  const [toast, setToast] = useState<string | null>(null)
  const [showFallback, setShowFallback] = useState(false)
  const textareaRef = useRef<HTMLTextAreaElement>(null)

  const showToast = (msg: string) => {
    setToast(msg)
    setTimeout(() => setToast(null), 2000)
  }

  const handleJsonDownload = () => {
    try {
      const blob = new Blob([JSON.stringify(story, null, 2)], { type: 'application/json' })
      const url = URL.createObjectURL(blob)
      const a = document.createElement('a')
      a.href = url
      a.download = 'trade-story-' + story.summary.trade_id + '.json'
      a.click()
      URL.revokeObjectURL(url)
      showToast('JSON downloaded')
    } catch {
      showToast('Download failed')
    }
  }

  const handleHtmlExport = () => {
    try {
      const s = story.summary
      const pnl = s.realized_pnl != null ? formatPnl(s.realized_pnl) : '\u2014'
      const html = [
        '<!DOCTYPE html><html><head><meta charset="utf-8">',
        '<title>Trade Story - ' + s.trade_id + '</title>',
        '<style>body{background:#0f172a;color:#cbd5e1;font-family:monospace;padding:20px;max-width:800px;margin:0 auto}',
        'h1{color:#fff;font-size:1.4em}h2{color:#94a3b8;font-size:1em;margin-top:20px;border-bottom:1px solid #1e293b;padding-bottom:4px}',
        '.g{color:#4ade80}.r{color:#f87171}.y{color:#facc15}.b{color:#7dd3fc}',
        'table{width:100%;border-collapse:collapse;margin:8px 0}td,th{padding:4px 8px;text-align:left;border-bottom:1px solid #1e293b;font-size:0.85em}',
        'th{color:#64748b;font-weight:700;text-transform:uppercase;font-size:0.75em}</style></head><body>',
        '<h1>' + s.direction + ' ' + s.underlying_symbol + ' #' + (s.session_trade_num || s.trade_id) + '</h1>',
        '<table><tr><th>Entry</th><th>Exit</th><th>P&L</th><th>Hold</th><th>Strategy</th></tr>',
        '<tr><td>' + (s.entry_price != null ? '$' + s.entry_price.toFixed(2) : '\u2014') + '</td>',
        '<td>' + (s.exit_price != null ? '$' + s.exit_price.toFixed(2) : '\u2014') + '</td>',
        '<td class="' + (s.realized_pnl != null && s.realized_pnl >= 0 ? 'g' : 'r') + '">' + pnl + '</td>',
        '<td>' + (s.hold_time_display || '\u2014') + '</td>',
        '<td>' + s.strategy_name + '</td></tr></table>',
      ]
      if (story.timeline.length > 0) {
        html.push('<h2>Timeline</h2><table><tr><th>Stage</th><th>Time</th><th>Duration</th></tr>')
        for (const e of story.timeline) {
          const dur = e.duration_ms != null ? e.duration_ms.toFixed(1) + 'ms' : '\u2014'
          html.push('<tr><td>' + e.stage_label + '</td><td>' + (e.timestamp_utc || '\u2014') + '</td><td>' + dur + '</td></tr>')
        }
        html.push('</table>')
      }
      if (story.signal_to_fill_ms != null) {
        html.push('<p>Signal\u2192Fill: <span class="y">' + story.signal_to_fill_ms.toFixed(1) + 'ms</span></p>')
      }
      html.push('</body></html>')
      const blob = new Blob([html.join('')], { type: 'text/html' })
      const url = URL.createObjectURL(blob)
      const a = document.createElement('a')
      a.href = url
      a.download = 'trade-story-' + s.trade_id + '.html'
      a.click()
      URL.revokeObjectURL(url)
      showToast('HTML report downloaded')
    } catch {
      showToast('Export failed')
    }
  }

  const handleCopy = async () => {
    const text = buildClipboardText(story)
    try {
      await navigator.clipboard.writeText(text)
      showToast('Copied to clipboard')
    } catch {
      setShowFallback(true)
      setTimeout(() => textareaRef.current?.select(), 50)
    }
  }

  return (
    <div style={{ position: 'relative' }}>
      <div style={{ display: 'flex', gap: 6 }}>
        <Btn onClick={handleJsonDownload} label="JSON" icon="📥" />
        <Btn onClick={handleHtmlExport} label="Report" icon="📄" />
        <Btn onClick={handleCopy} label="Copy" icon="📋" />
      </div>

      {showFallback && (
        <div style={{ marginTop: 6 }}>
          <textarea
            ref={textareaRef}
            readOnly
            value={buildClipboardText(story)}
            style={{
              width: '100%', height: 80, padding: 6, borderRadius: 4,
              background: '#0f172a', border: '1px solid rgba(148,163,184,0.2)',
              color: '#cbd5e1', fontSize: 10, fontFamily: MONO, resize: 'none',
            }}
          />
          <button type="button" onClick={() => setShowFallback(false)} style={{
            fontSize: 9, color: '#475569', background: 'none', border: 'none', cursor: 'pointer', marginTop: 2,
          }}>Close</button>
        </div>
      )}

      {toast && (
        <div style={{
          position: 'absolute', top: -28, right: 0, padding: '4px 10px',
          borderRadius: 4, background: 'rgba(74,222,128,0.15)',
          border: '1px solid rgba(74,222,128,0.3)', color: '#4ade80',
          fontSize: 10, fontWeight: 600, fontFamily: MONO,
        }}>
          {toast}
        </div>
      )}
    </div>
  )
}
