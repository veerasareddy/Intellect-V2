import { useState } from 'react'
import { adjust, fetchResetPreview, setActivePlan, verifyLedger, withdraw, type LedgerCheck, type ResetPreview } from '@/data/wealth'
import { failureText } from '@/shared/failureText'
import { checkOwnerForm, type OwnerKind } from './logic/ownerForm'
export type Dialog = 'withdraw' | 'adjust' | 'reset' | 'activate' | 'verify'
interface Banner { readonly kind: 'ok' | 'error'; readonly text: string }
interface Owner {
  readonly dialog: Dialog | null
  readonly busy: boolean
  readonly problem: string | null
  readonly banner: Banner | null
  readonly preview: ResetPreview | null
  readonly checks: readonly LedgerCheck[] | null
  readonly open: (dialog: Dialog) => void
  readonly close: () => void
  readonly submit: (kind: OwnerKind, amount: string, reason: string) => void
  readonly activate: () => void
  readonly clearBanner: () => void
}
/** The one open dialog, the command it runs, and the plain-words result. A refusal keeps the form open so it can be fixed; nothing is retried. */
export function useOwner(plan: string, reload: () => void): Owner {
  const [dialog, setDialog] = useState<Dialog | null>(null)
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const [banner, setBanner] = useState<Banner | null>(null)
  const [preview, setPreview] = useState<ResetPreview | null>(null)
  const [checks, setChecks] = useState<readonly LedgerCheck[] | null>(null)
  const done = (text: string): void => { setBusy(false); setDialog(null); setBanner({ kind: 'ok', text }); reload() }
  const refused = (text: string): void => { setBusy(false); setProblem(text) }
  return {
    dialog, busy, problem, banner, preview, checks,
    open: (next) => {
      setDialog(next); setProblem(null); setPreview(null); setChecks(null)
      if (next === 'reset') void fetchResetPreview(plan).then((r) => { if (r.ok) setPreview(r.data); else setProblem(failureText(r.failure)) })
      if (next === 'verify') void verifyLedger(plan).then((r) => { if (r.ok) setChecks(r.data.checks); else setProblem(failureText(r.failure)) })
    },
    close: () => { if (!busy) setDialog(null) },
    submit: (kind, amount, reason) => {
      const checked = checkOwnerForm(kind, amount, reason)
      if (!checked.ok) { setProblem(checked.message); return }
      setBusy(true); setProblem(null)
      const run = kind === 'WITHDRAWAL' ? withdraw(plan, checked.amount, checked.reason) : adjust(plan, kind, checked.amount, checked.reason)
      void run.then((r) => { if (r.ok) done(`${kind === 'WITHDRAWAL' ? 'Withdrawal' : kind === 'RESET' ? 'Reset' : 'Adjustment'} posted to ${plan}: accepted by the engine.`); else refused(failureText(r.failure)) })
    },
    activate: () => {
      setBusy(true)
      void setActivePlan(plan).then((r) => { if (r.ok) done(`${plan} is now the active plan. New entries are sized from it.`); else { setBusy(false); setDialog(null); setBanner({ kind: 'error', text: `Switch to ${plan}: ${failureText(r.failure)}` }) } })
    },
    clearBanner: () => { setBanner(null) },
  }
}
