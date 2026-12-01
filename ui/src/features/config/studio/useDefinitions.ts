import { useCallback, useState } from 'react'
import { fetchDefinition, fetchDefinitions, type DefinitionDetail, type DefinitionList } from '@/data/studio'
import { mapResult, useFeed, type Feed } from '@/shared/useFeed'
import { usePageActive } from '@/shared/usePageActive'
const POLL_MS = 3000
/** Every scanner and strategy with its state, refreshed every three seconds while the tab is visible; `reload` refreshes at once after a command. */
export function useDefinitions(): { feed: Feed<DefinitionList>; reload: () => void } {
  const [version, setVersion] = useState(0)
  const load = useCallback(async () => mapResult(await fetchDefinitions(), (l) => l), [])
  const feed = useFeed(load, POLL_MS, usePageActive(), version)
  return { feed, reload: () => { setVersion((v) => v + 1) } }
}
/** One definition with its versions. */
export function useDefinition(id: string, refreshKey: number): Feed<DefinitionDetail> {
  const load = useCallback(async () => mapResult(await fetchDefinition(id), (d) => d), [id])
  return useFeed(load, POLL_MS, usePageActive(), refreshKey)
}
