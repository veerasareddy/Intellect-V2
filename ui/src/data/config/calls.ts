// The operations of 19 §4 that the Config page asks and commands, as the bridge carries them.
import type {
  Accepted, ConfigApply, ConfigBundle, ConfigChecked, ConfigDraftSaved, ConfigImport, ConfigRollback, ConfigSaveDraft,
  ConfigSchema, ConfigSection, ConfigSectionRequest, ConfigValidate, ConfigVersions, NoFields, OwnerNewRecoveryCode,
  OwnerSetPassword, SignedIn,
} from '@/contract/types'
export const CONFIG_CALLS = {
  'config.schema': 'config_schema',
  'config.section': 'config_section',
  'config.save_draft': 'config_save_draft',
  'config.validate': 'config_validate',
  'config.apply': 'config_apply',
  'config.rollback': 'config_rollback',
  'config.versions': 'config_versions',
  'config.export': 'config_export',
  'config.import': 'config_import',
  'owner.set_password': 'owner_set_password',
  'owner.new_recovery_code': 'owner_new_recovery_code',
} as const
export interface ConfigQueries {
  'config.schema': { request: NoFields; answer: ConfigSchema }
  'config.section': { request: ConfigSectionRequest; answer: ConfigSection }
  'config.versions': { request: NoFields; answer: ConfigVersions }
  'config.export': { request: NoFields; answer: ConfigBundle }
}
export interface ConfigCommands {
  'config.save_draft': { body: ConfigSaveDraft; answer: ConfigDraftSaved }
  'config.validate': { body: ConfigValidate; answer: ConfigChecked }
  'config.apply': { body: ConfigApply; answer: Accepted }
  'config.rollback': { body: ConfigRollback; answer: Accepted }
  'config.import': { body: ConfigImport; answer: ConfigDraftSaved }
  'owner.set_password': { body: OwnerSetPassword; answer: Accepted }
  'owner.new_recovery_code': { body: OwnerNewRecoveryCode; answer: SignedIn }
}
