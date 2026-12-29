import { useEffect, useMemo, useState, useSyncExternalStore } from 'react'
import { configEngine } from '@/data/config/engine'
import { fieldsOf, groupsOf, waitingOf, type Settings } from '@/data/config/view'
import { createConfig, type Config } from './logic/store'
import type { ConfigState } from './logic/state'
let shared: Config | null | undefined
/** Lets the store go with the session, so that the next sign-in subscribes anew (21 §5). */
export function forgetConfig(): void {
  shared?.end()
  shared = undefined
}
/** One store for one session of the page: a topic has one subscription at a time. */
function sharedConfig(): Config | null {
  if (shared === undefined) {
    const engine = configEngine()
    shared = engine === null ? null : createConfig(engine)
  }
  return shared
}
const NOTHING: ConfigState = { schema: null, values: {}, version: null, waiting: [], lost: null, unread: null, played: null, edits: {} }
const never = (): (() => void) => () => undefined
/** The configuration as the engine last gave it, and the store that holds it; the store is null in a browser, where there is no engine. */
export function useConfig(): { readonly config: Config | null; readonly state: ConfigState; readonly settings: Settings } {
  const [config] = useState(sharedConfig)
  const state = useSyncExternalStore(config?.subscribe ?? never, config?.get ?? (() => NOTHING))
  useEffect(() => { config?.attach() }, [config])
  const { schema, values, waiting, version } = state
  const settings = useMemo((): Settings => {
    const fields = schema === null ? [] : fieldsOf(schema, values, waiting)
    return { version, waiting: schema === null ? [] : waitingOf(schema, waiting), groups: groupsOf(fields), fields }
  }, [schema, values, waiting, version])
  return { config, state, settings }
}
