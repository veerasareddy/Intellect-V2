// What the view of one trade draws. Every value is already words.
export type Tone = 'ok' | 'bad' | 'warn' | 'info'
export type ValueTone = 'good' | 'bad' | 'gold' | 'cyan' | 'warn'

export interface Chip { readonly label: string; readonly value: string; readonly tone?: ValueTone | undefined }
export interface Check { readonly label: string; readonly ok: boolean | null; readonly detail: string }
export interface Line { readonly label: string; readonly value: string }

export interface Card {
  readonly key: string
  readonly icon: string
  readonly title: string
  readonly ts: string | null
  readonly tone: Tone
  readonly chips: readonly Chip[]
  readonly checks: readonly Check[]
  readonly math: readonly Line[]
  readonly callouts: readonly string[]
  /** A gate that did not end the decision: it may stand behind the line that counts them. */
  readonly fold?: 'passed' | 'unused' | undefined
}

export interface Phase { readonly key: string; readonly title: string; readonly icon: string }

export interface Step {
  readonly n: number
  readonly ts: string
  readonly phase: string
  readonly title: string
  readonly tone: Tone
  /** Bookkeeping is left out of "Key steps". */
  readonly bookkeeping: boolean
  readonly facts: readonly Line[]
}
