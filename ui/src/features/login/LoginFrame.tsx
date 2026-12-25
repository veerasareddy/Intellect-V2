import { useEffect, useState, type ReactNode } from 'react'
import { Backdrop } from './Backdrop'
import { Brand } from './Brand'
import { Card } from './Card'
import { Corners, Tagline } from './Footer'
import { MarketPill } from './MarketPill'
import styles from './LoginPage.module.css'

export const BOOT_MS = 120

interface LoginFrameProps {
  /** The one sentence under "Secure Access". */
  readonly lede: string
  readonly shake: boolean
  readonly leaving: boolean
  readonly versionLabel: string
  /** The card of the app, where the engine is; the one of the browser is as the owner approved it. */
  readonly inApp?: boolean
  readonly children: ReactNode
}

/** The sign-in screen around what is in its card. */
export function LoginFrame({ lede, shake, leaving, versionLabel, inApp = false, children }: LoginFrameProps) {
  const [booted, setBooted] = useState(false)
  useEffect(() => {
    const id = setTimeout(() => { setBooted(true) }, BOOT_MS)
    return () => { clearTimeout(id) }
  }, [])

  return (
    <div className={styles.screen} data-state={leaving ? 'leaving' : booted ? 'ready' : 'booting'}>
      <Backdrop />
      <div className={styles.content}>
        <Brand />
        <MarketPill />
        <Card shake={shake} lede={lede} inApp={inApp}>{children}</Card>
        <Tagline />
      </div>
      <Corners versionLabel={versionLabel} />
    </div>
  )
}
