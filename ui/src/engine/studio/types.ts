// The Scanner and Strategy Studio's records (12 §9, 10 §3b): a definition has an id that never changes, a version for every applied change, a lifecycle state
// of its own, and a body that the condition catalogue validates. A scanner is one kind (ADR-0022); a strategy is a lane.
export type DefKind = 'SCANNER' | 'STRATEGY'
export type DefState = 'DRAFT' | 'ACTIVE' | 'PAUSED' | 'RETIRING' | 'ARCHIVED' | 'PURGED'
export type Origin = 'USER' | 'TEMPLATE' | 'IMPORT'
export type Cause = 'OWNER_EDIT' | 'SCANNER_RETIRED' | 'ROLLBACK' | 'RESTORE' | 'IMPORT' | 'TEMPLATE'
export type Body = Readonly<Record<string, unknown>>
/** One applied version. A version is never edited or deleted (REQ-STU-001). */
export interface DefVersion { readonly version: number; readonly cause: Cause; readonly body: Body; readonly catalogueVersion: string; readonly ts: number; readonly epoch: number }
/** The text being edited. Nothing here runs. */
export interface Draft { readonly body: Body; readonly basedOn: number | null; readonly savedTs: number }
export interface Definition {
  readonly id: string
  readonly kind: DefKind
  name: string
  readonly origin: Origin
  state: DefState
  readonly versions: DefVersion[]
  draft: Draft | null
  readonly createdTs: number
}
export interface Fail extends Record<string, unknown> { readonly ok: false; readonly status: number; readonly reason_code: string; readonly message: string; readonly evidence: Record<string, unknown> }
export interface Done extends Record<string, unknown> { readonly ok: true }
export type Outcome = Done | Fail
export const isScanner = (k: DefKind): boolean => k === 'SCANNER'
export const CATALOGUE_VERSION = '2026.11.2'
