// The environment, Dry Run, the routes and the kill switch (19 §5, topic `mode`), as the engine sent
// them. The top bar and the Trade Story page both follow the topic. The shell keeps one subscription
// of a window to a topic and ends the older one, so they share this one copy.
import { z } from 'zod'
import type { Mode } from '@/contract/types'
import { contractSchema, createBridge, type Transport } from './bridge'
import { topicCopies, type TopicCopy } from './topics'

const perEnvironment = <T extends z.ZodType>(of: T) => z.strictObject({ paper: of, live: of })
export const MODE = contractSchema<Mode>()(z.strictObject({
  environment: z.enum(['paper', 'live']), dry_run: perEnvironment(z.boolean()),
  manual_route: perEnvironment(z.enum(['ACCOUNT', 'SIM'])), kill_switch: z.boolean(), automated_book: z.enum(['LIVE', 'PAPER', 'DRY']),
}))

const copies = new Map<Transport | undefined, TopicCopy<Mode>>()

/** The one copy of the topic; without a transport that of the app. */
export function modeCopy(transport?: Transport): TopicCopy<Mode> {
  let copy = copies.get(transport)
  if (copy === undefined) {
    const bridge = createBridge(transport)
    copy = topicCopies<Mode, Mode>(
      (_key, listener) => bridge.subscribe('mode', { snapshot: MODE, delta: MODE }, listener),
      (_held, change) => change,
    )()
    copies.set(transport, copy)
  }
  return copy
}
