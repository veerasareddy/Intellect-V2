/** One step of an editor: what it is called, what it says now in a few words, and whether it is fine, has something to fix, or is not in use. */
export interface Step {
  readonly key: string
  readonly title: string
  readonly summary: string
  readonly tone: 'ok' | 'bad' | 'off'
}
/** A step is fine until the engine names something wrong in it. */
export const toneOf = (problems: number, off = false): Step['tone'] => (problems > 0 ? 'bad' : off ? 'off' : 'ok')
