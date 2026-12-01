import { useState } from 'react'
/** Returns the same object for as long as the value has the same content, so an effect that depends on it runs when the content changes and not on every new copy. */
export function useStable<T>(value: T): T {
  const [held, setHeld] = useState(value)
  if (JSON.stringify(held) === JSON.stringify(value)) return held
  setHeld(value)
  return value
}
