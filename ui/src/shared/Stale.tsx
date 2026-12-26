import { isOld, type Asked } from './useAsked'
import { useNow } from './useNow'

/** That the figures beside it are old: why, if Intellect said, and how old they are. */
export function Stale({ asked, everyMs, className }: { readonly asked: Asked<unknown>; readonly everyMs: number; readonly className: string | undefined }) {
  const now = useNow().getTime()
  if (!isOld(asked, everyMs, now)) return null
  const seconds = Math.max(0, Math.floor((now - asked.at) / 1000))
  return <p className={className} role="status">{asked.problem ?? 'Intellect has not answered for a while.'} These figures are {seconds} seconds old.</p>
}
