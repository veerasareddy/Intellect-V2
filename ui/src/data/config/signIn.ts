// The two commands of the Sign-in section (21 §5), inside the app only. A password passes through
// and is kept nowhere.
import { z } from 'zod'
import type { Accepted, SignedIn } from '@/contract/types'
import { ACCEPTED, contractSchema, createBridge, insideApp, type Answer, type Transport } from '../bridge'
const newCode = contractSchema<SignedIn>()(z.strictObject({ command_id: z.string(), recovery_code: z.exactOptional(z.string()) }))
interface SignInEngine {
  /** Both entries of the new password, and the password in force, which the engine asks for again. */
  readonly setPassword: (password: string, again: string, current: string) => Promise<Answer<Accepted>>
  /** The password in force. The new code counts from the moment it is confirmed. */
  readonly newRecoveryCode: (current: string) => Promise<Answer<SignedIn>>
}
export function signInEngine(inside: () => boolean = insideApp, transport?: Transport): SignInEngine | null {
  if (!inside()) return null
  const bridge = createBridge(transport)
  return {
    setPassword: (password, again, current) => bridge.command('owner.set_password', { password, password_again: again, reauth: { password: current } }, ACCEPTED).send(),
    newRecoveryCode: (current) => bridge.command('owner.new_recovery_code', { reauth: { password: current } }, newCode).send(),
  }
}
