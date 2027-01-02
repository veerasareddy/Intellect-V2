// The owner and their session, as the Rust engine holds them (19 §4, 21 §5). Inside the app only:
// a password or a recovery code passes through these calls and is kept nowhere.
import { z } from 'zod'
import type { Accepted, SignedIn, SystemStatus, SystemVersion } from '@/contract/types'
import { ACCEPTED, contractSchema, createBridge, insideApp, type Answer, type Transport } from './bridge'

/**
 * How long the page waits for a call that it can make again, before it says it got no answer.
 * A password that was sent is never given up, because it may still take effect.
 */
export const STATUS_LIMIT_MS = 10_000

const instrumentSession = z.strictObject({
  id: z.string(),
  state: z.enum(['OPEN', 'CLOSED', 'UNKNOWN']),
  reason: z.enum(['OUTSIDE_HOURS', 'WEEKEND', 'HOLIDAY', 'EARLY_CLOSE']).nullable(),
  open: z.string().nullable(),
  close: z.string().nullable(),
  next_open: z.string().nullable(),
})

/**
 * The owner, the count of the alerts and the sessions of today are left out until the data is `READY`,
 * and the played session unless one is loaded (19 §4).
 */
export const STATUS = contractSchema<SystemStatus>()(z.strictObject({
  data_state: z.enum(['CHECKING', 'UPDATING', 'READY']),
  owner: z.exactOptional(z.strictObject({ state: z.enum(['NONE', 'PRESENT', 'SECRET_MISSING']), earlier_install: z.boolean(), setup_due: z.boolean() })),
  alerts_waiting: z.exactOptional(z.number()),
  session: z.exactOptional(z.strictObject({ session: z.string(), kind: z.enum(['RECORDED', 'SYNTHETIC']) })),
  sessions: z.exactOptional(z.strictObject({ now: z.string(), instruments: z.array(instrumentSession) })),
  quit_waits: z.exactOptional(z.boolean()),
}))
const signedIn = contractSchema<SignedIn>()(z.strictObject({ command_id: z.string(), recovery_code: z.exactOptional(z.string()) }))
const version = contractSchema<SystemVersion>()(z.strictObject({ build_version: z.string(), build_commit: z.string(), contract_version: z.string() }))

export interface OwnerEngine {
  readonly status: () => Promise<Answer<SystemStatus>>
  readonly version: () => Promise<Answer<SystemVersion>>
  readonly create: (password: string, again: string) => Promise<Answer<SignedIn>>
  readonly login: (password: string) => Promise<Answer<SignedIn>>
  readonly logout: () => Promise<Answer<Accepted>>
  /** The owner leaves the set-up list; `showAgain` false is the tick on "Do not show this again" (25 §2). */
  readonly finishSetup: (showAgain: boolean) => Promise<Answer<Accepted>>
  /** The way back from a forgotten password: the recovery code and a new password, typed twice (21 §5). It opens no session. */
  readonly recover: (code: string, password: string, again: string) => Promise<Answer<Accepted>>
  /** The one action that says the offered code is written down; from then on the code counts. */
  readonly confirmation: (code: string) => Confirmation
}

export interface Confirmation {
  /** Sends the action, or sends it again. An answer that comes after the limit goes to `late`. */
  readonly send: (late: (answer: Answer<Accepted>) => void) => Promise<Answer<Accepted>>
}

function limited<T>(answer: Promise<Answer<T>>, late?: (answer: Answer<T>) => void): Promise<Answer<T>> {
  return new Promise((resolve) => {
    let over = false
    const timer = setTimeout(() => {
      over = true
      resolve({ kind: 'bridge_error', message: 'The engine did not answer in time' })
    }, STATUS_LIMIT_MS)
    void answer.then((value) => {
      if (over) { late?.(value); return }
      clearTimeout(timer)
      resolve(value)
    })
  })
}

/** The engine's side of the sign-in, or null in a browser, where there is no engine. */
export function ownerEngine(inside: () => boolean = insideApp, transport?: Transport): OwnerEngine | null {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return {
    status: () => limited(bridge.query('system.status', {}, STATUS)),
    version: () => bridge.query('system.version', {}, version),
    create: (password, again) => bridge.command('owner.create', { password, password_again: again }, signedIn).send(),
    login: (password) => bridge.command('session.login', { password }, signedIn).send(),
    logout: () => limited(bridge.command('session.logout', {}, ACCEPTED).send()),
    finishSetup: (showAgain) => bridge.command('owner.finish_setup', { show_again: showAgain }, ACCEPTED).send(),
    recover: (code, password, again) => bridge.command('owner.recover', { recovery_code: code, password, password_again: again }, ACCEPTED).send(),
    confirmation: (code) => {
      const action = bridge.command('owner.confirm_recovery_code', { recovery_code: code }, ACCEPTED)
      return { send: (late) => limited(action.send(), late) }
    },
  }
}
