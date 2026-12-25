/** How long the address stays good: the web view reads it some time after the click. */
export const KEEP_ADDRESS_MS = 60_000

/**
 * Offers `text` to the person as a file download, in a browser and in the app's window, where the
 * shell decides where it goes. The page does not learn whether the file arrived. The self-check of
 * the shell saves in the same way (`desktop/src/self_check.rs`): the two belong together.
 */
export function downloadText(filename: string, text: string, type = 'text/csv;charset=utf-8'): void {
  const url = URL.createObjectURL(new Blob([text], { type }))
  const link = document.createElement('a')
  link.href = url
  link.download = filename
  link.click()
  setTimeout(() => { URL.revokeObjectURL(url) }, KEEP_ADDRESS_MS)
}
