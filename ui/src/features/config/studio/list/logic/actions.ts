// The commands of the page. Each waits for the engine; what follows from it is what the engine then
// says of the row.
import type { Answer } from '@/data/bridge'
import type { StudioCreate, StudioCreated, DefinitionRow } from '@/contract/types'
import { NEW, type Studio } from './store'

/** Pauses what is on and resumes what is paused, for the version the row shows. */
export function toggle(studio: Studio, row: DefinitionRow) {
  const on = row.state === 'ACTIVE'
  const call = on ? studio.engine.pause : studio.engine.resume
  const to = on ? 'PAUSED' : 'ACTIVE'
  return studio.run({ key: row.id, send: () => call(row.id, row.version), until: to, shows: (now) => now.state === to, said: on ? 'Paused.' : 'Resumed.' })
}

export const rename = (studio: Studio, id: string, name: string) =>
  studio.run({ key: id, send: () => studio.engine.rename(id, name), until: 'RENAMED', shows: (now) => now.name === name.trim(), said: 'Renamed. The name is the only thing that changed.' })

export const archive = (studio: Studio, id: string) =>
  studio.run({ key: id, send: () => studio.engine.archive(id), until: 'ARCHIVED', shows: (now) => now.state === 'ARCHIVED', said: 'Archived. Its history stays.' })

export const restore = (studio: Studio, id: string, password: string) =>
  studio.run({ key: id, send: () => studio.engine.restore(id, password), until: 'DRAFT', shows: (now) => now.state === 'DRAFT', said: 'Restored as a new draft. It runs nothing.' })

/** Sends a command that makes a definition, and gives the new id once the list holds it. */
async function making(studio: Studio, key: string, send: () => Promise<Answer<StudioCreated>>, said: string) {
  const made: { id: string | null } = { id: null }
  const outcome = await studio.run({
    key, until: null, said,
    send: async () => {
      const answer = await send()
      if (answer.kind === 'answer') made.id = answer.data.id
      return answer
    },
  })
  return { outcome, id: outcome?.ok === true ? made.id : null }
}

export const duplicate = (studio: Studio, id: string) =>
  making(studio, id, () => studio.engine.duplicate(id), 'Duplicated as a new draft.')

export const create = (studio: Studio, what: StudioCreate) =>
  making(studio, NEW, () => studio.engine.create(what), 'Draft created. It runs nothing.')
