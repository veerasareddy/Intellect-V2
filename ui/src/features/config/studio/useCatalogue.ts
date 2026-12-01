import { useEffect, useState } from 'react'
import { fetchCatalogue, type Catalogue } from '@/data/studio'
/** The rule catalogue the builder is generated from. It changes only with an engine release, so it is read once. */
export function useCatalogue(): Catalogue | null {
  const [catalogue, setCatalogue] = useState<Catalogue | null>(null)
  useEffect(() => { void fetchCatalogue().then((r) => { if (r.ok) setCatalogue(r.data) }) }, [])
  return catalogue
}
