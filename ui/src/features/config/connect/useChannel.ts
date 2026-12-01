import { useState } from 'react'
import { channelCommand, sendTest } from '@/data/settings'
import { failureText } from '@/shared/failureText'
interface Sent { readonly ok: boolean; readonly text: string }
/** What Telegram and email cards share: one command at a time, the engine's refusal in words, and Send a test message. */
export function useChannel(id: 'telegram' | 'email', onChanged: (text: string) => void) {
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const [result, setResult] = useState<Sent | null>(null)
  const act = (what: 'start' | 'bind' | 'verify' | 'unpair' | 'remove', body: Record<string, string>, done: string, then?: (data: { code?: string | undefined }) => void): void => {
    setBusy(true); setProblem(null)
    void channelCommand(id, what, body).then((r) => { setBusy(false); if (r.ok) { then?.(r.data); onChanged(done) } else setProblem(failureText(r.failure)) })
  }
  const test = (): void => { setBusy(true); void sendTest(id).then((r) => { setBusy(false); setResult(r.ok ? { ok: true, text: r.data.note } : { ok: false, text: failureText(r.failure) }) }) }
  return { busy, problem, result, act, test }
}
