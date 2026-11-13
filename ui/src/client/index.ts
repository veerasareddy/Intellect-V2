import { useCallback, useSyncExternalStore } from 'react'
import { EnvelopeClient, type DataSource, type IntellectClient } from './IntellectClient'
import { createLiveClient } from './live/LiveClient'
import { inlineHost, workerHost } from './mock/host'

let client: IntellectClient | null = null
const listeners = new Set<() => void>()

export function dataSource(): DataSource {
  const fromUrl = typeof window !== 'undefined' ? new URLSearchParams(window.location.search).get('source') : null
  return ((fromUrl ?? import.meta.env.VITE_DATA_SOURCE ?? 'mock') as DataSource)
}

export function scenarioFromUrl(): string {
  if (typeof window === 'undefined') return 'NORMAL_SESSION'
  return new URLSearchParams(window.location.search).get('scenario') ?? 'NORMAL_SESSION'
}

export function getClient(): IntellectClient {
  if (client) return client
  const src = dataSource()
  if (src === 'live') return createLiveClient()
  const host = typeof Worker !== 'undefined' && !import.meta.env.VITEST ? workerHost() : inlineHost()
  client = new EnvelopeClient(src, host, scenarioFromUrl())
  return client
}

/** Restart the mock with another scenario (scenario player). */
export function loadScenario(id: string) {
  const url = new URL(window.location.href)
  url.searchParams.set('scenario', id)
  window.location.href = url.toString()
}

export function setClientForTests(c: IntellectClient) { client = c; for (const l of listeners) l() }

/** Subscribe a component to one topic. */
export function useTopic<T>(topic: string | null): T | undefined {
  const sub = useCallback((onChange: () => void) => (topic ? getClient().subscribe(topic, onChange) : () => {}), [topic])
  const snap = useCallback(() => (topic ? getClient().get<T>(topic) : undefined), [topic])
  return useSyncExternalStore(sub, snap)
}

export function useLinkStatus() {
  return useSyncExternalStore((cb) => getClient().onStatus(cb), () => getClient().status())
}
