// The Studio's operations of 19 §4 as the bridge carries them: the names the shell registers and
// what each one takes and answers. Here and not in `bridge.ts`, which holds the transport.
import type {
  Accepted, ArchiveImpact, DefinitionDetail, DefinitionRequest, Definitions, DefinitionsRequest, NoFields,
  StudioCreate, StudioCreated, StudioRename, StudioRestore, StudioSwitch, StudioTemplates,
} from '@/contract/types'

export const STUDIO_CALLS = {
  'studio.definitions': 'studio_definitions',
  'studio.templates': 'studio_templates',
  'studio.definition': 'studio_definition',
  'studio.archive_impact': 'studio_archive_impact',
  'studio.create': 'studio_create',
  'studio.duplicate': 'studio_duplicate',
  'studio.rename': 'studio_rename',
  'studio.pause': 'studio_pause',
  'studio.resume': 'studio_resume',
  'studio.archive': 'studio_archive',
  'studio.restore': 'studio_restore',
} as const

export interface StudioQueries {
  'studio.definitions': { request: DefinitionsRequest; answer: Definitions }
  'studio.templates': { request: NoFields; answer: StudioTemplates }
  'studio.definition': { request: DefinitionRequest; answer: DefinitionDetail }
  'studio.archive_impact': { request: DefinitionRequest; answer: ArchiveImpact }
}

export interface StudioCommands {
  'studio.create': { body: StudioCreate; answer: StudioCreated }
  'studio.duplicate': { body: DefinitionRequest; answer: StudioCreated }
  'studio.rename': { body: StudioRename; answer: Accepted }
  'studio.pause': { body: StudioSwitch; answer: Accepted }
  'studio.resume': { body: StudioSwitch; answer: Accepted }
  'studio.archive': { body: DefinitionRequest; answer: Accepted }
  'studio.restore': { body: StudioRestore; answer: Accepted }
}
