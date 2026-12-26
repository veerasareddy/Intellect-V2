import { useEffect, useRef } from 'react'
import { hotActionFor, type HotAction } from './logic/keymap'
const FIELDS = new Set(['INPUT', 'TEXTAREA', 'SELECT'])
/** True while the owner is typing in a field: the keys then belong to the field (REQ-UI-021). */
const typingIn = (target: EventTarget | null): boolean => target instanceof HTMLElement && (FIELDS.has(target.tagName) || target.isContentEditable)
/**
 * True when no control has the focus. Enter sends an armed order only then: on anything that can have the focus, a button, a
 * link, a tab, the key is that control's own. Asked this way round, a new kind of control cannot be forgotten.
 */
const atPage = (target: EventTarget | null): boolean => target === document.body
/**
 * Listens for the Manual page's keys. Esc is never swallowed: a dialog closes itself on it. Keys are ignored while typing in a field, with a modifier held, and, except Esc and ?,
 * while any dialog is open, so a key never reaches an order behind a confirmation or a large chart. A held key does not repeat an action.
 */
export function useHotkeys(onAction: (action: HotAction) => void): void {
  const handler = useRef(onAction)
  handler.current = onAction
  useEffect(() => {
    const listener = (e: KeyboardEvent): void => {
      if (typingIn(e.target)) return
      // A held Enter must not press again whatever has the focus by then: Send now, BUY, or the confirmation BUY opened.
      if (e.repeat) { if (e.key === 'Enter') e.preventDefault(); return }
      const action = hotActionFor(e)
      if (!action || (action.kind === 'send' && !atPage(e.target))) return
      // Asked of the page itself, so that no layer can be forgotten.
      if (action.kind !== 'escape' && action.kind !== 'legend' && document.querySelector('dialog[open]') !== null) return
      if (action.kind !== 'escape') e.preventDefault()
      handler.current(action)
    }
    window.addEventListener('keydown', listener)
    return () => { window.removeEventListener('keydown', listener) }
  }, [])
}
