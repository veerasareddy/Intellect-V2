import { useEffect, useState } from 'react'
import type { StudioEngine } from '@/data/studioEngine'
/**
 * Whether the Studio holds a definition made from a starter template (25 §2): a template names the
 * definition last made from it, and the list of definitions holds it. Null while that is not known.
 */
export function useTemplatesInstalled(studio: StudioEngine | null): boolean | null {
  const [installed, setInstalled] = useState<boolean | null>(null)
  useEffect(() => {
    if (studio === null) return
    let alive = true
    void Promise.all([studio.templates(), studio.list()]).then(([templates, list]) => {
      if (!alive || templates.kind !== 'answer' || list.kind !== 'answer') return
      const held = new Set(list.data.definitions.map((row) => row.id))
      setInstalled(templates.data.templates.some((template) => template.definition !== null && held.has(template.definition)))
    })
    return () => { alive = false }
  }, [studio])
  return installed
}
