// Why a typed value cannot be a value of its setting, checked as the owner types (CR-124). The engine
// is the judge at Review; this only keeps a plain mistake from waiting that long.
import type { ConfigSchema } from '@/contract/types'
import { problemOf, type Edits } from '@/data/config/fields'
export function typedProblems(edits: Edits, schema: ConfigSchema | null): Readonly<Record<string, string>> {
  const fields = schema?.fields ?? []
  return Object.fromEntries(Object.entries(edits).flatMap(([id, typed]) => {
    const f = fields.find((one) => one.id === id)
    const problem = f === undefined ? null : problemOf(f, typed)
    return problem === null ? [] : [[id, problem] as const]
  }))
}
