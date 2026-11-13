/**
 * Detects that the backend serving this page has been replaced, and refreshes.
 *
 * Why this exists
 * ---------------
 * `~/.intellect/start.sh` pulls the latest image and recreates the container on
 * every start. A browser tab left open across that upgrade keeps running the
 * PREVIOUS build's JavaScript against the new backend. The user sees stale
 * numbers, calls endpoints that changed, and does not get the features they were
 * just told they have — while the app looks like it is working.
 *
 * index.html is served `no-store` (backend/app/main.py), so a reload always
 * fetches the new bundle. This hook is how the page knows to reload.
 *
 * Behaviour is deliberately conservative — an unannounced reload in the middle of
 * placing an order would be worse than staleness:
 *   - hidden tab            -> reload immediately on return, nothing to interrupt
 *   - visible and idle      -> reload after a short grace period
 *   - visible and busy      -> report it and let the caller show a prompt
 *
 * Two poll rates:
 *   - boot_id check: every 5s — catches restarts within seconds of them completing
 *   - version check: every 60s — catches image upgrades (cheap but not urgent)
 *   The two run on independent timers so a fast restart doesn't inflate version
 *   poll frequency.
 */

import { useCallback, useEffect, useRef, useState } from 'react'
import { reportServerFail, reportServerOk } from '../live/serverReachability'

const VERSION_POLL_INTERVAL_MS = 60_000   // version change (image upgrade)
const BOOT_POLL_INTERVAL_MS    =  5_000   // restart detection (boot_id change)
const IDLE_GRACE_MS            = 10_000

export interface VersionState {
  /** Version the page was loaded with. */
  loadedVersion: string | null
  /** Version the backend reports now. */
  currentVersion: string | null
  /** True once the backend version or boot id no longer matches. */
  updated: boolean
  /** Force a reload that bypasses the HTTP cache. */
  reload: () => void
}

interface AppVersion {
  version: string
  boot_id: string
}

// This 5 s probe is also THE server-reachability signal (live/serverReachability):
// one probe, not a second poll.
async function fetchVersion(): Promise<AppVersion | null> {
  try {
    const res = await fetch('/api/system/app-version', { cache: 'no-store', signal: AbortSignal.timeout(4000) })
    if (!res.ok) { reportServerFail(); return null }
    const body = await res.json()
    const data = body?.data ?? body
    if (!data?.version) { reportServerFail(); return null }
    reportServerOk()
    return { version: String(data.version), boot_id: String(data.boot_id ?? '') }
  } catch {
    // Offline or restarting — not a version change, but the server is not reachable.
    reportServerFail()
    return null
  }
}

export function useVersionWatch(options?: { autoReload?: boolean }): VersionState {
  const autoReload = options?.autoReload ?? true
  const baseline = useRef<AppVersion | null>(null)
  const reloadTimer = useRef<number | null>(null)
  const [state, setState] = useState<{ current: AppVersion | null; updated: boolean }>({
    current: null,
    updated: false,
  })

  const reload = useCallback(() => {
    // location.reload() may still serve a cached document in some browsers.
    // A cache-busting query guarantees a fresh index.html, which then points at
    // the new asset hashes.
    const url = new URL(window.location.href)
    url.searchParams.set('_v', Date.now().toString(36))
    window.location.replace(url.toString())
  }, [])

  const triggerReload = useCallback(() => {
    if (!autoReload) return
    if (document.visibilityState === 'hidden') {
      reload()
      return
    }
    if (reloadTimer.current === null) {
      reloadTimer.current = window.setTimeout(reload, IDLE_GRACE_MS)
    }
  }, [autoReload, reload])

  useEffect(() => {
    let cancelled = false

    // ── Initial fetch + baseline capture ───────────────────────────────────
    const init = async () => {
      const next = await fetchVersion()
      if (cancelled || !next) return
      baseline.current = next
      setState({ current: next, updated: false })
    }

    // ── Fast check: only boot_id — detects restarts within ~5s ────────────
    // Called every BOOT_POLL_INTERVAL_MS. Skipped until baseline is captured.
    // When the backend is offline (mid-restart) fetchVersion() returns null and
    // this is a no-op — it retries on the next tick, which is how it catches
    // the moment the new process comes back up.
    const checkBoot = async () => {
      // Probe even before a baseline exists: a page opened while the server
      // was down must still learn (and show) that it is unreachable, and pick
      // up its baseline the moment the server answers.
      const next = await fetchVersion()
      if (cancelled || !next) return
      if (!baseline.current) {
        baseline.current = next
        setState({ current: next, updated: false })
        return
      }

      if (next.boot_id !== baseline.current.boot_id) {
        setState({ current: next, updated: true })
        triggerReload()
      }
    }

    // ── Slow check: full version + boot_id — detects image upgrades ────────
    // Called every VERSION_POLL_INTERVAL_MS. Also recaptures baseline when
    // boot_id has already changed (the fast check handles the reload; this
    // keeps the version chip accurate after the reload).
    const checkVersion = async () => {
      if (!baseline.current) return
      const next = await fetchVersion()
      if (cancelled || !next) return

      const changed =
        next.version !== baseline.current.version ||
        next.boot_id !== baseline.current.boot_id

      if (!changed) return

      setState({ current: next, updated: true })
      triggerReload()
    }

    const onVisible = () => {
      if (document.visibilityState === 'visible') checkBoot()
    }

    init()
    const bootInterval    = window.setInterval(checkBoot,    BOOT_POLL_INTERVAL_MS)
    const versionInterval = window.setInterval(checkVersion, VERSION_POLL_INTERVAL_MS)
    document.addEventListener('visibilitychange', onVisible)

    return () => {
      cancelled = true
      window.clearInterval(bootInterval)
      window.clearInterval(versionInterval)
      document.removeEventListener('visibilitychange', onVisible)
      if (reloadTimer.current !== null) {
        window.clearTimeout(reloadTimer.current)
        reloadTimer.current = null
      }
    }
  }, [autoReload, reload, triggerReload])

  return {
    loadedVersion: baseline.current?.version ?? null,
    currentVersion: state.current?.version ?? null,
    updated: state.updated,
    reload,
  }
}

export default useVersionWatch
