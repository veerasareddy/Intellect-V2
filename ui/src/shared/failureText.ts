// Structurally the data layer's ApiFailure: shared UI cannot import the data layer, and a failure from it fits.
type Failure =
  | { readonly kind: 'network' }
  | { readonly kind: 'http'; readonly status: number; readonly message: string; readonly reasonCode?: string }
  | { readonly kind: 'invalid'; readonly message: string }
/** What the owner is told when a command fails. A refusal names its reason code; a lost connection says nothing changed. */
export function failureText(failure: Failure): string {
  switch (failure.kind) {
    case 'network': return 'Could not reach the engine. Nothing was changed.'
    case 'invalid': return 'The engine replied in a way this screen does not understand. Check the list before trying again.'
    case 'http': return failure.reasonCode ? `${failure.message} (${failure.reasonCode})` : failure.message
  }
}
