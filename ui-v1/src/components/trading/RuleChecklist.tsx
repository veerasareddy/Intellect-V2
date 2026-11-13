/**
 * RuleChecklist — elegant pass/fail breakdown for strategy / Veera / scanner rules.
 *
 * Shared by the Live Feed (STRATEGY column) and the Trade Story page so both
 * surfaces render an identical, elite-grade checklist:
 *   • Score header (flask icon + RULES label + N/M pill)
 *   • Progress bar that fills green / amber / red by pass ratio
 *   • Grouped sections — Veera Conditions · Strategy Rules · Scanner Signals
 *   • Per-rule ✓ / ✗ badge with glow, failed rules struck through + dimmed
 *
 * Two adapters feed it:
 *   • parseRuleStrings()    — Live Feed detail strings ("Veera/Name: ✅ Passed")
 *   • buildRulesFromArrays() — Trade Story passed[] / failed[] name arrays
 */

export interface ParsedRule {
  name: string
  passed: boolean
  value?: string
  group: 'veera' | 'rule' | 'signal'
}

// Canonical Veera condition labels — mirrors VEERA_RULE_LABELS in
// backend/app/services/v2_execution_engine.py (the single authority; there used
// to be four divergent copies, two of them incomplete).
// Every label the engine can emit must be here so it groups as 'veera' not 'rule'.
// Enforced by unit-tests/test_veera_rule_label_authority.py, which compares this
// set against the backend map in both directions.
export const VEERA_RULE_LABELS = new Set<string>([
  // Section 1 — Trend Filters
  'SPY 21 > 200 EMA (5m)',
  'VIX 5 < 12 EMA (5m)',
  'MACD Fast/Slow (10m)',
  'EMA 5M Slope Check',
  'VIX 21 < 200 EMA (5m)',
  'ADX > 20 (5m)',
  'SPX Daily 4 vs 8 EMA Bias',
  // Section 2 — Cross-Market
  'Stoch Fast > Slow (10m)',
  'ES 5 > 12 EMA (10m)',
  'NQ 5 > 12 EMA (10m)',
  'QQQ 5 > 12 EMA (10m)',
  'VIX 12 > 5 EMA (10m)',
  // Section 3 — Risk Guards
  'Overextension Guard',
  'Spike Guard',
  // Section 4 — Trend Decision
  'Trend Decision Gate',
  // Section 5 — SMA 18
  'SMA 18 Price + Slope (2m)',
  'SMA 18 Price + Slope (5m)',
  'SMA 18 Price + Slope (10m)',
  'SMA 18 Price + Slope (30m)',
  // Section 6 — Heikin-Ashi
  'HA Green/Red (2m)',
  'HA Green/Red (5m)',
  'HA Green/Red (10m)',
  'HA Green/Red (30m)',
  // Section 7 — Volume
  'Volume Confirmation',
  'Relative Volume (RVOL)',
  // Section 8 — Veera Moxy V2
  'Veera Moxy (2m)',
  'Veera Moxy (5m)',
  'Veera Moxy (10m)',
  'Veera Moxy (30m)',
  // Section 9 — EMA 8/21/50 Stack
  'EMA 8/21/50 Stack (2m)',
  'EMA 8/21/50 Stack (5m)',
])

/** Parse Live Feed detail strings into structured rules. */
export function parseRuleStrings(details: string[]): { rules: ParsedRule[]; other: string[] } {
  const rules: ParsedRule[] = []
  const other: string[] = []

  for (const d of details) {
    const veeraMatch = d.match(/^Veera\/(.+?):\s*(.+)$/)
    const ruleMatch  = d.match(/^Rule\/(.+?):\s*(.+)$/)
    const sigMatch   = d.match(/^Signal\/(.+?):\s*(.+)$/)

    if (veeraMatch) {
      const raw = veeraMatch[2]
      const passed = raw.includes('✅') || raw.toLowerCase().includes('passed')
      const value = cleanValue(raw)
      rules.push({ name: veeraMatch[1], passed, value: value || undefined, group: 'veera' })
    } else if (ruleMatch) {
      const raw = ruleMatch[2]
      const passed = raw.includes('✅') || raw.toLowerCase().includes('passed')
      const value = cleanValue(raw)
      rules.push({ name: ruleMatch[1], passed, value: value || undefined, group: 'rule' })
    } else if (sigMatch) {
      rules.push({ name: sigMatch[1], passed: true, value: sigMatch[2], group: 'signal' })
    } else {
      other.push(d)
    }
  }

  return { rules, other }
}

/** Build rules from Trade Story passed[] / failed[] name arrays. */
export function buildRulesFromArrays(
  passed: string[] | null | undefined,
  failed: string[] | null | undefined,
): ParsedRule[] {
  const rules: ParsedRule[] = []
  for (const name of passed || []) {
    if (!name) continue
    rules.push({ name, passed: true, group: VEERA_RULE_LABELS.has(name) ? 'veera' : 'rule' })
  }
  for (const name of failed || []) {
    if (!name) continue
    rules.push({ name, passed: false, group: VEERA_RULE_LABELS.has(name) ? 'veera' : 'rule' })
  }
  return rules
}

function cleanValue(raw: string): string {
  return raw
    .replace(/✅|❌/g, '')
    .replace(/Passed|Failed/gi, '')
    .replace(/^[\s—–-]+|[\s—–-]+$/g, '')
    .trim()
}

