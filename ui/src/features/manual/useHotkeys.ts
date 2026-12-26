import { useEffect, useRef } from 'react'
import { hotActionFor, type HotAction } from './logic/keymap'
const FIELDS = new Set(['INPUT', 'TEXTAREA', 'SELECT'])
/** True while the owner is typing in a field: the keys then belong to the field (REQ-UI-021). */
const typingIn = (target: EventTarget | null): boolean => target instanceof HTMLElement && (FIELDS.has(target.tagName) || target.isContentEditable)
/**
 * Listens for the Manual page's keys. Esc is never swallowed: a dialog closes itself on it. Keys are ignored while typing in a field, with a modifier held, and, except Esc and ?,
 * while any dialog is open, so a key never reaches an order behind a confirmation or a large chart. A held key does not repeat an action.
 */
export function useHotkeys(onAction: (action: HotAction) => void): void {
  const handler = useRef(onAction)
  handler.current = onAction
  useEffect(() => {
    const listener = (e: KeyboardEvent): void => {
      if (e.repeat || typingIn(e.target)) return
      const action = hotActionFor(e)
      if (!action) return
      // Asked of the page itself, so that no layer can be forgotten.
      if (action.kind !== 'escape' && action.kind !== 'legend' && document.querySelector('dialog[open]') !== null) return
      if (action.kind !== 'escape') e.preventDefault()
      handler.current(action)
    }
    window.addEventListener('keydown', listener)
    return () => { window.removeEventListener('keydown', listener) }
  }, [])
}
