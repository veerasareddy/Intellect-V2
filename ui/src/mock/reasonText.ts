/** Stand-in for the reason-code registry (05 §5): the plain-words text the engine would serve for a code. */
const REASON_TEXT: Readonly<Record<string, string>> = {
  TRADE_WINDOW_CLOSED: 'The signal came outside the trade window.',
  SIGNAL_COOLING: 'The scanner is cooling down after its last signal.',
  VOG_NO_GO: 'VOG blocked the entry: the option did not pass its check.',
  VOG_INSUFFICIENT_DATA: 'VOG has too few bars for this contract to judge it.',
  UNAFFORDABLE_PREMIUM: 'The premium is too high for the allocation: not even one contract fits.',
  RISK_MAX_QTY: 'The quantity is above the maximum allowed per contract.',
  KILL_SWITCH: 'The kill switch is on: new entries are blocked.',
  ENTRIES_DISABLED: 'New automated entries are switched off.',
  VENUE_NOT_READY: 'The broker connection is not ready for orders.',
}

export const reasonText = (code: string | null): string | null => (code === null ? null : (REASON_TEXT[code] ?? null))
