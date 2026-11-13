// Engine host: the MockEngine behind a message boundary. In the browser it runs in a Web
// Worker (ADR-0008); tests and environments without workers use the inline host.
import { MockEngine } from '../../mock/engine/engine'
import type { EngineHost, HostIn, HostOut } from '../IntellectClient'

/** Shared message handler used by both hosts. */
export function createEngineRuntime(send: (m: HostOut) => void) {
  let engine: MockEngine | null = null
  let timer: ReturnType<typeof setInterval> | null = null
  return (m: HostIn) => {
    if (m.op === 'init') {
      engine = new MockEngine({ scenario: m.scenario, source: m.source })
      engine.onEmit((env) => send({ op: 'envelope', env }))
      if (timer) clearInterval(timer)
      timer = setInterval(() => engine!.tick(250), 250)
      send({ op: 'ready' })
      return
    }
    if (!engine) return
    if (m.op === 'subscribe' || m.op === 'resync') send({ op: 'envelope', env: engine.subscribe(m.topic) })
    else if (m.op === 'unsubscribe') engine.unsubscribe(m.topic)
    else if (m.op === 'command') send({ op: 'result', id: m.id, result: engine.command(m.name, m.body, m.key) })
  }
}

export function inlineHost(): EngineHost {
  let cb: (m: HostOut) => void = () => {}
  const handle = createEngineRuntime((m) => queueMicrotask(() => cb(m)))
  return { post: (m) => queueMicrotask(() => handle(m)), onMessage: (f) => { cb = f }, terminate: () => {} }
}

export function workerHost(): EngineHost {
  const w = new Worker(new URL('./engine.worker.ts', import.meta.url), { type: 'module' })
  return { post: (m) => w.postMessage(m), onMessage: (f) => { w.onmessage = (e: MessageEvent<HostOut>) => f(e.data) }, terminate: () => w.terminate() }
}
