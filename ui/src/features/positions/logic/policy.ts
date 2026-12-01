import type { ManagementPolicy } from '@/data/positions'
interface PolicyInfo { readonly label: string; readonly detail: string }
export const POLICIES: Readonly<Record<ManagementPolicy, PolicyInfo>> = {
  SYSTEM_MANAGED: { label: 'System managed', detail: 'The engine places the target, runs the shield and exits for you.' },
  USER_MANAGED: { label: 'You manage', detail: 'You place and move every exit. The shield and automatic protection stop.' },
  PROTECTION_ONLY: { label: 'Protection only', detail: 'The engine keeps the protective order in place; you decide the exit.' },
  UNRESOLVED: { label: 'Unresolved', detail: 'The engine could not tell who manages this position. Choose one.' },
}
/** The policies an owner can choose, in the order they are offered. UNRESOLVED is a state, never a choice. */
export const CHOICES: readonly ManagementPolicy[] = ['SYSTEM_MANAGED', 'PROTECTION_ONLY', 'USER_MANAGED']
/** Taking over a position switches the engine's automatic protection off, so it asks first. */
export const needsConfirmation = (from: ManagementPolicy, to: ManagementPolicy): boolean => to === 'USER_MANAGED' && from !== 'USER_MANAGED'
