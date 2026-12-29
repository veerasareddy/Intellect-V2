// One store for the whole session: it follows the topic `config` once, reads the manifest and the
// values, keeps what the owner has typed while the page is left, and prepares the changes.
import type { TopicEvent } from '@/data/bridge'
import type { ConfigEngine } from '@/data/config/engine'
import type { Edits } from '@/data/config/fields'
import type { ConfigOutcome, ConfigSnapshot } from '@/contract/types'
import { preparing } from './prepare'
import { outcomes } from './settle'
import { cell, reader, why, type Step } from './state'
export function createConfig(engine: ConfigEngine) {
  const store = cell()
  const read = reader(engine, store)
  const heard = outcomes()
  const prepare = preparing(engine, store, heard, read)
  let stop: (() => Promise<unknown>) | null = null
  let failed = false // the subscription may be gone
  const hear = (event: TopicEvent<ConfigSnapshot, ConfigOutcome>): void => {
    if (event.kind === 'delta') {
      if (event.data.state !== 'IN_FORCE') heard.heard(event.data)
      // A rejected change changes no value.
      if (event.data.state !== 'REJECTED') void read()
    } else if (event.kind === 'snapshot') {
      failed = false
      store.set({ lost: null })
      void read()
    } else if (event.kind === 'stale') {
      failed = true
      store.set({ lost: 'Changes were missed on the way.' })
    } else {
      failed = true
      store.set({ lost: why(event) })
    }
  }
  const followed = (): void => {
    failed = false
    void stop?.()
    stop = engine.watch(hear)
  }
  /** Whether a played day is loaded: then Export is not offered (19 §4). */
  const day = async (): Promise<void> => {
    const answer = await engine.status()
    store.set({ played: answer.kind === 'answer' ? answer.data.session !== undefined : null })
  }
  return {
    get: store.get,
    subscribe: store.subscribe,
    ...prepare,
    /** The page is shown: the topic is followed, anew should it have failed, and everything is read. */
    attach: (): void => {
      if (stop === null || failed) followed()
      void read()
      void day()
    },
    /** What the owner has typed stays with the store while another page is shown. */
    setEdits: (edits: Edits): void => { store.set({ edits }) },
    refresh: (): void => { void read() },
    /** A bundle for the file, and the version it holds. */
    exported: async (): Promise<Step<{ readonly text: string; readonly version: number | null }>> => {
      const answer = await engine.export()
      return answer.kind === 'answer' ? { ok: true, data: { text: answer.data.bundle, version: store.get().version } } : { ok: false, text: why(answer) }
    },
    versions: () => engine.versions(),
    /** The session is over: stop following the topic. */
    end: (): void => {
      void stop?.()
      stop = null
    },
  }
}
export type Config = ReturnType<typeof createConfig>
