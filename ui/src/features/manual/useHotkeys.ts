import { useEffect, useRef } from 'react'
import { hotActionFor, type HotAction } from './logic/keymap'
const FIELDS = new Set(['INPUT', 'TEXTAREA', 'SELECT'])
/** True while the owner is typing in a field: the keys then belong to the field (REQ-UI-021). */
const typingIn = (target: EventTarget | null): boolean => target instanceof HTMLElement && (FIELDS.has(target.tagName) || target.isContentEditable)
/**
 * Listens for the Manual page's keys. Esc is never swallowed: a dialog closes itself on it. Keys are ignored while typing in a field, with a modifier held, and, except Esc and ?,
 * while a dialog is open, so a key never reaches an order behind a confirmation. A held key does not repeat an action.
 */
export function useHotkeys(onAction: (action: HotAction) => void, dialogOpen: boolean): void {
  const handler = useRef(onAction)
  handler.current = onAction
  const modal = useRef(dialogOpen)
  modal.current = dialogOpen
  useEffect(() => {
    const listener = (e: KeyboardEvent): void => {
      if (e.repeat || typingIn(e.target)) return
      const action = hotActionFor(e)
      if (!action) return
      if (modal.current && action.kind !== 'escape' && action.kind !== 'legend') return
      if (action.kind !== 'escape') e.preventDefault()
      handler.current(action)
    }
    window.addEventListener('keydown', listener)
    return () => { window.removeEventListener('keydown', listener) }
  }, [])
}
