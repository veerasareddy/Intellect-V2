// The two buttons under the recovery code. One code has one action: with no answer the same action
// is sent again, so that the engine gives the same answer; only after a refusal is a new one made.
import { useRef, type RefObject, type SyntheticEvent } from 'react'
import type { Accepted } from '@/contract/types'
import type { Answer } from '@/data/bridge'
import type { Confirmation, OwnerEngine } from '@/data/owner'
import type { Phase } from './useEntry'
import type { useRefusal } from './useRefusal'

interface CodeArgs {
  readonly engine: OwnerEngine
  readonly phase: Phase
  readonly setPhase: (phase: Phase) => void
  readonly busy: RefObject<boolean>
  readonly refusal: Pick<ReturnType<typeof useRefusal>, 'refused' | 'typed'>
}

export function useCode({ engine, phase, setPhase, busy, refusal }: CodeArgs) {
  // The action of the code on the screen, until the engine refuses it or the card goes on.
  const open = useRef<Confirmation | null>(null)

  const confirm = (event: SyntheticEvent): void => {
    event.preventDefault()
    if (busy.current || phase.name !== 'code') return
    busy.current = true
    const { code, unanswered } = phase
    setPhase({ name: 'code', code, sending: true, unanswered })
    refusal.typed()
    const action = (open.current ??= engine.confirmation(code))
    const heard = (answer: Answer<Accepted>): void => {
      if (open.current !== action) return
      busy.current = false
      if (answer.kind === 'answer') {
        open.current = null
        refusal.typed()
        setPhase({ name: 'welcome', code })
        return
      }
      refusal.refused(answer)
      if (answer.kind === 'refused') open.current = null
      // Without a session this card can confirm nothing any more. If the code does not count, the next
      // sign-in offers a new one.
      const over = answer.kind === 'refused' && answer.refusal.reason_code === 'NOT_LOGGED_IN'
      setPhase(over ? { name: 'entering' } : { name: 'code', code, sending: false, unanswered: answer.kind !== 'refused' })
    }
    void action.send(heard).then(heard)
  }

  const later = (): void => {
    if (phase.name !== 'code') return
    open.current = null
    refusal.typed()
    setPhase({ name: 'welcome', code: phase.code, unanswered: phase.unanswered })
  }

  return { confirm, later }
}
