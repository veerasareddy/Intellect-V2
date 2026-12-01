import { useEffect, useRef, useState, type RefObject } from 'react'
/** The width of an element in pixels, kept up to date as it is resized. A chart drawn in real pixels stays sharp at any size. */
export function useElementWidth<T extends HTMLElement>(fallback: number): { ref: RefObject<T | null>; width: number } {
  const ref = useRef<T>(null)
  const [width, setWidth] = useState(fallback)
  useEffect(() => {
    const el = ref.current
    if (!el) return
    const measure = (): void => { const w = Math.round(el.getBoundingClientRect().width); if (w > 0) setWidth(w) }
    measure()
    const observer = new ResizeObserver(measure)
    observer.observe(el)
    return () => { observer.disconnect() }
  }, [])
  return { ref, width }
}
