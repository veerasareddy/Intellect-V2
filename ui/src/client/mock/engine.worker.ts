/// <reference lib="webworker" />
import type { HostIn, HostOut } from '../IntellectClient'
import { createEngineRuntime } from './host'

const handle = createEngineRuntime((m: HostOut) => (self as unknown as DedicatedWorkerGlobalScope).postMessage(m))
self.onmessage = (e: MessageEvent<HostIn>) => handle(e.data)
