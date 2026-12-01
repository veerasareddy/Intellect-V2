import { useEffect, useRef, type RefObject } from 'react'

/**
 * Feeds one data-driven value (for example an instrument colour from the registry) to CSS as a custom
 * property on the element. Inline `style` is banned in this codebase; this is the one way a value that
 * only exists at run time reaches a stylesheet, which then uses `var(--name)`.
 */
export function useCssVar<T extends HTMLElement>(name: `--${string}`, value: string): RefObject<T | null> {
  const ref = useRef<T>(null)
  useEffect(() => {
    ref.current?.style.setProperty(name, value)
  }, [name, value])
  return ref
}
