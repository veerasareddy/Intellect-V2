/**
 * Legacy label suppression hook.
 *
 * Trader Mode: replaces legacy labels with trader-friendly equivalents (or hides them).
 * Debug Mode: passes labels through unchanged.
 */

const LABEL_MAP: Record<string, string> = {
  'legacy_import': 'Imported',
  'legacy_trade_diary_ingest': 'Historical sync',
  'Legacy Bridge': '',
  'legacy_trade_num': '',
}

export function useLabelMap(mode: 'trader' | 'debug' = 'trader') {
  return (label: string): string => {
    if (mode === 'trader') {
      if (Object.prototype.hasOwnProperty.call(LABEL_MAP, label)) {
        return LABEL_MAP[label]
      }
      return label
    }
    return label // debug mode: pass through
  }
}
