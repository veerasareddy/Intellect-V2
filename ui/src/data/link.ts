// The one link of a page to the engine (19 §5). The page answers every heartbeat with the call
// `heartbeat`. When none has come for 5 s the link is stale, and the page repeats the call every
// 2 s: the host counts a page that does not call as one that no longer reads.
//
// A stale link takes every topic out of step, and only a snapshot brings one back. A snapshot that
// comes while the link is stale holds for one repeat, because the host sends it before its next
// heartbeat. The host begins a topic again only if it counted the page as silent as well, so at the
// next heartbeat a topic that still waits for its snapshot asks for a resync, once.

/** How long without a heartbeat makes the link stale. */
export const SILENT_MS = 5_000
const ASK_MS = 2_000

/** Starts a timer and returns the function that ends it. */
export type After = (ms: number, run: () => void) => () => void

export const after: After = (ms, run) => {
  const timer = setTimeout(run, ms)
  return () => { clearTimeout(timer) }
}

/** What the link may ask of one subscription. */
interface Followed {
  /** Takes it out of step and says so; false when it was not in step. */
  readonly drop: () => boolean
  /** Asks for a resync if it still has no snapshot. */
  readonly ask: () => void
}

interface Follower {
  readonly silent: () => void
  readonly back: () => void
  readonly ended: () => void
}

function follower({ drop, ask }: Followed, stale: () => boolean) {
  let missed = false // dropped by the link, and no resync asked for it since
  let fresh = false // its snapshot came while the link was stale
  const leaveStep = () => { if (drop()) missed = true }
  return {
    snapshot: () => { fresh = stale() },
    silent: () => {
      if (fresh) fresh = false
      else leaveStep()
    },
    back: () => {
      fresh = false
      if (!missed) return
      missed = false
      ask()
    },
    /** The engine has no session, so the subscription has ended. */
    ended: leaveStep,
  }
}

/** `ask` makes the call and says whether it found no session. */
export function createLink(timer: After, ask: () => Promise<boolean>) {
  const followers = new Set<Follower>()
  let stop: (() => void) | null = null
  let stale = false
  let asking = false // one call at a time: one that gets no answer must not pile up others

  const wait = (ms: number) => {
    stop?.()
    stop = timer(ms, silent)
  }
  const rest = () => {
    stop?.()
    stop = null
    stale = false
  }
  const answer = async () => {
    if (asking) return
    asking = true
    const noSession = await ask()
    asking = false
    if (!noSession) return
    const ended = [...followers]
    followers.clear()
    rest()
    ended.forEach((one) => { one.ended() })
  }
  function silent() {
    wait(ASK_MS) // first, so that a follower that leaves now ends it
    stale = true
    void answer()
    followers.forEach((one) => { one.silent() })
  }
  const heard = () => {
    if (followers.size === 0) return
    wait(SILENT_MS)
    stale = false
    void answer()
    followers.forEach((one) => { one.back() })
  }

  return {
    stale: () => stale,
    heard,
    /** Follows one subscription from now until it leaves. */
    follow: (followed: Followed) => {
      const one = follower(followed, () => stale)
      followers.add(one)
      if (stop === null) wait(SILENT_MS)
      const leave = () => {
        followers.delete(one)
        if (followers.size === 0) rest()
      }
      return { snapshot: one.snapshot, leave }
    },
  }
}
