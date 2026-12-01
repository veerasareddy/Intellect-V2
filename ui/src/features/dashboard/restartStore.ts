import { RESTART_KEY, parseSavedRestart, type SavedRestart } from './logic/restart'

/** Remembers a restart in progress, so reloading the page mid-restart picks it back up. */
export function saveRestart(notice: string): void {
  try { localStorage.setItem(RESTART_KEY, JSON.stringify({ ts: Date.now(), notice })) } catch { /* optional */ }
}

export function clearRestart(): void {
  try { localStorage.removeItem(RESTART_KEY) } catch { /* optional */ }
}

export function loadRestart(): SavedRestart | null {
  try {
    const saved = parseSavedRestart(localStorage.getItem(RESTART_KEY), Date.now())
    if (!saved) clearRestart()
    return saved
  } catch {
    return null
  }
}
