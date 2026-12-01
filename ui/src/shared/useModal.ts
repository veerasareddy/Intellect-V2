import { useEffect, useRef, type RefObject } from 'react'
/** Opens and closes a native <dialog> with `open`: focus is trapped while it is open, and the caller handles Esc through onCancel. */
export function useModal(open: boolean): RefObject<HTMLDialogElement | null> {
  const ref = useRef<HTMLDialogElement>(null)
  useEffect(() => {
    const dialog = ref.current
    if (!dialog) return
    if (open && !dialog.open) dialog.showModal()
    if (!open && dialog.open) dialog.close()
  }, [open])
  return ref
}
