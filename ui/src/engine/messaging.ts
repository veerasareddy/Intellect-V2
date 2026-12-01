// Pairing Telegram and verifying email (17-alerts §4, REQ-ALR-004). Telegram: the app shows a one-time code valid for ten minutes; the owner
// sends it to the bot as /start <code>; the engine binds that chat. Email: a code is mailed to the address and must be typed back before the
// address receives alerts. The mock has no bot and no mail server: `bot` and the code shown are what they would do. Nothing leaves this computer.
import { hash32 } from './rng'
export type TelegramState = { readonly state: 'NOT_PAIRED' } | { readonly state: 'PAIRING'; readonly code: string; readonly expiresAt: number } | { readonly state: 'PAIRED'; readonly handle: string }
export type EmailState = { readonly state: 'NOT_CONNECTED' } | { readonly state: 'CODE_SENT'; readonly address: string; readonly sentAt: number } | { readonly state: 'VERIFIED'; readonly address: string }
const ALPHABET = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789'
/** A one-time code the owner can read out and type: six letters and digits with no look-alikes, shown as XXX-XXX. */
function codeFrom(seed: number): string {
  let n = seed >>> 0
  let out = ''
  for (let i = 0; i < 6; i++) { out += ALPHABET[n % ALPHABET.length] ?? 'A'; n = Math.floor(n / ALPHABET.length) + hash32(String(n + i)) }
  return `${out.slice(0, 3)}-${out.slice(3)}`
}
const maskAddress = (a: string): string => { const [user = '', host = ''] = a.split('@'); return `${user.slice(0, 1)}•••@${host}` }
export class Messaging {
  private telegram: TelegramState = { state: 'NOT_PAIRED' }
  private email: EmailState = { state: 'NOT_CONNECTED' }
  private n = 0
  private mailCode = ''
  /** What Telegram looks like now; an expired code is gone. */
  telegramNow(now: number): TelegramState {
    if (this.telegram.state === 'PAIRING' && now >= this.telegram.expiresAt) this.telegram = { state: 'NOT_PAIRED' }
    return this.telegram
  }
  startTelegram(now: number, ttlS: number): TelegramState {
    this.telegram = { state: 'PAIRING', code: codeFrom(hash32(`tg:${String(now)}:${String(++this.n)}`)), expiresAt: now + ttlS * 1000 }
    return this.telegram
  }
  /** The bot receiving `/start <code>`. A wrong or expired code binds nothing. */
  bindTelegram(code: string, now: number, handle: string): boolean {
    const t = this.telegramNow(now)
    if (t.state !== 'PAIRING' || t.code !== code.trim().toUpperCase()) return false
    this.telegram = { state: 'PAIRED', handle }
    return true
  }
  unpairTelegram(): void { this.telegram = { state: 'NOT_PAIRED' } }
  emailNow(): EmailState { return this.email }
  /** Sends the verification code. The code is returned only so the mock can show it; a real one goes to the inbox. */
  startEmail(address: string, now: number): string {
    this.mailCode = String(100000 + (hash32(`mail:${address}:${String(now)}:${String(++this.n)}`) % 900000))
    this.email = { state: 'CODE_SENT', address, sentAt: now }
    return this.mailCode
  }
  verifyEmail(code: string): boolean {
    if (this.email.state !== 'CODE_SENT' || code.trim() !== this.mailCode) return false
    this.email = { state: 'VERIFIED', address: this.email.address }
    return true
  }
  removeEmail(): void { this.email = { state: 'NOT_CONNECTED' }; this.mailCode = '' }
  maskedEmail(): string | null { return this.email.state === 'NOT_CONNECTED' ? null : maskAddress(this.email.address) }
}
