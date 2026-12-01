// How a result or a direction reads. Zero is its own result: neither a win nor a loss.
type PnlTone = 'good' | 'bad' | 'flat' | 'none'
export const pnlTone = (pnl: number | null | undefined): PnlTone => (pnl == null ? 'none' : pnl > 0 ? 'good' : pnl < 0 ? 'bad' : 'flat')
/** A call, or a bullish bias. */
export const isBullish = (direction: string): boolean => ['bullish', 'call'].includes(direction.toLowerCase())
export const optionSide = (direction: string): 'CALL' | 'PUT' => (isBullish(direction) ? 'CALL' : 'PUT')
