// The Studio's operations of 19 §4 as the bridge carries them: the names the shell registers and
// what each one takes and answers. Here and not in `bridge.ts`, which holds the transport.
import type {
  Accepted, ArchiveImpact, DefinitionDetail, DefinitionRequest, Definitions, DefinitionsRequest, NoFields,
  StudioApply, StudioCatalogue, StudioCreate, StudioCreated, StudioPreviewed, StudioRename, StudioRestore,
  StudioSaveDraft, StudioSwitch, StudioTemplates, StudioValidate,
} from '@/contract/types'

export const STUDIO_CALLS = {
  'studio.definitions': 'studio_definitions',
  'studio.templates': 'studio_templates',
  'studio.catalogue': 'studio_catalogue',
  'studio.definition': 'studio_definition',
  'studio.archive_impact': 'studio_archive_impact',
  'studio.create': 'studio_create',
  'studio.duplicate': 'studio_duplicate',
  'studio.rename': 'studio_rename',
  'studio.pause': 'studio_pause',
  'studio.resume': 'studio_resume',
  'studio.archive': 'studio_archive',
  'studio.restore': 'studio_restore',
  'studio.save_draft': 'studio_save_draft',
  'studio.validate': 'studio_validate',
  'studio.preview': 'studio_preview',
  'studio.apply': 'studio_apply',
} as const

export interface StudioQueries {
  'studio.definitions': { request: DefinitionsRequest; answer: Definitions }
  'studio.templates': { request: NoFields; answer: StudioTemplates }
  'studio.catalogue': { request: NoFields; answer: StudioCatalogue }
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
  'studio.save_draft': { body: StudioSaveDraft; answer: Accepted }
  'studio.validate': { body: StudioValidate; answer: Accepted }
  'studio.preview': { body: DefinitionRequest; answer: StudioPreviewed }
  'studio.apply': { body: StudioApply; answer: Accepted }
}