export function RuleChecklist({ rules, compact = false }: { rules: ParsedRule[]; compact?: boolean }) {
  if (rules.length === 0) return null

  const passed = rules.filter(r => r.passed).length
  const total  = rules.length
  const allPass = passed === total
  const allFail = passed === 0

  const scoreColor  = allPass ? '#4ade80' : allFail ? '#f87171' : '#f59e0b'
  const scoreBg     = allPass ? 'rgba(34,197,94,0.08)' : allFail ? 'rgba(239,68,68,0.08)' : 'rgba(245,158,11,0.08)'
  const scoreBorder = allPass ? 'rgba(34,197,94,0.25)' : allFail ? 'rgba(239,68,68,0.25)' : 'rgba(245,158,11,0.25)'

  const veeraRules  = rules.filter(r => r.group === 'veera')
  const otherRules  = rules.filter(r => r.group === 'rule')
  const signalRules = rules.filter(r => r.group === 'signal')

  const nameSize = compact ? 11 : 10
  const valSize  = compact ? 10 : 9

  const renderGroup = (items: ParsedRule[], label: string, accent: string) => {
    if (items.length === 0) return null
    return (
      <div style={{ marginTop: 6 }}>
        <div style={{
          fontSize: 9, fontWeight: 800, color: accent, letterSpacing: '1.2px',
          textTransform: 'uppercase', marginBottom: 4, paddingBottom: 3,
          borderBottom: `1px solid ${accent}22`,
        }}>
          {label}
        </div>
        {items.map((rule, i) => {
          const icon = rule.group === 'signal' ? '◈' : rule.passed ? '✓' : '✗'
          const iconColor = rule.group === 'signal' ? '#60a5fa' : rule.passed ? '#4ade80' : '#f87171'
          const iconBg    = rule.group === 'signal' ? 'rgba(96,165,250,0.12)' : rule.passed ? 'rgba(34,197,94,0.12)' : 'rgba(239,68,68,0.12)'
          const nameFade  = rule.group !== 'signal' && !rule.passed ? 0.55 : 1
          return (
            <div key={i} style={{
              display: 'flex', alignItems: 'flex-start', gap: 7,
              padding: '3px 4px', borderRadius: 5,
              background: i % 2 === 0 ? 'rgba(255,255,255,0.015)' : 'transparent',
            }}>
              <div style={{
                flexShrink: 0, width: 16, height: 16, borderRadius: 4,
                background: iconBg,
                border: `1px solid ${iconColor}44`,
                display: 'flex', alignItems: 'center', justifyContent: 'center',
                fontSize: 9, fontWeight: 900, color: iconColor,
                marginTop: 1,
                boxShadow: rule.passed && rule.group !== 'signal' ? `0 0 6px ${iconColor}30` : 'none',
              }}>
                {icon}
              </div>
              <div style={{ flex: 1, minWidth: 0 }}>
                <div style={{
                  fontSize: nameSize, fontWeight: 600, color: '#c8d6e8',
                  opacity: nameFade, lineHeight: 1.3,
                  textDecoration: !rule.passed && rule.group !== 'signal' ? 'line-through' : 'none',
                  textDecorationColor: '#f8717166',
                }}>
                  {rule.name}
                </div>
                {rule.value && (
                  <div style={{
                    fontSize: valSize, color: rule.group === 'signal' ? '#60a5fa' : rule.passed ? '#4ade8099' : '#f8717199',
                    fontFamily: "'SF Mono','Fira Code',monospace", marginTop: 1,
                  }}>
                    {rule.value}
                  </div>
                )}
              </div>
            </div>
          )
        })}
      </div>
    )
  }

  return (
    <div style={{
      marginTop: 6,
      background: scoreBg,
      border: `1px solid ${scoreBorder}`,
      borderRadius: 8,
      padding: '8px 10px',
      boxShadow: `inset 0 1px 0 ${scoreColor}10`,
    }}>
      {/* Header: score bar */}
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 6 }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: 6 }}>
          <svg width={12} height={12} viewBox="0 0 24 24" fill="none" stroke={scoreColor} strokeWidth={2.5}>
            <path d="M9 3H15" /><path d="M10 3v6l-4 8a1 1 0 0 0 .9 1.5h10.2a1 1 0 0 0 .9-1.5L14 9V3" /><line x1="8.5" y1="13" x2="15.5" y2="13" />
          </svg>
          <span style={{ fontSize: 10, fontWeight: 800, color: scoreColor, letterSpacing: '0.8px' }}>
            RULES
          </span>
        </div>
        <div style={{
          display: 'flex', alignItems: 'center', gap: 4,
          background: `${scoreColor}18`, border: `1px solid ${scoreColor}44`,
          borderRadius: 20, padding: '2px 8px',
        }}>
          <span style={{ fontSize: 11, fontWeight: 900, color: scoreColor, fontFamily: "'SF Mono',monospace" }}>
            {passed}/{total}
          </span>
          <span style={{ fontSize: 9, color: scoreColor, opacity: 0.7 }}>
            {allPass ? 'ALL PASS' : allFail ? 'ALL FAIL' : 'PARTIAL'}
          </span>
        </div>
      </div>

      {/* Progress bar */}
      <div style={{
        height: 3, borderRadius: 2, background: 'rgba(255,255,255,0.06)',
        marginBottom: 8, overflow: 'hidden',
      }}>
        <div style={{
          height: '100%', borderRadius: 2,
          width: `${(passed / total) * 100}%`,
          background: `linear-gradient(90deg, ${scoreColor}, ${scoreColor}bb)`,
          boxShadow: `0 0 6px ${scoreColor}66`,
          transition: 'width 0.4s ease',
        }} />
      </div>

      {renderGroup(veeraRules,  '⚡ Veera Conditions', '#c4b5fd')}
      {renderGroup(otherRules,  '📋 Entry Conditions',   '#94a3b8')}
      {renderGroup(signalRules, '📡 Scanner Signals',  '#60a5fa')}
    </div>
  )
}
