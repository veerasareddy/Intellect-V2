/**
 * moxyColors — shared Veera Moxy histogram color utility.
 *
 * Single source of truth for the 4-color TOS histogram scheme used by:
 *   - MoxyPanel in OptionChartModal (per-strike option chart popup)
 *   - AggregateMoxySide in OptionsIntelligencePage (delta 10–70 aggregate chart)
 *
 * Both consumers import from here. Neither inlines its own color record.
 * If the color scheme ever changes, this is the only file to edit.
 *
 * Matches VeeraMoxyComputer.hist_color() in backend/app/analytics/veera_moxy.py —
 * the logic is intentionally the same so chart colors match backend state labels.
 *
 * @author  Veera Sareddy
 * @product Intellect FinLab
 */

/** The four canonical Moxy histogram colors. */
export const MOXY_HIST_COLORS = {
  green:      '#22c55e',  // hist >= 0 AND growing  (accelerating bullish)
  dark_green: '#166534',  // hist >= 0 AND flat/shrinking (decelerating bullish)
  red:        '#ef4444',  // hist <  0 AND falling  (accelerating bearish)
  dark_red:   '#7f1d1d',  // hist <  0 AND flat/rising   (decelerating bearish)
} as const

/**
 * Return the hex color for a Moxy histogram bar.
 *
 * Matches TOS AssignValueColor logic from VeeraMoxyComputer.hist_color():
 *   hist >= 0 && hist > prevHist → green     (positive and growing)
 *   hist >= 0                   → dark_green (positive but slowing)
 *   hist <  0 && hist < prevHist → red       (negative and deepening)
 *   else                        → dark_red   (negative but recovering)
 *
 * @param val     Current histogram value
 * @param prevVal Previous histogram value (same bar index - 1)
 */
export function moxyHistColor(val: number, prevVal: number): string {
  if (val >= 0 && val > prevVal) return MOXY_HIST_COLORS.green
  if (val >= 0)                  return MOXY_HIST_COLORS.dark_green
  if (val < 0 && val < prevVal)  return MOXY_HIST_COLORS.red
  return MOXY_HIST_COLORS.dark_red
}

/**
 * Return the hex color for a Moxy histogram bar keyed by the string label
 * returned by the backend (e.g. "green", "dark_green", "red", "dark_red").
 *
 * Used by MoxyPanel which receives pre-computed string labels from the server.
 * Falls back to '#475569' (slate) for any unknown/null label.
 */
export function moxyHistColorFromLabel(label: string | null | undefined): string {
  if (!label) return '#475569'
  return MOXY_HIST_COLORS[label as keyof typeof MOXY_HIST_COLORS] ?? '#475569'
}
