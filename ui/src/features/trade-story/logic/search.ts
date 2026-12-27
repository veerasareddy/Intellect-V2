// Finding one trade by what the owner typed: its whole id, or the end of it that the lists show.
import type { Trade } from '@/contract/types'
import type { TradesEngine } from '@/data/trades'
import { asked, NO_FILTERS } from './filters'

type Found = { readonly id: string } | { readonly error: string }

const UNREAD = 'Intellect gave no answer that this page can read.'
/** The end of an id as the lists show it: hex digits and dashes, shorter than the 36 of a whole one. */
const ENDING = /^[0-9a-f-]{4,35}$/i
const typed = (text: string): string => text.trim().replace(/^#/, '').replace(/^(…|\.{3})/, '')

async function whole(trades: TradesEngine, id: string, text: string): Promise<Found> {
  const reply = await trades.get(id)
  if (reply.kind === 'answer') return { id: reply.data.trade_id }
  return { error: reply.kind === 'refused' ? `Trade "${text}": ${reply.refusal.message}` : UNREAD }
}

/** Among the newest trades of every day, which is what one page of the engine's list holds. */
async function byEnd(trades: TradesEngine, end: string, text: string): Promise<Found> {
  const reply = await trades.list(asked({ ...NO_FILTERS, date: '' }, ''))
  if (reply.kind !== 'answer') return { error: reply.kind === 'refused' ? `Trade "${text}": ${reply.refusal.message}` : UNREAD }
  const ending = reply.data.trades.filter((t: Trade) => t.trade_id.toLowerCase().endsWith(end.toLowerCase()))
  const only = ending[0]
  if (only !== undefined && ending.length === 1) return { id: only.trade_id }
  if (ending.length > 1) return { error: `Trade "${text}": more than one trade ends like this. Paste the whole id.` }
  return { error: reply.data.more ? `Trade "${text}": not among the newest trades. Paste the whole id.` : `Trade "${text}": no trade ends like this.` }
}

export function findTrade(trades: TradesEngine, text: string): Promise<Found> {
  const id = typed(text)
  return ENDING.test(id) ? byEnd(trades, id, text) : whole(trades, id, text)
}
