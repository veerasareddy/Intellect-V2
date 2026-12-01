// The owner's audited wealth actions (15 §8, REQ-WM-002): a withdrawal, an adjustment, a repair or a reset. Every
// one needs a reason, never takes the book below zero, and is posted once. Anything typed is checked before it is parsed.
import { fmtPx, parsePx } from './contract/money'
import type { WealthBook } from './wealth'
const MIN_REASON = 5
const KINDS = ['WITHDRAWAL', 'MANUAL_ADJUST', 'REPAIR', 'RESET']
const DECIMAL = /^-?\d+(\.\d{1,6})?$/
export type OwnerOutcome =
  | { readonly ok: true; readonly posted: string }
  | { readonly ok: false; readonly status: number; readonly code: string; readonly message: string; readonly evidence: Record<string, unknown> }
const refuse = (status: number, code: string, message: string, evidence: Record<string, unknown> = {}): OwnerOutcome => ({ ok: false, status, code, message, evidence })
const text = (value: unknown): string => (typeof value === 'string' || typeof value === 'number' ? String(value).trim() : '')
interface Request { readonly plan: string; readonly kind: string; readonly reason: unknown; readonly amount: unknown; readonly key: string; readonly ts: number }
/** Applies one owner action to the plan's book, or says exactly why it was refused. Nothing changes on a refusal. */
export function applyOwnerAction(book: WealthBook, req: Request): OwnerOutcome {
  const reason = text(req.reason)
  if (!book.ladders[req.plan]) return refuse(404, 'PLAN_NOT_FOUND', `No plan ${req.plan}`)
  if (!KINDS.includes(req.kind)) return refuse(422, 'INVALID_KIND', 'The kind must be WITHDRAWAL, MANUAL_ADJUST, REPAIR or RESET')
  if (reason.length < MIN_REASON) return refuse(400, 'REASON_REQUIRED', 'Say why, in at least five characters: every wealth change is audited', { reason })
  if (req.kind === 'RESET') return { ok: true, posted: fmtPx(book.reset(req.plan, req.ts, reason)) }
  const typed = text(req.amount)
  const amount = DECIMAL.test(typed) ? parsePx(typed) : 0
  if (amount === 0) return refuse(400, 'INVALID_AMOUNT', 'The amount must be a number other than zero', { amount: typed })
  if (req.kind === 'WITHDRAWAL' && amount < 0) return refuse(400, 'INVALID_AMOUNT', 'Enter a withdrawal as a positive amount', { amount: typed })
  const signed = req.kind === 'WITHDRAWAL' ? -amount : amount
  if (book.book(req.plan) + signed < 0) return refuse(422, 'INSUFFICIENT_BOOK', 'This would take book capital below zero', { book: fmtPx(book.book(req.plan)), amount: fmtPx(signed) })
  book.post(req.plan, req.kind, signed, req.key, req.ts, reason)
  return { ok: true, posted: fmtPx(signed) }
}
