import { useEffect, useState } from 'react'
import type { Answer } from '@/data/bridge'
import { NO_ANSWER } from './logic/store'

type Read<T> = { readonly data: T } | { readonly why: string } | null

/**
 * One query of the engine, asked anew when `ask` or `again` changes. Null until the first answer;
 * a later ask keeps what was shown until the new one is there.
 */
export function useRead<T>(ask: () => Promise<Answer<T>>, again?: unknown): Read<T> {
  const [read, setRead] = useState<Read<T>>(null)
  useEffect(() => {
    let left = false
    void ask().then((answer) => {
      if (left) return
      if (answer.kind === 'answer') setRead({ data: answer.data })
      else setRead({ why: answer.kind === 'refused' ? answer.refusal.message : NO_ANSWER })
    })
    return () => { left = true }
  }, [ask, again])
  return read
}
