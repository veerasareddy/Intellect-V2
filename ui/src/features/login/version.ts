/** Footer label for the version the backend reports; empty while unknown. Never a made-up number. */
export function formatVersionLabel(version: string | null | undefined): string {
  const trimmed = (version ?? '').trim()
  if (trimmed === '' || trimmed === 'unknown') return ''
  return trimmed.startsWith('v') ? trimmed : `v${trimmed}`
}
