// How a position's protection reads: covered, partial n/m, or none with the reason (REQ-UI-026), and where it
// is held (A11): a resting target sits at the broker, a shield runs in the engine and stops if the machine sleeps.
/** The fields of a position these words are worked out from. A position row from the data layer has them all. */
interface Protected { readonly policy: string; readonly entry_working: boolean; readonly protection: { readonly state: string; readonly required: number; readonly working: number }; readonly shield: unknown }
type BadgeTone = 'good' | 'warn' | 'bad' | 'muted'
interface ProtectionBadge { readonly text: string; readonly tone: BadgeTone; readonly detail: string }
const none = (row: Protected): ProtectionBadge => {
  if (row.policy === 'USER_MANAGED') return { text: 'None', tone: 'muted', detail: 'You manage this exit; the engine will not place one.' }
  if (row.entry_working) return { text: 'None yet', tone: 'warn', detail: 'The entry is still filling; protection follows each fill.' }
  return { text: 'None', tone: 'bad', detail: 'No protective order is working for this position.' }
}
export function protectionBadge(row: Protected): ProtectionBadge {
  const { state, working, required } = row.protection
  switch (state) {
    case 'COVERED': return { text: 'Covered', tone: 'good', detail: `${String(working)} of ${String(required)} contracts have a protective order.` }
    case 'GAP': return { text: `Partial ${String(working)}/${String(required)}`, tone: 'warn', detail: `${String(required - working)} contracts have no protective order yet.` }
    case 'OVER': return { text: 'Over-covered', tone: 'bad', detail: `Protective orders cover ${String(working)} contracts but ${String(required)} are held.` }
    case 'PLACING': case 'OBLIGATED': return { text: 'Placing', tone: 'warn', detail: 'The protective order is being placed.' }
    case 'EXIT_MODE': return { text: 'Exiting', tone: 'muted', detail: 'The position is being closed.' }
    default: return none(row)
  }
}
/** Where each kind of protection lives, so the owner knows what survives the machine sleeping. */
export function protectionPlace(row: Protected): readonly string[] {
  const places: string[] = []
  if (row.protection.working > 0) places.push('target rests at the broker')
  if (row.shield) places.push('shield runs in the engine and stops if this machine sleeps')
  return places
}
